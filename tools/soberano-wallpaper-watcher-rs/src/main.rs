use serde_json::Value;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct WatcherConfig {
    silent: bool,
    automute: bool,
    fullscreen_pause: bool,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            silent: false,
            automute: false,
            fullscreen_pause: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SinkInput {
    app_name: String,
    binary: String,
    media_name: String,
    corked: bool,
    mute: bool,
    volume_percent: u32,
}

fn unquote(raw: &str) -> String {
    raw.trim().trim_matches('"').to_string()
}

fn extract_volume_percent(line: &str) -> Option<u32> {
    let bytes = line.as_bytes();
    let mut best: Option<u32> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if let Ok(num) = line[start..i].parse::<u32>() {
                let mut j = i;
                while j < bytes.len() && bytes[j] == b' ' {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'%' {
                    best = Some(best.map_or(num, |cur| cur.max(num)));
                }
            }
        } else {
            i += 1;
        }
    }
    best
}

/// Parses `pactl list sink-inputs` blocks. `LC_ALL=C` is set by the caller so the
/// field names are stable across locales.
fn parse_pactl_sink_inputs(stdout: &str) -> Vec<SinkInput> {
    let mut out = Vec::new();
    let mut cur: Option<SinkInput> = None;

    for raw in stdout.lines() {
        let line = raw.trim();
        if line.starts_with("Sink Input #") {
            if let Some(prev) = cur.take() {
                out.push(prev);
            }
            cur = Some(SinkInput {
                app_name: String::new(),
                binary: String::new(),
                media_name: String::new(),
                corked: false,
                mute: false,
                volume_percent: 0,
            });
            continue;
        }
        let Some(s) = cur.as_mut() else {
            continue;
        };
        if let Some(v) = line.strip_prefix("Corked:") {
            s.corked = v.trim().eq_ignore_ascii_case("yes");
        } else if let Some(v) = line.strip_prefix("Mute:") {
            s.mute = v.trim().eq_ignore_ascii_case("yes");
        } else if let Some(v) = line.strip_prefix("Volume:") {
            if let Some(pct) = extract_volume_percent(v) {
                s.volume_percent = pct;
            }
        } else if let Some((key, val)) = line.split_once(" = ") {
            match key.trim() {
                "application.name" => s.app_name = unquote(val),
                "application.process.binary" => s.binary = unquote(val),
                "media.name" => s.media_name = unquote(val),
                _ => {}
            }
        }
    }
    if let Some(last) = cur {
        out.push(last);
    }
    out
}

fn is_wallpaper_owned_stream(s: &SinkInput) -> bool {
    let app = s.app_name.to_ascii_lowercase();
    let bin = s.binary.to_ascii_lowercase();
    app.contains("linux-wallpaperengine")
        || bin.contains("linux-wallpaperengine")
        || app.contains("mpvpaper")
        || bin.contains("mpvpaper")
        || app == "mpv"
        || app.contains("soberano-soundd")
        || bin.contains("soberano-soundd")
}

/// Chat clients like Discord keep an uncorked silent playback stream alive even
/// when idle. Ignoring those prevents Auto-Mute from staying permanently muted.
fn is_persistent_chat_stream(s: &SinkInput) -> bool {
    let app = s.app_name.to_ascii_lowercase();
    let bin = s.binary.to_ascii_lowercase();
    [
        "discord", "vesktop", "armcord", "slack", "telegram", "teams", "zoom",
    ]
    .iter()
    .any(|needle| app.contains(needle) || bin.contains(needle))
}

fn has_external_audio_playing(stdout: &str) -> bool {
    parse_pactl_sink_inputs(stdout).iter().any(|s| {
        !s.corked
            && !s.mute
            && s.volume_percent > 0
            && !is_wallpaper_owned_stream(s)
            && !is_persistent_chat_stream(s)
    })
}

fn other_app_audio_playing() -> bool {
    let Ok(out) = Command::new("pactl")
        .args(["list", "sink-inputs"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    out.status.success() && has_external_audio_playing(&String::from_utf8_lossy(&out.stdout))
}

fn find_proc_pids_by_name(name: &str) -> Vec<i32> {
    let self_pid = std::process::id() as i32;
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let argv0 = bytes.split(|&b| b == 0).next().unwrap_or(&bytes);
        let argv0_s = String::from_utf8_lossy(argv0);
        let base = Path::new(argv0_s.as_ref())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if base == name {
            pids.push(pid);
        }
    }
    pids
}

fn set_mpvpaper_paused(paused: bool) {
    let sig = if paused {
        libc::SIGSTOP
    } else {
        libc::SIGCONT
    };
    for pid in find_proc_pids_by_name("mpvpaper") {
        unsafe {
            libc::kill(pid, sig);
        }
    }
}

fn find_hypr_socket(sock_name: &str) -> Option<PathBuf> {
    let uid = unsafe { libc::getuid() };
    let base = env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(format!("/run/user/{uid}")))
        .join("hypr");

    let mut candidates = Vec::new();
    if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        if !sig.is_empty() {
            let p = base.join(sig).join(sock_name);
            if p.exists() {
                candidates.push(p);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(&base) {
        for e in entries.flatten() {
            let p = e.path().join(sock_name);
            if p.exists() {
                candidates.push(p);
            }
        }
    }

    candidates.into_iter().max_by_key(|p| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH)
    })
}

