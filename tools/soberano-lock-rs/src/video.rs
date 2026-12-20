//! Video background via an ffmpeg child process piping raw RGBA frames.
//!
//! FFmpeg owns demux/decode (hardware decode is left to ffmpeg's defaults);
//! this module only keeps the newest complete frame so the lock screen never
//! blocks on decoding.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Decode target: 720p is plenty under blur/dim and keeps the per-frame upload
/// (~3.5 MiB) cheap even on software decode. The cover shader scales it up.
pub const VIDEO_WIDTH: u32 = 1280;
pub const VIDEO_HEIGHT: u32 = 720;

pub struct VideoSource {
    latest: Arc<Mutex<Option<Vec<u8>>>>,
    failed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    handle: Option<JoinHandle<()>>,
}

impl VideoSource {
    pub fn spawn(path: &Path, width: u32, height: u32) -> Result<Self, String> {
        if !path.is_file() {
            return Err(format!("vídeo não encontrado: {}", path.display()));
        }
        let latest = Arc::new(Mutex::new(None::<Vec<u8>>));
        let failed = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        let path_owned = path.to_path_buf();
        let latest_t = latest.clone();
        let failed_t = failed.clone();
        let stop_t = stop.clone();
        let child_t = child_slot.clone();

        let handle = std::thread::Builder::new()
            .name("soberano-video".into())
            .spawn(move || {
                let mut child = match spawn_ffmpeg(&path_owned, width, height) {
                    Ok(c) => c,
                    Err(e) => {
                        log::error!("{e}");
                        failed_t.store(true, Ordering::SeqCst);
                        return;
                    }
                };
                let mut stdout = match child.stdout.take() {
                    Some(s) => s,
                    None => {
                        log::error!("ffmpeg sem stdout");
                        failed_t.store(true, Ordering::SeqCst);
                        return;
                    }
                };
                *child_t.lock().unwrap() = Some(child);

                let frame_len = (width as usize) * (height as usize) * 4;
                let mut buf = vec![0u8; frame_len];
                while !stop_t.load(Ordering::Relaxed) {
                    if let Err(e) = stdout.read_exact(&mut buf) {
                        if !stop_t.load(Ordering::Relaxed) {
                            log::warn!("pipeline de vídeo encerrou: {e}");
                            failed_t.store(true, Ordering::SeqCst);
                        }
                        break;
                    }
                    if let Ok(mut slot) = latest_t.lock() {
                        *slot = Some(buf.clone());
                    }
                }
                if let Some(mut c) = child_t.lock().unwrap().take() {
                    let _ = c.wait();
                }
            })
            .map_err(|e| format!("falha ao iniciar thread de vídeo: {e}"))?;

        Ok(Self {
            latest,
            failed,
            stop,
            child: child_slot,
            handle: Some(handle),
        })
    }

    /// Returns the newest complete frame, if a new one arrived since last call.
    pub fn take_latest(&self) -> Option<Vec<u8>> {
        self.latest.lock().ok().and_then(|mut g| g.take())
    }

    pub fn is_failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }
}

impl Drop for VideoSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.child.lock() {
            if let Some(child) = g.as_mut() {
                let _ = child.kill();
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn spawn_ffmpeg(path: &Path, width: u32, height: u32) -> Result<Child, String> {
    let vf = format!(
        "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},fps=30,format=rgba"
    );
    Command::new("ffmpeg")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-stream_loop")
        .arg("-1")
        .arg("-re")
        .arg("-i")
        .arg(path)
        .arg("-an")
        .arg("-sn")
        .arg("-vf")
        .arg(&vf)
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("não foi possível executar ffmpeg: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn ffmpeg_pipe_delivers_rgba_frames() {
        if Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).status().is_err() {
            eprintln!("ffmpeg ausente; teste de vídeo ignorado");
            return;
        }
        let tmp = std::env::temp_dir().join(format!("soberano-lock-video-{}.mp4", std::process::id()));
        let ok = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=size=320x180:rate=15:duration=1")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&tmp)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("não foi possível gerar clipe de teste; teste ignorado");
            return;
        }
        let src = VideoSource::spawn(&tmp, 160, 90).expect("spawn video");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got = None;
        while Instant::now() < deadline {
            if let Some(frame) = src.take_latest() {
                got = Some(frame);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        drop(src);
        let _ = std::fs::remove_file(&tmp);
        let frame = got.expect("nenhum frame de vídeo decodificado em 5s");
        assert_eq!(frame.len(), 160 * 90 * 4);
        assert!(frame.iter().any(|&b| b != 0), "frame veio todo preto");
    }
}
