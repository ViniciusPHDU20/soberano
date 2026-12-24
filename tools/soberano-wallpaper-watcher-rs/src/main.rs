use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WatcherConfig {
    silent: bool,
    automute: bool,
    automute_pause: bool,
    fullscreen_pause: bool,
    maximized_pause: bool,
    rules: Vec<AppRule>,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            silent: false,
            automute: false,
            automute_pause: true,
            fullscreen_pause: true,
            maximized_pause: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuleAction {
    Pause,
    Keep,
    Mute,
}

impl RuleAction {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pause" | "pausar" => Some(Self::Pause),
            "keep" | "manter" | "keep_running" => Some(Self::Keep),
            "mute" | "silenciar" => Some(Self::Mute),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Keep => "keep",
            Self::Mute => "mute",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AppRule {
    class: String,
    action: RuleAction,
}

/// Foreground window state distilled from Hyprland IPC (`activewindow` +
/// `activeworkspace`). `fullscreen` and `maximized` are mutually exclusive:
/// a fullscreen window is never treated as merely maximized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FocusState {
    class: String,
    app_fullscreen: bool,
    app_maximized: bool,
    workspace_fullscreen: bool,
}

impl FocusState {
    fn is_fullscreen(&self) -> bool {
        self.app_fullscreen || self.workspace_fullscreen
    }

    fn is_maximized(&self) -> bool {
        self.app_maximized && !self.is_fullscreen()
    }
}

/// What the supervisor should do this tick. `pause_*` freeze engine processes
/// with SIGSTOP; `mute` is the pulse of `--live-runtime-mute` (plus auto-mute
/// computed in the loop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Decision {
    pause_lwe: bool,
    pause_mpvpaper: bool,
    mute: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SinkInput {
    id: String,
    app_name: String,
    binary: String,
    media_name: String,
    client_id: Option<String>,
    corked: bool,
    mute: bool,
    volume_percent: u32,
}

/// Owner of a PulseAudio/PipeWire client (`pactl list clients`). The stream
/// properties alone are not trustworthy: a Wallpaper Engine scene whose video
/// carries `mpv` metadata shows up as `application.name = "mpv"`, while its
/// real client is still the `linux-wallpaperengine` process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PulseClient {
    app_name: String,
    binary: String,
    process_id: Option<i32>,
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
        if let Some(rest) = line.strip_prefix("Sink Input #") {
            if let Some(prev) = cur.take() {
                out.push(prev);
            }
            cur = Some(SinkInput {
                id: rest.trim().to_string(),
                app_name: String::new(),
                binary: String::new(),
                media_name: String::new(),
                client_id: None,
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
        } else if let Some(v) = line.strip_prefix("Client:") {
            let id = v.trim();
            if !id.is_empty() {
                s.client_id = Some(id.to_string());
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

/// Parses `pactl list clients` into a map keyed by the client numeric id.
fn parse_pactl_clients(stdout: &str) -> HashMap<String, PulseClient> {
    let mut out = HashMap::new();
    let mut cur_id: Option<String> = None;
    let mut cur = PulseClient::default();

    for raw in stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Client #") {
            if let Some(id) = cur_id.take() {
                out.insert(id, cur);
            }
            cur = PulseClient::default();
            let id = rest.trim();
            if !id.is_empty() {
                cur_id = Some(id.to_string());
            }
            continue;
        }
        let Some(_) = cur_id.as_ref() else {
            continue;
        };
        if let Some((key, val)) = line.split_once(" = ") {
            match key.trim() {
                "application.name" => cur.app_name = unquote(val),
                "application.process.binary" => cur.binary = unquote(val),
                "application.process.id" => cur.process_id = unquote(val).parse().ok(),
                _ => {}
            }
        }
    }
    if let Some(id) = cur_id {
        out.insert(id, cur);
    }
    out
}

fn wallpapers_owned_names(app: &str, bin: &str) -> bool {
    app.contains("linux-wallpaperengine")
        || bin.contains("linux-wallpaperengine")
        || app.contains("mpvpaper")
        || bin.contains("mpvpaper")
        || app.contains("soberano-soundd")
        || bin.contains("soberano-soundd")
}

fn is_wallpaper_owned_stream(s: &SinkInput) -> bool {
    wallpapers_owned_names(
        &s.app_name.to_ascii_lowercase(),
        &s.binary.to_ascii_lowercase(),
    )
}

fn stream_is_wallpaper_owned(
    s: &SinkInput,
    clients: &HashMap<String, PulseClient>,
    engine_pids: &[i32],
) -> bool {
    if is_wallpaper_owned_stream(s) {
        return true;
    }
    let Some(client) = s.client_id.as_deref().and_then(|id| clients.get(id)) else {
        return false;
    };
    let app = format!("{} {}", s.app_name, client.app_name).to_ascii_lowercase();
    let bin = format!("{} {}", s.binary, client.binary).to_ascii_lowercase();
    if wallpapers_owned_names(&app, &bin) {
        return true;
    }
    client
        .process_id
        .map(|pid| engine_pids.contains(&pid))
        .unwrap_or(false)
}

/// Chat clients like Discord keep an uncorked silent playback stream alive even
/// when idle. Ignoring those prevents Auto-Mute from staying permanently muted.
fn is_persistent_chat_stream(s: &SinkInput, clients: &HashMap<String, PulseClient>) -> bool {
    let client = s.client_id.as_deref().and_then(|id| clients.get(id));
    let app = format!(
        "{} {}",
        s.app_name,
        client.map(|c| c.app_name.as_str()).unwrap_or("")
    )
    .to_ascii_lowercase();
    let bin = format!(
        "{} {}",
        s.binary,
        client.map(|c| c.binary.as_str()).unwrap_or("")
    )
    .to_ascii_lowercase();
    [
        "discord", "vesktop", "armcord", "slack", "telegram", "teams", "zoom",
    ]
    .iter()
    .any(|needle| app.contains(needle) || bin.contains(needle))
}

fn evaluate_external_audio(
    sink_stdout: &str,
    clients_stdout: &str,
    engine_pids: &[i32],
) -> (bool, Vec<String>) {
    let clients = parse_pactl_clients(clients_stdout);
    let inputs = parse_pactl_sink_inputs(sink_stdout);
    let external = inputs.iter().any(|s| {
        !s.corked
            && !s.mute
            && s.volume_percent > 0
            && !stream_is_wallpaper_owned(s, &clients, engine_pids)
            && !is_persistent_chat_stream(s, &clients)
    });
    let wallpaper_ids = inputs
        .iter()
        .filter(|s| stream_is_wallpaper_owned(s, &clients, engine_pids))
        .map(|s| s.id.clone())
        .collect();
    (external, wallpaper_ids)
}

#[cfg(test)]
fn has_external_audio_playing_with_clients(
    sink_stdout: &str,
    clients_stdout: &str,
    engine_pids: &[i32],
) -> bool {
    evaluate_external_audio(sink_stdout, clients_stdout, engine_pids).0
}

#[cfg(test)]
fn has_external_audio_playing(stdout: &str) -> bool {
    has_external_audio_playing_with_clients(stdout, "", &[])
}

fn pactl_list(kind: &str) -> Option<String> {
    let out = Command::new("pactl")
        .args(["list", kind])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Default)]
struct PulseSnapshot {
    external_audio: bool,
    wallpaper_ids: Vec<String>,
}

fn pulse_snapshot() -> PulseSnapshot {
    let Some(sinks) = pactl_list("sink-inputs") else {
        return PulseSnapshot::default();
    };
    let clients = pactl_list("clients").unwrap_or_default();
    let mut engine_pids = find_proc_pids_by_name("linux-wallpaperengine");
    engine_pids.extend(find_proc_pids_by_name("mpvpaper"));
    let (external_audio, wallpaper_ids) =
        evaluate_external_audio(&sinks, &clients, &engine_pids);
    PulseSnapshot {
        external_audio,
        wallpaper_ids,
    }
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

fn proc_is_stopped(pid: i32) -> Option<bool> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rparen = stat.rfind(')')?;
    let state = stat.get(rparen + 1..)?.trim_start().chars().next()?;
    Some(state == 'T' || state == 't')
}

fn any_proc_stopped(name: &str) -> bool {
    find_proc_pids_by_name(name)
        .iter()
        .any(|pid| proc_is_stopped(*pid).unwrap_or(false))
}

/// Freezes/thaws every process named `name`, syncing both the tracked state
/// and the real `/proc` state. Syncing the real state means a stale tracker
/// (or an engine left frozen by a previous watcher) can never stay stuck:
/// SIGCONT is always delivered when the desired state is "running".
fn set_procs_paused(name: &str, paused: bool, last: &mut Option<bool>) {
    let pids = find_proc_pids_by_name(name);
    if pids.is_empty() {
        *last = Some(false);
        return;
    }
    let mismatch = pids
        .iter()
        .any(|pid| proc_is_stopped(*pid).unwrap_or(false) != paused);
    if *last == Some(paused) && !mismatch {
        return;
    }
    let sig = if paused {
        libc::SIGSTOP
    } else {
        libc::SIGCONT
    };
    for pid in pids {
        unsafe {
            libc::kill(pid, sig);
        }
    }
    *last = Some(paused);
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

/// Hyprland `fullscreen` values: 0 none, 1 maximized, 2 fullscreen. Legacy
/// bitmask forms (3 = fullscreen+maximized) are handled by testing the bits.
fn decode_mode(v: &Value, key: &str) -> u8 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_u64().map(|x| x.min(255) as u8).unwrap_or(0),
        Some(Value::Bool(true)) => 2,
        _ => 0,
    }
}

fn mode_is_fullscreen(raw: u8) -> bool {
    raw & 2 != 0
}

fn mode_is_maximized(raw: u8) -> bool {
    raw & 1 != 0
}

fn focus_from_hypr(win: Option<&Value>, ws: Option<&Value>) -> FocusState {
    let class = win
        .and_then(|w| w.get("class"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let internal_mode = win.map(|w| decode_mode(w, "fullscreen")).unwrap_or(0);
    let client_mode = win.map(|w| decode_mode(w, "fullscreenClient")).unwrap_or(0);
    let app_fullscreen = mode_is_fullscreen(internal_mode) || mode_is_fullscreen(client_mode);
    let app_maximized = !app_fullscreen && mode_is_maximized(internal_mode);
    let workspace_fullscreen = ws
        .and_then(|w| w.get("hasfullscreen"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    FocusState {
        class,
        app_fullscreen,
        app_maximized,
        workspace_fullscreen,
    }
}

fn read_focus(sock_cache: &mut Option<PathBuf>) -> FocusState {
    let win = query_hypr(sock_cache, "activewindow");
    let ws = query_hypr(sock_cache, "activeworkspace");
    focus_from_hypr(win.as_ref(), ws.as_ref())
}

/// Case-insensitive glob where `*` matches any run of characters and `?` one.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    let t: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ti;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// First rule whose class pattern matches the focused window class.
fn match_rule<'a>(rules: &'a [AppRule], class: &str) -> Option<&'a AppRule> {
    let class = class.trim();
    if class.is_empty() {
        return None;
    }
    rules
        .iter()
        .find(|r| !r.class.trim().is_empty() && wildcard_match(r.class.trim(), class))
}

/// Decides pause/mute for the current foreground window.
///
/// Precedence for the focused app: its own rule always wins over the global
/// fullscreen/maximized switches (Pause forces freeze, Keep forces playback,
/// Mute only mutes and leaves the pause switches in charge). Without a rule,
/// fullscreen/maximized pause as configured. LWE's built-in fullscreen pause
/// stays active unless a Keep rule exists; in that mode the app launches LWE
/// with `--no-fullscreen-pause` and the supervisor owns fullscreen for it.
fn decide(focus: &FocusState, cfg: &WatcherConfig, _lwe_owns_fullscreen: bool) -> Decision {
    let rule = match_rule(&cfg.rules, &focus.class).map(|r| r.action);
    let fullscreen = focus.is_fullscreen();
    let maximized = focus.is_maximized();

    let rule_pause = rule == Some(RuleAction::Pause);
    let rule_keep = rule == Some(RuleAction::Keep);
    let rule_mute = rule == Some(RuleAction::Mute);

    let base_pause =
        (cfg.fullscreen_pause && fullscreen) || (cfg.maximized_pause && maximized);
    let effective_pause = if rule_pause {
        true
    } else if rule_keep {
        false
    } else {
        base_pause
    };

    // The supervisor owns fullscreen/maximized freeze for both engines; LWE is
    // always launched with --no-fullscreen-pause under Hyprland.
    let pause_lwe = if rule_pause || rule_keep {
        rule_pause
    } else {
        (cfg.maximized_pause && maximized) || (cfg.fullscreen_pause && fullscreen)
    };

    Decision {
        pause_lwe,
        pause_mpvpaper: effective_pause,
        mute: cfg.silent || rule_mute || effective_pause,
    }
}

/// When Auto-Mute is triggered by audio from another app, pause the wallpaper
/// video too (freeze via SIGSTOP) unless the focused app has a `keep` rule.
/// When the external audio stops, the caller's next decide() drops the pause
/// and the watcher sends SIGCONT, resuming playback.
fn apply_automute_pause(
    mut decision: Decision,
    focus: &FocusState,
    cfg: &WatcherConfig,
    external_audio: bool,
) -> Decision {
    if external_audio && cfg.automute && cfg.automute_pause {
        let keep = match_rule(&cfg.rules, &focus.class).map(|r| r.action) == Some(RuleAction::Keep);
        if !keep {
            decision.pause_lwe = true;
            decision.pause_mpvpaper = true;
        }
    }
    decision
}

/// Reads the optional `rules` array and pause switches from livewallpaper.json.
/// Unknown rule actions and empty classes are ignored so a typo never freezes
/// the wallpaper unexpectedly.
fn parse_config(raw: &str) -> WatcherConfig {
    let mut cfg = WatcherConfig::default();
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return cfg;
    };
    cfg.silent = v.get("silent").and_then(Value::as_bool).unwrap_or(false);
    cfg.automute = v.get("automute").and_then(Value::as_bool).unwrap_or(false);
    cfg.automute_pause = v
        .get("automute_pause")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    cfg.fullscreen_pause = v
        .get("fullscreen_pause")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    cfg.maximized_pause = v
        .get("maximized_pause")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if let Some(arr) = v.get("rules").and_then(Value::as_array) {
        for item in arr {
            let class = item
                .get("class")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let action = item
                .get("action")
                .and_then(Value::as_str)
                .and_then(RuleAction::parse);
            if !class.is_empty() {
                if let Some(action) = action {
                    cfg.rules.push(AppRule {
                        class: class.to_string(),
                        action,
                    });
                }
            }
        }
    }
    cfg
}

fn read_config(
    path: &Path,
    last_mtime: &mut Option<SystemTime>,
    cached: &mut WatcherConfig,
) -> WatcherConfig {
    let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
    if mtime == *last_mtime && last_mtime.is_some() {
        return cached.clone();
    }
    *last_mtime = mtime;

    let cfg = fs::read_to_string(path)
        .map(|raw| parse_config(&raw))
        .unwrap_or_default();
    *cached = cfg.clone();
    cfg
}

fn apply_runtime_mute(target_bin: &Path, is_rust_picker: bool, mute: bool) {
    let flag = if is_rust_picker {
        "--live-runtime-mute"
    } else {
        "--runtime-mute"
    };
    let arg = if mute { "1" } else { "0" };
    let Ok(mut child) = Command::new(target_bin)
        .args([flag, arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    // Never let a wedged helper block the supervisor loop.
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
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
                                    || line.starts_with("maximize")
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

/// Wakes the main loop as soon as a PulseAudio/PipeWire stream changes state,
/// so Auto-Mute and its video pause react immediately instead of waiting for
/// the one-second fallback tick. `PR_SET_PDEATHSIG` reaps `pactl subscribe`
/// when the watcher exits; if `pactl` is unavailable the fallback tick remains.
fn spawn_pulse_notifier(notify_pair: Arc<(Mutex<u64>, Condvar)>) {
    std::thread::spawn(move || {
        while RUNNING.load(Ordering::SeqCst) {
            let mut cmd = Command::new("pactl");
            cmd.arg("subscribe")
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            unsafe {
                cmd.pre_exec(|| {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let mut child = match cmd.spawn() {
                Ok(child) => child,
                Err(_) => {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    if !RUNNING.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(line) = line else { break };
                    if line.contains("sink-input") || line.contains("server") {
                        let (lock, cvar) = &*notify_pair;
                        let mut seq = lock.lock().unwrap();
                        *seq = seq.wrapping_add(1);
                        cvar.notify_all();
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if !RUNNING.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

fn print_usage() {
    println!("soberano-wallpaper-watcher-rs — Native Hyprland live wallpaper supervisor");
    println!("Usage:");
    println!("  soberano-wallpaper-watcher-rs           Watch Hyprland + PulseAudio and apply pause/mute rules");
    println!("  soberano-wallpaper-watcher-rs --once    Evaluate the current focus once and print JSON (no side effects)");
    println!("  soberano-wallpaper-watcher-rs --version");
    println!();
    println!("Config: $XDG_CONFIG_HOME/soberano/livewallpaper.json (override: SOBERANO_LIVE_CONFIG)");
    println!("Fields: fullscreen_pause, maximized_pause, automute, automute_pause, silent, rules[{{class, action}}]");
    println!("Rule actions: pause | keep | mute (class accepts * and ? wildcards, case-insensitive)");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_usage();
        return;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("soberano-wallpaper-watcher-rs {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let once = args.iter().any(|a| a == "--once");

    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
    }

    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let config_dir = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
    let cfg_path = env::var_os("SOBERANO_LIVE_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| config_dir.join("soberano/livewallpaper.json"));
    let lwe_owns_fullscreen = env::var("SOBERANO_LWE_PAUSE_OWNED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut last_mtime: Option<SystemTime> = None;
    let mut cached_cfg = WatcherConfig::default();
    let mut sock_cache: Option<PathBuf> = None;

    if once {
        let cfg = read_config(&cfg_path, &mut last_mtime, &mut cached_cfg);
        let focus = read_focus(&mut sock_cache);
        let external_audio = cfg.automute && !cfg.silent && pulse_snapshot().external_audio;
        let decision = apply_automute_pause(
            decide(&focus, &cfg, lwe_owns_fullscreen),
            &focus,
            &cfg,
            external_audio,
        );
        let rule = match_rule(&cfg.rules, &focus.class)
            .map(|r| r.action.as_str())
            .unwrap_or("none");
        let out = serde_json::json!({
            "class": focus.class,
            "fullscreen": focus.is_fullscreen(),
            "maximized": focus.is_maximized(),
            "rule": rule,
            "external_audio": external_audio,
            "pause_lwe": decision.pause_lwe,
            "pause_mpvpaper": decision.pause_mpvpaper,
            "mute": decision.mute || external_audio,
            "automute": cfg.automute,
            "automute_pause": cfg.automute_pause,
            "lwe_fullscreen_owned": lwe_owns_fullscreen,
        });
        println!("{out}");
        return;
    }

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
            .unwrap_or_else(|| {
                PathBuf::from(&home).join("dotfiles/scripts/soberano-livewallpaper.sh")
            });
        (fallback, false)
    };

    let notify_pair = Arc::new((Mutex::new(0u64), Condvar::new()));
    spawn_socket2_notifier(Arc::clone(&notify_pair));
    spawn_pulse_notifier(Arc::clone(&notify_pair));

    let mut last_muted: Option<bool> = None;
    let mut last_wallpaper_ids: Vec<String> = Vec::new();
    let mut lwe_paused: Option<bool> = None;
    let mut mpv_paused: Option<bool> = None;
    let mut last_seq = 0u64;

    while RUNNING.load(Ordering::SeqCst) {
        let cfg = read_config(&cfg_path, &mut last_mtime, &mut cached_cfg);
        let focus = read_focus(&mut sock_cache);
        if !RUNNING.load(Ordering::SeqCst) {
            break;
        }
        let pulse = pulse_snapshot();
        let external_audio = cfg.automute && !cfg.silent && pulse.external_audio;
        let decision = apply_automute_pause(
            decide(&focus, &cfg, lwe_owns_fullscreen),
            &focus,
            &cfg,
            external_audio,
        );

        let should_mute = decision.mute || external_audio;
        // Re-apply mute when a new wallpaper stream appears: PipeWire stream
        // restore can re-create it muted, and an early first tick may have run
        // before the engine registered its audio streams.
        let streams_changed = !pulse.wallpaper_ids.is_empty()
            && pulse.wallpaper_ids != last_wallpaper_ids;

        let lwe_stopped = any_proc_stopped("linux-wallpaperengine");
        let mpv_stopped = any_proc_stopped("mpvpaper");
        let was_paused = lwe_stopped || mpv_stopped;
        let resuming =
            (lwe_stopped && !decision.pause_lwe) || (mpv_stopped && !decision.pause_mpvpaper);

        // `pactl set-sink-input-mute` can block forever while the owning client
        // is frozen by SIGSTOP, which used to wedge the watcher and leave the
        // engine paused. Order matters:
        //   pause: mute while the engine still runs -> SIGSTOP
        //   resume: SIGCONT -> unmute/apply mute while it runs again
        //   already paused: skip PipeWire mutations (frozen engine emits no audio)
        if resuming {
            set_procs_paused("linux-wallpaperengine", decision.pause_lwe, &mut lwe_paused);
            set_procs_paused("mpvpaper", decision.pause_mpvpaper, &mut mpv_paused);
            last_muted = None;
        }
        if !was_paused || resuming {
            if last_muted != Some(should_mute) || streams_changed || resuming {
                apply_runtime_mute(&target_bin, is_rust_picker, should_mute);
                last_muted = Some(should_mute);
            }
        }
        if !resuming {
            // First tick always syncs state (SIGCONT on a stale frozen engine).
            set_procs_paused("linux-wallpaperengine", decision.pause_lwe, &mut lwe_paused);
            set_procs_paused("mpvpaper", decision.pause_mpvpaper, &mut mpv_paused);
        }
        last_wallpaper_ids = pulse.wallpaper_ids;

        let (lock, cvar) = &*notify_pair;
        let guard = lock.lock().unwrap();
        if *guard == last_seq {
            let (new_guard, _) = cvar.wait_timeout(guard, Duration::from_secs(1)).unwrap();
            last_seq = *new_guard;
        } else {
            last_seq = *guard;
        }
    }

    if mpv_paused == Some(true) {
        set_procs_paused("mpvpaper", false, &mut mpv_paused);
    }
    if lwe_paused == Some(true) {
        set_procs_paused("linux-wallpaperengine", false, &mut lwe_paused);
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

    #[test]
    fn config_parses_rules_and_ignores_invalid_entries() {
        let raw = r#"{
            "silent": false,
            "automute": true,
            "automute_pause": false,
            "fullscreen_pause": true,
            "maximized_pause": false,
            "rules": [
                {"class": "Firefox", "action": "keep"},
                {"class": "discord", "action": "mute"},
                {"class": "", "action": "pause"},
                {"class": "game", "action": "bogus"},
                {"class": "obs", "action": "PAUSAR"}
            ]
        }"#;
        let cfg = parse_config(raw);
        assert!(cfg.automute);
        assert!(!cfg.automute_pause);
        assert!(cfg.fullscreen_pause);
        assert!(!cfg.maximized_pause);
        assert_eq!(
            cfg.rules,
            vec![
                AppRule { class: "Firefox".into(), action: RuleAction::Keep },
                AppRule { class: "discord".into(), action: RuleAction::Mute },
                AppRule { class: "obs".into(), action: RuleAction::Pause },
            ]
        );
    }

    #[test]
    fn legacy_config_without_new_fields_keeps_defaults() {
        let cfg = parse_config(r#"{"fps":120,"volume":94,"silent":false,"automute":true,"fullscreen_pause":true}"#);
        assert!(cfg.fullscreen_pause);
        assert!(cfg.maximized_pause);
        assert!(cfg.automute_pause);
        assert!(cfg.rules.is_empty());
        assert!(!cfg.silent);
        assert!(cfg.automute);
        assert_eq!(parse_config("not json"), WatcherConfig::default());
    }

    #[test]
    fn wildcard_match_is_case_insensitive_and_supports_globs() {
        assert!(wildcard_match("firefox", "Firefox"));
        assert!(wildcard_match("fire*", "firefox"));
        assert!(wildcard_match("*discord*", "Discord-Canary"));
        assert!(wildcard_match("steam_?", "steam_a"));
        assert!(!wildcard_match("steam_?", "steam_app"));
        assert!(!wildcard_match("firefox", "firefox-developer-edition"));
        assert!(wildcard_match("*", "anything"));
    }

    fn focus(class: &str, fullscreen: bool, maximized: bool) -> FocusState {
        FocusState {
            class: class.into(),
            app_fullscreen: fullscreen,
            app_maximized: maximized,
            workspace_fullscreen: false,
        }
    }

    #[test]
    fn fullscreen_pause_is_always_owned_by_watcher() {
        let cfg = WatcherConfig::default();
        let f = focus("firefox", true, false);
        // LWE is launched with --no-fullscreen-pause, so the watcher must freeze it.
        for owned in [false, true] {
            let d = decide(&f, &cfg, owned);
            assert!(d.pause_lwe);
            assert!(d.pause_mpvpaper);
            assert!(d.mute);
        }
    }

    #[test]
    fn automute_external_audio_pauses_video_and_resumes_when_it_stops() {
        let mut cfg = WatcherConfig { automute: true, ..WatcherConfig::default() };
        let normal = focus("firefox", false, false);

        // External audio playing: freeze video (and the loop mutes audio).
        let d = apply_automute_pause(decide(&normal, &cfg, false), &normal, &cfg, true);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);

        // External audio stopped: no pause, so the loop sends SIGCONT.
        let d = apply_automute_pause(decide(&normal, &cfg, false), &normal, &cfg, false);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);

        // keep rule keeps the video running even with external audio.
        cfg.rules.push(AppRule { class: "firefox".into(), action: RuleAction::Keep });
        let d = apply_automute_pause(decide(&normal, &cfg, false), &normal, &cfg, true);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        cfg.rules.clear();

        // automute_pause=false: only mute audio, video keeps running.
        cfg.automute_pause = false;
        let d = apply_automute_pause(decide(&normal, &cfg, false), &normal, &cfg, true);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        cfg.automute_pause = true;

        // automute=false: external audio alone never pauses.
        cfg.automute = false;
        let d = apply_automute_pause(decide(&normal, &cfg, false), &normal, &cfg, true);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
    }

    #[test]
    fn plain_mpv_playback_is_counted_as_external_audio_not_wallpaper() {
        let mpv = SinkInput {
            id: "42".into(),
            app_name: "mpv".into(),
            binary: "mpv".into(),
            media_name: "video.mp4".into(),
            client_id: None,
            corked: false,
            mute: false,
            volume_percent: 100,
        };
        assert!(!is_wallpaper_owned_stream(&mpv));
        let mpvpaper = SinkInput {
            binary: "mpvpaper".into(),
            ..mpv.clone()
        };
        assert!(is_wallpaper_owned_stream(&mpvpaper));
        let named = SinkInput {
            app_name: "mpvpaper".into(),
            binary: "mpv".into(),
            ..mpv
        };
        assert!(is_wallpaper_owned_stream(&named));
    }

    #[test]
    fn mpv_labeled_wallpaper_stream_is_owned_through_its_pipewire_client() {
        // Real case: a Wallpaper Engine scene video carrying mpv metadata exposes
        // a sink input whose own application.name is "mpv", but the client that
        // owns it is the linux-wallpaperengine process. It must never count as
        // external audio (otherwise Auto-Mute pauses the engine forever).
        let sinks = r#"
Sink Input #231580
	Client: 231579
	Corked: no
	Mute: no
	Volume: front-left: 76330 / 116% / 3.97 dB,   front-right: 76330 / 116% / 3.97 dB
	Properties:
		application.name = "mpv"
		media.name = "3715653151840396 - mpv"

Sink Input #300
	Client: 299
	Corked: no
	Mute: no
	Volume: front-left: 65536 / 100% / 0,00 dB
	Properties:
		application.name = "mpv"
		application.process.binary = "mpv"
		media.name = "user-video.mp4"
"#;
        let clients = r#"
Client #231579
	Properties:
		application.name = "linux-wallpaperengine"
		application.process.binary = "linux-wallpaperengine"
		application.process.id = "3830829"

Client #299
	Properties:
		application.name = "mpv"
		application.process.binary = "mpv"
		application.process.id = "5555"
"#;
        // Only the real mpv player is external audio; the scene's "mpv" stream is owned by LWE.
        assert!(has_external_audio_playing_with_clients(sinks, clients, &[3830829]));

        let only_wallpaper = sinks.split("Sink Input #300").next().unwrap();
        assert!(!has_external_audio_playing_with_clients(
            only_wallpaper,
            clients,
            &[3830829]
        ));

        // Even if the client's application.name is generic, PID ownership protects it.
        let generic_client = clients.replace("linux-wallpaperengine", "mpv");
        assert!(!has_external_audio_playing_with_clients(
            only_wallpaper,
            &generic_client,
            &[3830829]
        ));
        // Without the engine PID it falls back to names and misclassifies (sanity check).
        assert!(has_external_audio_playing_with_clients(
            only_wallpaper,
            &generic_client,
            &[]
        ));
    }

    #[test]
    fn maximized_pause_can_be_disabled_independently() {
        let f = focus("firefox", false, true);
        let on = WatcherConfig::default();
        let d = decide(&f, &on, false);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);
        assert!(d.mute);

        let off = WatcherConfig { maximized_pause: false, ..WatcherConfig::default() };
        let d = decide(&f, &off, false);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        assert!(!d.mute);

        // A fullscreen window is not treated as merely maximized: with both
        // switches off it resumes even if the app was maximized before fullscreen.
        let both_off = WatcherConfig {
            fullscreen_pause: false,
            maximized_pause: false,
            ..WatcherConfig::default()
        };
        let fs = focus("firefox", true, true);
        let d = decide(&fs, &both_off, false);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        assert!(!d.mute);
        // And with only fullscreen_pause on, it still pauses as fullscreen.
        let d = decide(&fs, &off, false);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);
        assert!(d.mute);
    }

    #[test]
    fn app_rules_override_pause_switches() {
        let mut cfg = WatcherConfig::default();
        cfg.rules.push(AppRule { class: "fire*".into(), action: RuleAction::Keep });
        cfg.rules.push(AppRule { class: "discord".into(), action: RuleAction::Pause });
        cfg.rules.push(AppRule { class: "obs".into(), action: RuleAction::Mute });

        // Keep rule: fullscreen app keeps wallpaper and audio running
        let d = decide(&focus("firefox", true, false), &cfg, true);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        assert!(!d.mute);

        // Pause rule: freezes even a normal window
        let d = decide(&focus("discord", false, false), &cfg, false);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);
        assert!(d.mute);

        // Mute rule: only audio changes; global pause switches still apply
        let d = decide(&focus("obs", false, false), &cfg, false);
        assert!(!d.pause_lwe);
        assert!(!d.pause_mpvpaper);
        assert!(d.mute);
        let d = decide(&focus("obs", true, false), &cfg, false);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);
        assert!(d.mute);

        // Unmatched app + empty desktop class fall back to global switches
        let d = decide(&focus("alacritty", true, false), &cfg, true);
        assert!(d.pause_lwe);
        assert!(d.pause_mpvpaper);
        let d = decide(&FocusState::default(), &cfg, true);
        assert!(!d.pause_lwe && !d.pause_mpvpaper && !d.mute);
    }

    #[test]
    fn focus_parser_distinguishes_maximized_fullscreen_and_desktop() {
        let win = serde_json::json!({
            "class": "firefox",
            "fullscreen": 1,
            "fullscreenClient": 1
        });
        let ws = serde_json::json!({"hasfullscreen": false});
        let f = focus_from_hypr(Some(&win), Some(&ws));
        assert!(f.is_maximized());
        assert!(!f.is_fullscreen());

        let win = serde_json::json!({
            "class": "firefox",
            "fullscreen": 2,
            "fullscreenClient": 2
        });
        let ws = serde_json::json!({"hasfullscreen": true});
        let f = focus_from_hypr(Some(&win), Some(&ws));
        assert!(f.is_fullscreen());
        assert!(!f.is_maximized());

        let f = focus_from_hypr(None, None);
        assert_eq!(f, FocusState::default());
        assert!(!f.is_fullscreen() && !f.is_maximized());
    }
}
