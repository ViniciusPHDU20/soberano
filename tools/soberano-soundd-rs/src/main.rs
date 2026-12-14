//! Soberano Native Interactive Sound Daemon (`soberano-soundd-rs`)
//!
//! Pure-Rust event-driven interactive sound daemon:
//! - Event-push via Hyprland `.socket2.sock` (0 wakeups/s in idle, <1 ms reaction)
//! - Direct Unix socket `.socket.sock` fullscreen guard (no hyprctl fork/exec)
//! - In-memory state, config, theme resolution, fullscreen guard, and debounce
//! - Single-instance `flock` on `$XDG_RUNTIME_DIR/soberano-sound/daemon.lock`
//!   (100% compatible with `soberano-sound-ctl.sh status`)
//! - D-Bus notification monitor thread (`org.freedesktop.Notifications.Notify`)

use std::collections::HashMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MIN_GAP: Duration = Duration::from_millis(60);
const NOTIFY_MIN_GAP: Duration = Duration::from_millis(250);
const DEFAULT_DEBOUNCE_MS: u64 = 110;
const MAX_LOG_BYTES: u64 = 256_000;

const FALLBACK_SLUGS: [&str; 23] = [
    "nordic-slate",
    "cyberpunk-glow",
    "catppuccin-velvet",
    "japanese-minimalist",
    "everforest-mist",
    "crimson-eclipse",
    "aurora-soundstage",
    "tokyo-sakura",
    "glassmorphism-frost",
    "rog-cyber-hud",
    "swiss-editorial",
    "retro-terminal",
    "archipelago-float",
    "macos-dock",
    "stealth-dark",
    "blueprint-cyanotype",
    "portal-c137",
    "baphomet-sigil",
    "chronos-astrolabe",
    "radar-sonar",
    "origami-paper",
    "synthwave-tape",
    "biolum-reef",
];

#[derive(Clone)]
struct Paths {
    sounds_dir: PathBuf,
    cache_dir: PathBuf,
    conf_file: PathBuf,
    runtime_dir: PathBuf,
    log_file: PathBuf,
}

impl Paths {
    fn resolve() -> Self {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let dotfiles = env::current_exe()
            .ok()
            .and_then(|p| fs::canonicalize(p).ok())
            .and_then(|p| p.parent().and_then(|d| d.parent()).map(Path::to_path_buf))
            .filter(|d| d.join("sounds/themes").is_dir())
            .unwrap_or_else(|| PathBuf::from(&home).join("dotfiles"));

        let cache_dir = env::var("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".cache"));
        let config_dir = env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
        let runtime_base = env::var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/tmp"));
        let runtime_dir = runtime_base.join("soberano-sound");

        Self {
            sounds_dir: dotfiles.join("sounds/themes"),
            cache_dir,
            conf_file: config_dir.join("soberano/sound.conf"),
            log_file: runtime_dir.join("daemon.log"),
            runtime_dir,
        }
    }
}

struct SharedState {
    paths: Paths,
    sock_cache: Mutex<Option<PathBuf>>,
    last_event: Mutex<HashMap<&'static str, Instant>>,
    debounce: Duration,
    gaming_guard: bool,
    env_volume: Option<f32>,
}

impl SharedState {
    fn new(paths: Paths) -> Self {
        let debounce_ms = env::var("SOBERANO_SOUND_DEBOUNCE")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_DEBOUNCE_MS);
        let gaming_guard = env::var("SOBERANO_SOUND_GAMING_GUARD")
            .map(|v| v != "0")
            .unwrap_or(true);
        let env_volume = env::var("SOBERANO_SOUND_VOLUME")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| if v > 1.0 { (v / 100.0).clamp(0.0, 1.0) } else { v.clamp(0.0, 1.0) });

