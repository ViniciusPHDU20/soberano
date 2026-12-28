mod dsp;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use crate::dsp::{encode_wav_bytes, synthesize, EVENTS, THEME_SLUGS};

fn dotfiles_dir() -> PathBuf {
    if let Ok(p) = env::var("SOBERANO_DOTFILES") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Ok(real) = fs::canonicalize(exe) {
            if let Some(root) = real.parent().and_then(Path::parent) {
                if root.join("sounds").is_dir() {
                    return root.to_path_buf();
                }
            }
        }
    }
    env::var("HOME")
        .map(|h| PathBuf::from(h).join("dotfiles"))
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn encode_opus_via_ffmpeg(wav_bytes: &[u8], dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let tmp = dst.with_extension(format!("opus.tmp.{}", process::id()));
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "wav",
            "-i",
            "pipe:0",
            "-af",
            "loudnorm=I=-16:TP=-1.5:LRA=11",
            "-c:a",
            "libopus",
            "-b:a",
            "32k",
            "-ac",
            "1",
            "-application",
            "audio",
            "-f",
            "ogg",
        ])
        .arg(&tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("falha ao iniciar ffmpeg: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(wav_bytes)
            .map_err(|e| format!("falha ao escrever WAV no pipe do ffmpeg: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("falha ao aguardar ffmpeg: {e}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "ffmpeg retornou {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    fs::rename(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {}: {e}", dst.display())
    })?;
    Ok(())
}