fn query_hypr(sock_cache: &mut Option<PathBuf>, cmd: &str) -> Option<Value> {
    if sock_cache.as_ref().is_none_or(|p| !p.exists()) {
        *sock_cache = find_hypr_socket(".socket.sock");
    }
    let sock_path = sock_cache.as_ref()?;
    let Ok(mut stream) = UnixStream::connect(sock_path) else {
        *sock_cache = None;
        return None;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let req = format!("j/{cmd}");
    if stream.write_all(req.as_bytes()).is_err() {
        *sock_cache = None;
        return None;
    }
    let mut buf = Vec::with_capacity(4096);
    if stream.read_to_end(&mut buf).is_err() || buf.is_empty() {
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

fn is_fullscreen_val(val: Option<&Value>) -> bool {
    match val {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) > 0,
        _ => false,
    }
}

fn read_config(
    path: &Path,
    last_mtime: &mut Option<SystemTime>,
    cached: &mut WatcherConfig,
) -> WatcherConfig {
    let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
    if mtime == *last_mtime && last_mtime.is_some() {
        return *cached;
    }
    *last_mtime = mtime;

    let mut cfg = WatcherConfig::default();
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            cfg.silent = v.get("silent").and_then(|x| x.as_bool()).unwrap_or(false);
            cfg.automute = v.get("automute").and_then(|x| x.as_bool()).unwrap_or(false);
            cfg.fullscreen_pause = v
                .get("fullscreen_pause")
                .and_then(|x| x.as_bool())
                .unwrap_or(true);
        }
    }
    *cached = cfg;
    cfg
}