        Self {
            paths,
            sock_cache: Mutex::new(None),
            last_event: Mutex::new(HashMap::new()),
            debounce: Duration::from_millis(debounce_ms),
            gaming_guard,
            env_volume,
        }
    }

    fn log(&self, msg: &str) {
        let _ = fs::create_dir_all(&self.paths.runtime_dir);
        if let Ok(meta) = fs::metadata(&self.paths.log_file) {
            if meta.len() > MAX_LOG_BYTES {
                let _ = fs::write(&self.paths.log_file, "");
            }
        }
        if let Ok(mut fh) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.paths.log_file)
        {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() % 86400)
                .unwrap_or(0);
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            let s = secs % 60;
            let _ = writeln!(fh, "{:02}:{:02}:{:02} {}", h, m, s, msg);
        }
    }

    fn find_socket(&self) -> Option<PathBuf> {
        {
            let guard = self.sock_cache.lock().unwrap();
            if let Some(ref p) = *guard {
                if p.exists() {
                    return Some(p.clone());
                }
            }
        }

        let uid = unsafe { libc::getuid() };
        let base = env::var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(format!("/run/user/{}", uid)))
            .join("hypr");

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
            if !sig.is_empty() {
                let p = base.join(sig).join(".socket.sock");
                if p.exists() {
                    candidates.push(p);
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&base) {
            for e in entries.flatten() {
                let p = e.path().join(".socket.sock");
                if p.exists() {
                    candidates.push(p);
                }
            }
        }

        let best = candidates.into_iter().max_by_key(|p| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH)
        });

        *self.sock_cache.lock().unwrap() = best.clone();
        best
    }

    fn find_socket2(&self) -> Option<PathBuf> {
        let sock1 = self.find_socket()?;
        let sock2 = sock1.parent()?.join(".socket2.sock");
        sock2.exists().then_some(sock2)
    }

    fn query_hypr(&self, cmd: &str) -> Option<serde_json::Value> {
        if let Some(sock_path) = self.find_socket() {
            if let Ok(mut stream) = UnixStream::connect(&sock_path) {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                let req = format!("j/{}", cmd);
                if stream.write_all(req.as_bytes()).is_ok() {
                    let mut buf = Vec::with_capacity(8192);
                    if stream.read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                        if let Ok(v) = serde_json::from_slice(&buf) {
                            return Some(v);
                        }
                    }
                }
            }
        }

        // Fallback to hyprctl only if socket is unavailable
        let out = Command::new("hyprctl")
            .args(["-j", cmd])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if out.stdout.is_empty() {
            return None;
        }
        serde_json::from_slice(&out.stdout).ok()
    }

    fn read_conf(&self) -> (bool, f32) {
        let mut enabled = true;
        let mut vol_pct: u32 = 55;

        if let Ok(txt) = fs::read_to_string(&self.paths.conf_file) {
            for line in txt.lines() {
                let clean = line.split('#').next().unwrap_or("").trim();
                if let Some((k, v)) = clean.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    match k {
                        "enabled" => {
                            if v == "0" {
                                enabled = false;
                            } else if v == "1" {
                                enabled = true;
                            }
                        }
                        "volume" => {
                            if let Ok(n) = v.parse::<u32>() {
                                vol_pct = n.min(100);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        let volume = self.env_volume.unwrap_or(vol_pct as f32 / 100.0);
        (enabled, volume)
    }

    fn active_theme_slug(&self) -> String {
        let state_file = self.paths.cache_dir.join("soberano_active_sound.txt");
        if let Ok(s) = fs::read_to_string(&state_file) {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        let id_file = self.paths.cache_dir.join("soberano_active_theme.txt");
        let id = fs::read_to_string(&id_file)
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| (1..=FALLBACK_SLUGS.len()).contains(&n))
            .unwrap_or(1);
        FALLBACK_SLUGS[id - 1].to_string()
    }

    fn is_fullscreen(&self) -> bool {
        if !self.gaming_guard {
            return false;
        }
        if let Some(val) = self.query_hypr("activewindow") {
            if let Some(fs_mode) = val.get("fullscreen").and_then(|v| v.as_i64()) {
                return fs_mode != 0;
            }
        }
        false
    }

    fn resolve_sound(&self, event: &str) -> Option<PathBuf> {
        // Check bundled sounds inside active external Store theme first
        let ext_file = self.paths.cache_dir.join("soberano_active_ext_theme.txt");
        if let Ok(raw) = fs::read_to_string(&ext_file) {
            let ext_slug = raw.trim();
            if ext_slug.len() >= 2
                && ext_slug.len() <= 48
                && ext_slug
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                let data_home = env::var("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| {
                        PathBuf::from(env::var("HOME").unwrap_or_default()).join(".local/share")
                    });
                let ext_sound = data_home
                    .join("soberano/themes")
                    .join(ext_slug)
                    .join("sounds")
                    .join(format!("{}.opus", event));
                if ext_sound.is_file() {
                    return Some(ext_sound);
                }
            }
        }
        let slug = self.active_theme_slug();
        let primary = self.paths.sounds_dir.join(&slug).join(format!("{}.opus", event));
        if primary.is_file() {
            return Some(primary);
        }
        let fallback = self
            .paths
            .sounds_dir
            .join("nordic-slate")
            .join(format!("{}.opus", event));
        if fallback.is_file() {
            return Some(fallback);
        }
        None
    }

    fn play_event(&self, event: &'static str) {
        let (enabled, volume) = self.read_conf();
        if !enabled || volume <= 0.001 {
            return;
        }
        if self.paths.runtime_dir.join("muted").exists() {
            return;
        }

        // Per-event debounce in memory
        let now = Instant::now();
        {
            let mut map = self.last_event.lock().unwrap();
            if let Some(prev) = map.get(event) {
                if now.duration_since(*prev) < self.debounce {
                    return;
                }
            }
            map.insert(event, now);
        }

        // Fullscreen guard for ambient events
        if matches!(event, "open" | "close" | "workspace" | "notify" | "error")
            && self.is_fullscreen()
        {
            return;
        }

        let Some(sound) = self.resolve_sound(event) else {
            return;
        };

        self.log(&format!("play {}", event));

        let vol_str = format!("{:.2}", volume);
        let sound_str = sound.to_string_lossy().into_owned();
        thread::spawn(move || {
            play_audio_file(&sound_str, &vol_str, volume);
        });
    }
}

fn play_audio_file(sound: &str, vol_str: &str, volume: f32) {
    // Fast path: pw-play --volume
    if let Ok(st) = Command::new("pw-play")
        .args(["--volume", vol_str, sound])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if st.success() {
            return;
        }
        // Retry pw-play without --volume if older version rejects the flag
        if let Ok(st2) = Command::new("pw-play")
            .arg(sound)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st2.success() {
                return;
            }
        }
    }

    // Fallback: paplay
    let pa_vol = ((volume * 65536.0) as u32).to_string();
    if let Ok(st) = Command::new("paplay")
        .args(["--volume", &pa_vol, sound])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if st.success() {
            return;
        }
    }

    // Fallback: ffplay
    let ff_vol = ((volume * 100.0) as u32).to_string();
    let _ = Command::new("ffplay")
        .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-volume", &ff_vol, sound])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn classify_hypr_event(line: &str) -> Option<&'static str> {
    if line.starts_with("openwindow>>") {
        Some("open")
    } else if line.starts_with("closewindow>>") {
        Some("close")
    } else if line.starts_with("workspace>>") {
        // Ignore workspacev2>> which Hyprland emits right after workspace>> for the same switch.
        Some("workspace")
    } else if line.starts_with("urgent>>") {
        Some("error")
    } else {
        None
    }
}