fn print_help() {
    println!(
        "soberano-sounds-gen-rs {} — Sintetizador DSP paralelo em Rust para os 23 packs de som\n\
         \n\
         Uso:\n\
           soberano-sounds-gen-rs [--force] [--out DIR] [--theme SLUG]\n\
           soberano-sounds-gen-rs wav <slug> <event> <out.wav>\n\
           soberano-sounds-gen-rs list\n\
           soberano-sounds-gen-rs -h, --help | -V, --version",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-sounds-gen-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "list" => {
                println!("Temas ({}): {}", THEME_SLUGS.len(), THEME_SLUGS.join(", "));
                println!("Eventos ({}): {}", EVENTS.len(), EVENTS.join(", "));
                return;
            }
            "wav" => {
                if args.len() != 4 {
                    eprintln!("Uso: soberano-sounds-gen-rs wav <slug> <event> <out.wav>");
                    process::exit(2);
                }
                let slug = &args[1];
                let event = &args[2];
                let dst = Path::new(&args[3]);
                if let Some(parent) = dst.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                let wav = encode_wav_bytes(&synthesize(slug, event));
                if let Err(e) = fs::write(dst, wav) {
                    eprintln!("Falha ao gravar {}: {e}", dst.display());
                    process::exit(1);
                }
                return;
            }
            _ => {}
        }
    }

    let mut force = false;
    let mut out_dir = dotfiles_dir().join("sounds/themes");
    let mut only_theme: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--force" | "-f" => force = true,
            "--out" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    out_dir = PathBuf::from(v);
                }
            }
            "--theme" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    only_theme = Some(v.clone());
                }
            }
            other => {
                eprintln!("Opção desconhecida: {other}");
                process::exit(2);
            }
        }
        i += 1;
    }

    let has_ffmpeg = Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !has_ffmpeg {
        eprintln!("ffmpeg ausente — instale ffmpeg para gerar arquivos .opus");
        process::exit(1);
    }

    let selected: Vec<&str> = match only_theme.as_deref() {
        Some(t) => {
            if !THEME_SLUGS.contains(&t) {
                eprintln!("Tema desconhecido: '{t}'. Use `soberano-sounds-gen-rs list`.");
                process::exit(2);
            }
            vec![THEME_SLUGS.iter().copied().find(|&s| s == t).unwrap()]
        }
        None => THEME_SLUGS.to_vec(),
    };

    let mut jobs: Vec<(&str, &str, PathBuf)> = Vec::new();
    for &slug in &selected {
        let dir = out_dir.join(slug);
        let _ = fs::create_dir_all(&dir);
        for &ev in EVENTS {
            let legacy_ogg = dir.join(format!("{ev}.ogg"));
            if legacy_ogg.exists() {
                let _ = fs::remove_file(legacy_ogg);
            }
            let dst = dir.join(format!("{ev}.opus"));
            if force || !dst.exists() {
                jobs.push((slug, ev, dst));
            }
        }
    }

    let t0 = Instant::now();
    let total_jobs = jobs.len();
    let workers = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(total_jobs.max(1));

    let next_idx = AtomicUsize::new(0);
    let generated = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);

    thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= total_jobs {
                    break;
                }
                let (slug, ev, ref dst) = jobs[idx];
                let wav = encode_wav_bytes(&synthesize(slug, ev));
                match encode_opus_via_ffmpeg(&wav, dst) {
                    Ok(()) => {
                        generated.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        eprintln!("✗ {slug}/{ev}: {e}");
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    let ok_cnt = generated.load(Ordering::Relaxed);
    let err_cnt = failed.load(Ordering::Relaxed);
    println!(
        "Gerados: {} arquivos em {} ({:.2}s, {} threads)",
        ok_cnt,
        out_dir.display(),
        t0.elapsed().as_secs_f64(),
        workers
    );
    if err_cnt > 0 {
        eprintln!("Falhas: {err_cnt}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_23_themes_and_11_events_synthesize_valid_wav() {
        let mut signatures = HashSet::new();
        let mut key_signatures = HashSet::new();
        for &slug in THEME_SLUGS {
            let mut theme_sig = String::new();
            let mut key_sig = String::new();
            for &ev in EVENTS {
                let samples = synthesize(slug, ev);
                assert!(
                    samples.len() >= 64,
                    "{slug}/{ev} too short: {}",
                    samples.len()
                );
                assert!(
                    samples.iter().all(|v| v.is_finite()),
                    "{slug}/{ev} produced NaN/Inf"
                );
                let peak = samples
                    .iter()
                    .fold(0.0_f64, |acc, &v| acc.max(v.abs()));
                assert!(peak > 1e-4, "{slug}/{ev} is silent (peak={peak})");

                let wav = encode_wav_bytes(&samples);
                assert_eq!(&wav[0..4], b"RIFF");
                assert_eq!(&wav[8..12], b"WAVE");
                assert_eq!(wav.len(), 44 + samples.len().max(256) * 2);

                if ev == "theme" {
                    let rms = (samples.iter().map(|v| v * v).sum::<f64>()
                        / samples.len() as f64)
                        .sqrt();
                    theme_sig = format!("{}:{:.4}", samples.len(), rms);
                }
                if ev == "key" {
                    let rms = (samples.iter().map(|v| v * v).sum::<f64>()
                        / samples.len() as f64)
                        .sqrt();
                    let zcr = samples
                        .windows(2)
                        .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
                        .count();
                    key_sig = format!("{}:{:.4}:{zcr}", samples.len(), rms);
                }
            }
            assert!(
                signatures.insert(theme_sig.clone()),
                "duplicate theme acoustic signature for {slug}: {theme_sig}"
            );
            assert!(
                key_signatures.insert(key_sig.clone()),
                "duplicate keystroke acoustic signature for {slug}: {key_sig}"
            );
        }
        assert_eq!(signatures.len(), 23);
        assert_eq!(key_signatures.len(), 23);

        // Verify celestial Store synthesis profile produces valid, non-silent distinct WAVs for all 11 events
        for &ev in EVENTS {
            let samples = synthesize("seraphim-ophanim", ev);
            assert!(samples.len() >= 64, "seraphim-ophanim/{ev} too short");
            assert!(samples.iter().all(|v| v.is_finite()), "seraphim-ophanim/{ev} NaN/Inf");
            let peak = samples.iter().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
            assert!(peak > 1e-4, "seraphim-ophanim/{ev} silent");
            let wav = encode_wav_bytes(&samples);
            assert_eq!(&wav[0..4], b"RIFF");
        }
    }
}