fn apply_runtime_mute(target_bin: &Path, is_rust_picker: bool, mute: bool) {
    let flag = if is_rust_picker {
        "--live-runtime-mute"
    } else {
        "--runtime-mute"
    };
    let arg = if mute { "1" } else { "0" };
    let _ = Command::new(target_bin)
        .args([flag, arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn spawn_socket2_notifier(notify_pair: Arc<(Mutex<u64>, Condvar)>) {
    std::thread::spawn(move || {
        while RUNNING.load(Ordering::SeqCst) {
            if let Some(sock2) = find_hypr_socket(".socket2.sock") {
                if let Ok(stream) = UnixStream::connect(&sock2) {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    while RUNNING.load(Ordering::SeqCst) {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) => break,
                            Ok(_) => {
                                if line.starts_with("workspace")
                                    || line.starts_with("activewindow")
                                    || line.starts_with("fullscreen")
                                    || line.starts_with("openwindow")
                                    || line.starts_with("closewindow")
                                    || line.starts_with("focusedmon")
                                {
                                    let (lock, cvar) = &*notify_pair;
                                    let mut seq = lock.lock().unwrap();
                                    *seq = seq.wrapping_add(1);
                                    cvar.notify_all();
                                }
                            }
                            Err(ref e)
                                if e.kind() == std::io::ErrorKind::WouldBlock
                                    || e.kind() == std::io::ErrorKind::TimedOut =>
                            {
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn main() {
    if env::args().any(|a| a == "--help" || a == "-h") {
        println!("soberano-wallpaper-watcher-rs — Native Hyprland live wallpaper audio watcher");
        println!("Usage: soberano-wallpaper-watcher-rs [--help|--version]");
        return;
    }
    if env::args().any(|a| a == "--version" || a == "-V") {
        println!("soberano-wallpaper-watcher-rs {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
    }

    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let config_dir = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
    let cfg_path = config_dir.join("soberano/livewallpaper.json");

    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let rust_picker = exe_dir
        .as_ref()
        .map(|d| d.join("wallpaper-picker-rs"))
        .filter(|p| p.is_file())
        .or_else(|| {
            let p = PathBuf::from(&home).join("dotfiles/scripts/wallpaper-picker-rs");
            p.is_file().then_some(p)
        });
    let (target_bin, is_rust_picker) = if let Some(bin) = rust_picker {
        (bin, true)
    } else {
        let fallback = exe_dir
            .as_ref()
            .map(|d| d.join("soberano-livewallpaper.sh"))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from(&home).join("dotfiles/scripts/soberano-livewallpaper.sh"));
        (fallback, false)
    };

    let notify_pair = Arc::new((Mutex::new(0u64), Condvar::new()));
    spawn_socket2_notifier(Arc::clone(&notify_pair));

    let mut last_mtime: Option<SystemTime> = None;
    let mut cached_cfg = WatcherConfig::default();
    let mut sock_cache: Option<PathBuf> = None;
    let mut last_muted: Option<bool> = None;
    let mut mpv_paused = false;
    let mut last_seq = 0u64;

    while RUNNING.load(Ordering::SeqCst) {
        let cfg = read_config(&cfg_path, &mut last_mtime, &mut cached_cfg);

        let mut fullscreen = false;
        if cfg.fullscreen_pause {
            let ws = query_hypr(&mut sock_cache, "activeworkspace");
            let win = query_hypr(&mut sock_cache, "activewindow");

            let ws_fullscreen = ws
                .as_ref()
                .and_then(|v| v.get("hasfullscreen"))
                .and_then(|f| f.as_bool())
                .unwrap_or(false);
            let win_fullscreen = is_fullscreen_val(win.as_ref().and_then(|v| v.get("fullscreen")));
            fullscreen = win_fullscreen || ws_fullscreen;
        }

        if cfg.fullscreen_pause && fullscreen {
            set_mpvpaper_paused(true);
            mpv_paused = true;
        } else if mpv_paused {
            set_mpvpaper_paused(false);
            mpv_paused = false;
        }

        let external_audio = cfg.automute && !cfg.silent && other_app_audio_playing();
        let should_mute = cfg.silent || (cfg.fullscreen_pause && fullscreen) || external_audio;

        if last_muted != Some(should_mute) {
            apply_runtime_mute(&target_bin, is_rust_picker, should_mute);
            last_muted = Some(should_mute);
        }

        let (lock, cvar) = &*notify_pair;
        let guard = lock.lock().unwrap();
        if *guard == last_seq {
            let (new_guard, _) = cvar.wait_timeout(guard, Duration::from_secs(1)).unwrap();
            last_seq = *new_guard;
        } else {
            last_seq = *guard;
        }
    }

    if mpv_paused {
        set_mpvpaper_paused(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
Sink Input #2827
	Driver: PipeWire
	Corked: no
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB,   front-right: 65536 / 100% / 0,00 dB
	        balance 0,00
	Properties:
		application.name = "Discord"
		media.name = "Discord playback"
		node.name = "discord-playback"

Sink Input #3001
	Driver: PipeWire
	Corked: no
	Mute: no
	Volume: front-left: 32768 / 50% / -6,02 dB,   front-right: 32768 / 50% / -6,02 dB
	Properties:
		application.name = "Spotify"
		application.process.binary = "spotify"
		media.name = "Faixa qualquer"

Sink Input #3002
	Driver: PipeWire
	Corked: yes
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "Firefox"
		application.process.binary = "firefox"

Sink Input #3003
	Driver: PipeWire
	Corked: no
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "linux-wallpaperengine"
		application.process.binary = "linux-wallpaperengine"
"#;

    #[test]
    fn parses_sink_input_blocks_and_volume() {
        let inputs = parse_pactl_sink_inputs(SAMPLE);
        assert_eq!(inputs.len(), 4);
        assert_eq!(inputs[0].app_name, "Discord");
        assert_eq!(inputs[1].app_name, "Spotify");
        assert_eq!(inputs[1].volume_percent, 50);
        assert!(inputs[2].corked);
    }

    #[test]
    fn detects_external_playback_but_ignores_wallpaper_and_idle_chat() {
        assert!(has_external_audio_playing(SAMPLE));

        let without_spotify = r#"
Sink Input #1
	Corked: no
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "Discord"
Sink Input #2
	Corked: no
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "linux-wallpaperengine"
"#;
        assert!(!has_external_audio_playing(without_spotify));
    }

    #[test]
    fn muted_or_zero_volume_or_corked_streams_do_not_trigger() {
        let muted = r#"
Sink Input #1
	Corked: no
	Mute: yes
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "Spotify"
"#;
        assert!(!has_external_audio_playing(muted));

        let zero = muted.replace("Mute: yes", "Mute: no").replace("100%", "0%");
        assert!(!has_external_audio_playing(&zero));

        let corked = muted
            .replace("Mute: yes", "Mute: no")
            .replace("Corked: no", "Corked: yes");
        assert!(!has_external_audio_playing(&corked));
    }
}