fn watch_windows(state: Arc<SharedState>) {
    let mut last_fire = Instant::now() - MIN_GAP;

    loop {
        let Some(sock2) = state.find_socket2() else {
            thread::sleep(Duration::from_secs(1));
            continue;
        };

        let Ok(stream) = UnixStream::connect(&sock2) else {
            *state.sock_cache.lock().unwrap() = None;
            thread::sleep(Duration::from_secs(1));
            continue;
        };

        state.log(&format!("event-push conectado em {}", sock2.display()));
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            let Some(ev) = classify_hypr_event(&line) else {
                continue;
            };
            let now = Instant::now();
            if now.duration_since(last_fire) < MIN_GAP {
                continue;
            }
            last_fire = now;
            state.play_event(ev);
        }

        // Socket closed (Hyprland reload/exit): clear cached path and wait before reconnecting.
        *state.sock_cache.lock().unwrap() = None;
        thread::sleep(Duration::from_secs(1));
    }
}

fn run_bench_ipc(samples: usize) -> i32 {
    let state = SharedState::new(Paths::resolve());
    let Some(sock_path) = state.find_socket() else {
        println!("N/A (sem sessão Hyprland)");
        return 0;
    };
    let n = samples.clamp(1, 200);
    let mut times_ms = Vec::with_capacity(n);
    let mut buf = Vec::with_capacity(4096);
    for _ in 0..n {
        let t0 = Instant::now();
        let Ok(mut stream) = UnixStream::connect(&sock_path) else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        if stream.write_all(b"j/activeworkspace").is_err() {
            continue;
        }
        buf.clear();
        if stream.read_to_end(&mut buf).is_ok() {
            times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
    if times_ms.is_empty() {
        println!("N/A (falha na conexão IPC)");
        return 1;
    }
    times_ms.sort_by(|a, b| a.total_cmp(b));
    let mid = times_ms.len() / 2;
    let median = if times_ms.len() % 2 == 1 {
        times_ms[mid]
    } else {
        (times_ms[mid - 1] + times_ms[mid]) * 0.5
    };
    let min = times_ms[0];
    let max = *times_ms.last().unwrap_or(&min);
    println!("mediana {median:.2} ms (min {min:.2} ms, max {max:.2} ms)");
    0
}

fn watch_notifications(state: Arc<SharedState>) {
    loop {
        let child = Command::new("dbus-monitor")
            .args([
                "--session",
                "interface='org.freedesktop.Notifications',member='Notify'",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();

        let mut proc = match child {
            Ok(c) => c,
            Err(_) => {
                state.log("dbus-monitor ausente: notificações sem som");
                return;
            }
        };

        let mut last = Instant::now() - NOTIFY_MIN_GAP;
        if let Some(stdout) = proc.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if !line.contains("member=Notify") {
                    continue;
                }
                let now = Instant::now();
                if now.duration_since(last) < NOTIFY_MIN_GAP {
                    continue;
                }
                last = now;
                state.play_event("notify");
            }
        }
        let _ = proc.kill();
        let _ = proc.wait();
        thread::sleep(Duration::from_secs(2));
    }
}

fn acquire_lock(runtime_dir: &Path) -> Option<File> {
    let _ = fs::create_dir_all(runtime_dir);
    let lock_path = runtime_dir.join("daemon.lock");
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .ok()?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return None;
    }
    Some(file)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("soberano-soundd-rs — Soberano Native Interactive Sound Daemon (event-driven .socket2.sock)");
        println!("Uso: soberano-soundd-rs [--bench-ipc [N] | --help | --version]");
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("soberano-soundd-rs {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--bench-ipc") {
        let n = args
            .get(pos + 1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(20);
        std::process::exit(run_bench_ipc(n));
    }

    let paths = Paths::resolve();
    let _lock = match acquire_lock(&paths.runtime_dir) {
        Some(f) => f,
        None => return, // already running
    };

    let state = Arc::new(SharedState::new(paths));
    state.log("start (rust event-driven)");
    match state.find_socket() {
        Some(p) => state.log(&format!("socket {}", p.display())),
        None => state.log("socket indisponível, aguardando Hyprland"),
    }

    let notify_state = Arc::clone(&state);
    thread::spawn(move || watch_notifications(notify_state));

    watch_windows(state);
}

#[cfg(test)]
mod tests {
    use super::classify_hypr_event;

    #[test]
    fn classifies_hyprland_socket2_events_without_duplicates() {
        assert_eq!(classify_hypr_event("openwindow>>55f,1,kitty,Terminal"), Some("open"));
        assert_eq!(classify_hypr_event("closewindow>>55f"), Some("close"));
        assert_eq!(classify_hypr_event("workspace>>3"), Some("workspace"));
        assert_eq!(classify_hypr_event("workspacev2>>3,3"), None);
        assert_eq!(classify_hypr_event("urgent>>55f"), Some("error"));
        assert_eq!(classify_hypr_event("activewindow>>kitty,bash"), None);
    }
}
