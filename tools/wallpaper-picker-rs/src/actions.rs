//! Native Rust Static & Live Wallpaper Engine.
//!
//! Consolidates `scripts/WallpaperSelect.sh` and `scripts/soberano-livewallpaper.sh`
//! into a single zero-shell, zero-jq, zero-awk execution backend shared between
//! CLI subcommands and the GTK4 Wallpaper Studio UI.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LiveWallpaperConfig {
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_volume")]
    pub volume: u32,
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub automute: bool,
    #[serde(default = "default_true")]
    pub audio_processing: bool,
    #[serde(default = "default_true")]
    pub fullscreen_pause: bool,
    #[serde(default = "default_scaling")]
    pub scaling: String,
    #[serde(default = "default_true")]
    pub mouse_interaction: bool,
    #[serde(default = "default_true")]
    pub parallax: bool,
    #[serde(default = "default_true")]
    pub particles: bool,
}

fn default_fps() -> u32 {
    144
}
fn default_volume() -> u32 {
    50
}
fn default_true() -> bool {
    true
}
fn default_scaling() -> String {
    "fill".to_string()
}

impl Default for LiveWallpaperConfig {
    fn default() -> Self {
        Self {
            fps: 144,
            volume: 50,
            silent: false,
            automute: false,
            audio_processing: true,
            fullscreen_pause: true,
            scaling: "fill".to_string(),
            mouse_interaction: true,
            parallax: true,
            particles: true,
        }
    }
}

pub fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn dirs_or_home_cache() -> PathBuf {
    if let Ok(c) = env::var("XDG_CACHE_HOME") {
        if !c.is_empty() {
            return PathBuf::from(c);
        }
    }
    home_dir().join(".cache")
}

pub fn dirs_or_home_config() -> PathBuf {
    if let Ok(c) = env::var("XDG_CONFIG_HOME") {
        if !c.is_empty() {
            return PathBuf::from(c);
        }
    }
    home_dir().join(".config")
}

pub fn dotfiles_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe().and_then(fs::canonicalize) {
        if let Some(root) = exe.parent().and_then(|d| d.parent()) {
            if root.join("config/wayle/config.toml").is_file() {
                return root.to_path_buf();
            }
        }
    }
    home_dir().join("dotfiles")
}

pub fn get_config_file() -> PathBuf {
    dirs_or_home_config().join("soberano/livewallpaper.json")
}

pub fn atomic_write_string(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if fs::write(&tmp, content).is_ok() && fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        let _ = fs::write(path, content);
    }
}

pub fn load_live_config() -> LiveWallpaperConfig {
    let path = get_config_file();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str(&content) {
            return cfg;
        }
    }
    LiveWallpaperConfig::default()
}

pub fn save_live_config(cfg: &LiveWallpaperConfig) {
    let path = get_config_file();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        atomic_write_string(&path, &format!("{json}\n"));
    }
}

pub fn command_exists(bin: &str) -> bool {
    if bin.contains('/') {
        let p = Path::new(bin);
        return p.is_file() && is_executable(p);
    }
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&paths) {
        let cand = dir.join(bin);
        if cand.is_file() && is_executable(&cand) {
            return true;
        }
    }
    false
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn is_live_engine_installed() -> bool {
    command_exists("linux-wallpaperengine")
}

pub fn is_wallpaper_animator_installed() -> bool {
    home_dir()
        .join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun")
        .is_file()
}

pub fn map_perceptual_volume(slider_val: u32) -> u32 {
    if slider_val == 0 {
        return 0;
    }
    // Perceptual audio curve: slider_val^0.6 scaled to 100%
    let norm = (slider_val.min(100) as f64) / 100.0;
    let mapped = norm.powf(0.6) * 100.0;
    mapped.round().clamp(0.0, 100.0) as u32
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn notify(urgency: &str, app: &str, summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-u", urgency, "-a", app, summary, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Scans `/proc/<pid>/cmdline` in pure Rust (immune to the Linux 15-byte `/proc/pid/comm`
/// truncation that breaks `pgrep -x linux-wallpaperengine`).
fn find_matching_pids<F>(predicate: F) -> Vec<i32>
where
    F: Fn(&[String]) -> bool,
{
    let self_pid = std::process::id() as i32;
    let mut pids = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if pid == self_pid || pid <= 1 {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let argv: Vec<String> = bytes
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        if !argv.is_empty() && predicate(&argv) {
            pids.push(pid);
        }
    }
    pids
}

fn argv0_basename(argv: &[String]) -> &str {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

fn is_proc_running_by_name(name: &str) -> bool {
    !find_matching_pids(|argv| argv0_basename(argv) == name).is_empty()
}

fn kill_procs_by_name(name: &str, sig: i32) {
    for pid in find_matching_pids(|argv| argv0_basename(argv) == name) {
        unsafe {
            let _ = kill(pid, sig);
        }
    }
}

fn kill_watcher_procs() {
    for pid in find_matching_pids(|argv| {
        let base = argv0_basename(argv);
        base.starts_with("soberano-wallpaper-watcher")
    }) {
        unsafe {
            let _ = kill(pid, SIGTERM);
        }
    }
}

pub fn is_live_engine_running() -> bool {
    if run_quiet(
        "systemctl",
        &["--user", "is-active", "--quiet", "soberano-livewallpaper"],
    ) {
        return true;
    }
    is_proc_running_by_name("linux-wallpaperengine")
}

pub fn detect_monitor() -> String {
    if let Ok(out) = Command::new("hyprctl").args(["monitors", "-j"]).output() {
        if out.status.success() {
            if let Ok(monitors) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(arr) = monitors.as_array() {
                    if let Some(focused) = arr
                        .iter()
                        .find(|m| m.get("focused").and_then(|v| v.as_bool()) == Some(true))
                        .and_then(|m| m.get("name"))
                        .and_then(|v| v.as_str())
                    {
                        if !focused.is_empty() {
                            return focused.to_string();
                        }
                    }
                    if let Some(first) = arr
                        .first()
                        .and_then(|m| m.get("name"))
                        .and_then(|v| v.as_str())
                    {
                        if !first.is_empty() {
                            return first.to_string();
                        }
                    }
                }
            }
        }
    }
    "DP-1".to_string()
}

pub fn replace_wayle_wallpaper_toml(content: &str, img_path: &str) -> String {
    let escaped = img_path.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = String::with_capacity(content.len() + 64);
    for line in content.lines() {
        if line.starts_with("wallpaper = ") {
            out.push_str(&format!("wallpaper = \"{escaped}\"\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn update_wayle_config_wallpaper(dotfiles: &Path, img_path: &Path) {
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(content) = fs::read_to_string(&wayle_cfg) {
        let updated = replace_wayle_wallpaper_toml(&content, &img_path.to_string_lossy());
        if updated != content {
            let _ = fs::write(&wayle_cfg, updated);
        }
    }
}

pub fn parse_pactl_sink_inputs(stdout: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut current_id: Option<String> = None;
    let mut matched = false;

    for raw in stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Sink Input #") {
            current_id = Some(rest.trim().to_string());
            matched = false;
            continue;
        }
        if matched {
            continue;
        }
        let is_target = line.contains(r#"application.name = "linux-wallpaperengine""#)
            || line.contains(r#"application.name = "mpv""#)
            || line.contains(r#"application.process.binary = "linux-wallpaperengine""#)
            || line.contains(r#"application.process.binary = "mpvpaper""#);
        if is_target {
            if let Some(ref id) = current_id {
                if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                    ids.push(id.clone());
                    matched = true;
                }
            }
        }
    }
    ids
}

fn pactl_live_sink_input_ids() -> Vec<String> {
    let Ok(out) = Command::new("pactl").args(["list", "sink-inputs"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_pactl_sink_inputs(&String::from_utf8_lossy(&out.stdout))
}

pub fn apply_runtime_volume(vol: u32) {
    let clamped = vol.min(100);
    let vol_arg = format!("{clamped}%");
    for id in pactl_live_sink_input_ids() {
        run_quiet("pactl", &["set-sink-input-volume", &id, &vol_arg]);
    }
}

pub fn set_live_volume(vol: u32) {
    let clamped = vol.min(100);
    let cfg_path = get_config_file();
    if cfg_path.is_file() {
        let mut cfg = load_live_config();
        cfg.volume = clamped;
        save_live_config(&cfg);
    }
    apply_runtime_volume(clamped);
}

pub fn set_runtime_mute(mute: bool) {
    let arg = if mute { "1" } else { "0" };
    for id in pactl_live_sink_input_ids() {
        run_quiet("pactl", &["set-sink-input-mute", &id, arg]);
    }
}

pub fn set_live_mute(mute: bool) {
    let cfg_path = get_config_file();
    if cfg_path.is_file() {
        let mut cfg = load_live_config();
        cfg.silent = mute;
        save_live_config(&cfg);
    }
    set_runtime_mute(mute);
}

pub fn find_workshop_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs = Vec::new();

    // 1. Default Steam library
    let default_ws = home.join(".local/share/Steam/steamapps/workshop/content/431960");
    if default_ws.is_dir() {
        dirs.push(default_ws);
    }

    // 2. Secondary Steam libraries from libraryfolders.vdf
    let vdf_candidates = [
        home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        home.join(".steam/steam/steamapps/libraryfolders.vdf"),
    ];
    for vdf in &vdf_candidates {
        if let Ok(content) = fs::read_to_string(vdf) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("\"path\"") {
                    let parts: Vec<&str> = trimmed.split('"').collect();
                    if parts.len() >= 4 {
                        let ws = PathBuf::from(parts[3]).join("steamapps/workshop/content/431960");
                        if ws.is_dir() && !dirs.contains(&ws) {
                            dirs.push(ws);
                        }
                    }
                }
            }
        }
    }

    // 3. User custom live wallpaper directory
    let user_live = home.join("wallpapers/live");
    let _ = fs::create_dir_all(&user_live);
    if user_live.is_dir() && !dirs.contains(&user_live) {
        dirs.push(user_live);
    }

    // 4. Wallpaper Animator custom/downloaded directories (if present)
    let wa_dirs = [
        home.join(".local/share/wallpaper-animator/wallpapers"),
        home.join(".local/share/wallpaper-animator/downloads"),
        home.join(".local/share/wallpaper-animator/library"),
    ];
    for d in wa_dirs {
        if d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }

    dirs
}

fn stop_live_units_and_procs() {
    run_quiet("systemctl", &["--user", "stop", "soberano-wallpaper-watcher"]);
    run_quiet(
        "systemctl",
        &["--user", "reset-failed", "soberano-wallpaper-watcher"],
    );
    kill_watcher_procs();
    run_quiet("systemctl", &["--user", "stop", "soberano-livewallpaper"]);
    run_quiet(
        "systemctl",
        &["--user", "reset-failed", "soberano-livewallpaper"],
    );
    kill_procs_by_name("linux-wallpaperengine", SIGKILL);
    kill_procs_by_name("mpvpaper", SIGTERM);
}

fn refresh_adaptive_shader(dotfiles: &Path) {
    let theme_bin = dotfiles.join("scripts/soberano-theme-rs");
    if theme_bin.is_file() {
        run_quiet(&theme_bin.to_string_lossy(), &["shader", "refresh"]);
        return;
    }
    let shader_sh = dotfiles.join("config/hypr/scripts/shader-manager.sh");
    if shader_sh.is_file() {
        run_quiet("bash", &[&shader_sh.to_string_lossy(), "refresh"]);
    }
}

pub fn apply_static_wallpaper(img: &Path) -> Result<(), String> {
    if !img.is_file() {
        return Err(format!("Wallpaper não encontrado: {}", img.display()));
    }
    let dotfiles = dotfiles_dir();
    let cache = dirs_or_home_cache();
    let state_file = cache.join("soberano_wallpaper.txt");
    let live_state = cache.join("soberano_livewallpaper.state");
    let scheme_file = cache.join("soberano_matugen_scheme.txt");
    let contrast_file = cache.join("soberano_matugen_contrast.txt");

    let img_str = img.to_string_lossy().into_owned();
    atomic_write_string(&state_file, &format!("{img_str}\n"));

    // Terminate any previous live wallpaper engines and matugen
    stop_live_units_and_procs();
    let _ = fs::remove_file(&live_state);
    kill_procs_by_name("matugen", SIGTERM);

    // Ensure awww-daemon service is active for static rendering
    run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);
    if !is_proc_running_by_name("awww-daemon") && command_exists("awww-daemon") {
        let _ = Command::new("awww-daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        thread::sleep(Duration::from_millis(200));
    }

    // Persist path in Wayle config.toml
    update_wayle_config_wallpaper(&dotfiles, img);

    // Apply smooth 144 FPS wallpaper transition via awww first, then sync Wayle shell state
    run_quiet(
        "awww",
        &[
            "img",
            &img_str,
            "--transition-type",
            "grow",
            "--transition-fps",
            "144",
        ],
    );
    run_quiet("timeout", &["2", "wayle", "wallpaper", "set", &img_str]);

    // Synchronous Matugen color extraction
    let scheme = fs::read_to_string(&scheme_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "vibrant".to_string());

    let bundle_apply = env::var("SOBERANO_BUNDLE_APPLY").unwrap_or_default() == "1";
    let contrast = if !bundle_apply {
        atomic_write_string(&contrast_file, "0.05\n");
        "0.05".to_string()
    } else {
        fs::read_to_string(&contrast_file)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "0.05".to_string())
    };

    let scheme_arg = format!("scheme-{scheme}");
    run_quiet(
        "matugen",
        &[
            "image",
            &img_str,
            "--source-color-index",
            "0",
            "-t",
            &scheme_arg,
            "-m",
            "dark",
            "--prefer",
            "saturation",
            "--contrast",
            &contrast,
        ],
    );

    // Re-tint active themed GLSL screen shader to newly extracted Matugen palette
    refresh_adaptive_shader(&dotfiles);

    let base = img
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper");
    notify(
        "low",
        "Soberano",
        "󰸉 Wallpaper & Matugen",
        &format!("{base} ({scheme})"),
    );
    Ok(())
}

pub fn list_static_wallpapers(wall_dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if !wall_dir.is_dir() {
        return files;
    }
    for entry in WalkDir::new(wall_dir)
        .max_depth(2)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                let low = ext.to_ascii_lowercase();
                if matches!(low.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                    files.push(p.to_path_buf());
                }
            }
        }
    }
    files.sort();
    files
}

fn random_index(len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let mut buf = [0u8; 8];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        if f.read_exact(&mut buf).is_ok() {
            return (u64::from_le_bytes(buf) as usize) % len;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mix = nanos ^ ((std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    (mix as usize) % len
}

pub fn apply_random_wallpaper() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let files = list_static_wallpapers(&wall_dir);
    if files.is_empty() {
        return Err(format!(
            "Nenhum wallpaper encontrado em {}",
            wall_dir.display()
        ));
    }
    let current = fs::read_to_string(dirs_or_home_cache().join("soberano_wallpaper.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()));

    let mut idx = random_index(files.len());
    if files.len() > 1 && current.as_ref() == Some(&files[idx]) {
        idx = (idx + 1) % files.len();
    }
    apply_static_wallpaper(&files[idx])
}

pub fn restore_static_wallpaper() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let state_file = dirs_or_home_cache().join("soberano_wallpaper.txt");
    let default_img = wall_dir.join("Anime-City-Night.webp");

    let mut saved = fs::read_to_string(&state_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_img.clone());

    // Heal stale paths after PNG/JPG -> WebP migration
    if !saved.is_file() {
        let webp_cand = saved.with_extension("webp");
        if webp_cand.is_file() {
            saved = webp_cand;
        }
    }
    if !saved.is_file() && default_img.is_file() {
        saved = default_img;
    }
    if !saved.is_file() {
        if let Some(first) = list_static_wallpapers(&wall_dir).into_iter().next() {
            saved = first;
        }
    }
    if saved.is_file() {
        apply_static_wallpaper(&saved)
    } else {
        Ok(())
    }
}

pub fn run_fuzzel_dmenu(args: &[&str], lines: &[String]) -> Option<String> {
    let mut child = Command::new("fuzzel")
        .arg("--dmenu")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = lines.join("\n") + "\n";
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}

pub fn fuzzel_static_menu() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let state_file = dirs_or_home_cache().join("soberano_wallpaper.txt");
    let current_base = fs::read_to_string(&state_file)
        .ok()
        .and_then(|s| {
            Path::new(s.trim())
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let files = list_static_wallpapers(&wall_dir);
    let mut options = vec!["󰒝  [Aleatório / Random Wallpaper]".to_string()];
    let mut file_map: HashMap<String, PathBuf> = HashMap::new();

    for f in files {
        let rel = f
            .strip_prefix(&wall_dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .into_owned();
        let is_cur = !current_base.is_empty()
            && f.file_name().and_then(|s| s.to_str()) == Some(current_base.as_str());
        if is_cur {
            options.push(format!("👉 {rel}"));
        } else {
            options.push(format!("   {rel}"));
        }
        file_map.insert(rel, f);
    }

    let Some(chosen) = run_fuzzel_dmenu(&["-p", "󰸉 Wallpaper ❯ ", "-w", "52", "-l", "14"], &options)
    else {
        return Ok(());
    };

    if chosen.contains("Aleatório") {
        return apply_random_wallpaper();
    }
    let clean_rel = chosen
        .strip_prefix("👉 ")
        .or_else(|| chosen.strip_prefix("   "))
        .unwrap_or(&chosen);
    if let Some(target) = file_map.get(clean_rel) {
        if target.is_file() {
            return apply_static_wallpaper(target);
        }
    }
    Ok(())
}

fn read_json_string_field(path: &Path, field: &str) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get(field)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn resolve_live_target(raw: &str) -> PathBuf {
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        for ws_dir in find_workshop_dirs() {
            let cand = ws_dir.join(raw);
            if cand.is_dir() {
                return cand;
            }
        }
    }
    PathBuf::from(raw)
}

fn detect_wa_video(target: &Path) -> Option<PathBuf> {
    if target.is_dir() {
        for name in ["video.mp4", "video.webm"] {
            let cand = target.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    } else if target.is_file() {
        if let Some(ext) = target.extension().and_then(|s| s.to_str()) {
            let low = ext.to_ascii_lowercase();
            let has_project_json = target
                .parent()
                .map(|p| p.join("project.json").is_file())
                .unwrap_or(false);
            if matches!(low.as_str(), "mp4" | "webm" | "mkv") && !has_project_json {
                return Some(target.to_path_buf());
            }
        }
    }
    None
}

fn is_video_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp4" | "webm" | "mkv" | "mov" | "avi"
            )
        })
        .unwrap_or(false)
}

fn is_static_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .unwrap_or(false)
}

/// Pure-CPU average Rec.709 luminance via gdk-pixbuf (no display server required).
/// Rejects black fade-in frames (mean luma < 4%) that trigger Matugen's #00daf1 fallback.
pub(crate) fn is_frame_usable(path: &Path) -> bool {
    let Ok(pb) = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 32, 32, true) else {
        return false;
    };
    let w = pb.width().max(0) as usize;
    let h = pb.height().max(0) as usize;
    let n_ch = pb.n_channels().max(0) as usize;
    let stride = pb.rowstride().max(0) as usize;
    if w == 0 || h == 0 || n_ch < 3 || stride < w * n_ch {
        return false;
    }
    // SAFETY: gdk_pixbuf owns a contiguous buffer of at least `h * stride` readable bytes.
    let pixels = unsafe { pb.pixels() };
    let mut sum = 0.0_f64;
    let mut count = 0_u64;
    for y in 0..h {
        let row_off = y * stride;
        for x in 0..w {
            let idx = row_off + x * n_ch;
            if idx + 2 >= pixels.len() {
                break;
            }
            let r = pixels[idx] as f64 / 255.0;
            let g = pixels[idx + 1] as f64 / 255.0;
            let b = pixels[idx + 2] as f64 / 255.0;
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            count += 1;
        }
    }
    count > 0 && (sum / count as f64) >= 0.04
}

pub(crate) fn is_matugen_black_fallback(json_out: &str) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_out) else {
        return false;
    };
    let primary = val
        .pointer("/colors/primary/dark/color")
        .or_else(|| val.pointer("/colors/primary/default/color"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let surface = val
        .pointer("/colors/surface/dark/color")
        .or_else(|| val.pointer("/colors/surface/default/color"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    primary.eq_ignore_ascii_case("#00daf1") && surface.eq_ignore_ascii_case("#091517")
}

fn matugen_would_fallback_black(img: &Path, scheme_arg: &str, contrast: &str) -> bool {
    let img_str = img.to_string_lossy().into_owned();
    let Ok(out) = Command::new("matugen")
        .args([
            "image",
            &img_str,
            "--source-color-index",
            "0",
            "-t",
            scheme_arg,
            "-m",
            "dark",
            "--prefer",
            "dominant",
            "--contrast",
            contrast,
            "--dry-run",
            "-j",
            "hex",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    is_matugen_black_fallback(&String::from_utf8_lossy(&out.stdout))
}

pub(crate) fn find_live_video_source(target: &Path, wa_video: Option<&Path>) -> Option<PathBuf> {
    if let Some(v) = wa_video {
        if v.is_file() {
            return Some(v.to_path_buf());
        }
    }
    if target.is_file() && is_video_ext(target) {
        return Some(target.to_path_buf());
    }
    if target.is_dir() {
        if let Some(rel) = read_json_string_field(&target.join("project.json"), "file") {
            let cand = target.join(rel);
            if cand.is_file() && is_video_ext(&cand) {
                return Some(cand);
            }
        }
        if let Ok(entries) = fs::read_dir(target) {
            let mut vids: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_video_ext(p))
                .collect();
            vids.sort();
            if let Some(first) = vids.into_iter().next() {
                return Some(first);
            }
        }
    }
    None
}

fn extract_video_frame(video: &Path, out_png: &Path) -> bool {
    let vid_s = video.to_string_lossy().into_owned();
    let out_s = out_png.to_string_lossy().into_owned();
    if let Some(p) = out_png.parent() {
        let _ = fs::create_dir_all(p);
    }

    if command_exists("ffmpeg") {
        // Try representative timestamps past black fade-ins, then thumbnail filter
        let attempts: &[&[&str]] = &[
            &["-y", "-loglevel", "error", "-ss", "5", "-i", &vid_s, "-frames:v", "1", "-vf", "scale=640:-1", &out_s],
            &["-y", "-loglevel", "error", "-ss", "2", "-i", &vid_s, "-frames:v", "1", "-vf", "scale=640:-1", &out_s],
            &["-y", "-loglevel", "error", "-i", &vid_s, "-vf", "thumbnail=24,scale=640:-1", "-frames:v", "1", &out_s],
        ];
        for args in attempts {
            let _ = fs::remove_file(out_png);
            if run_quiet("timeout", &[&["8", "ffmpeg"][..], args].concat()) && is_frame_usable(out_png) {
                return true;
            }
        }
    }

    if command_exists("ffmpegthumbnailer") {
        let _ = fs::remove_file(out_png);
        if run_quiet(
            "timeout",
            &["8", "ffmpegthumbnailer", "-i", &vid_s, "-o", &out_s, "-s", "640", "-t", "25%"],
        ) && is_frame_usable(out_png)
        {
            return true;
        }
    }
    let _ = fs::remove_file(out_png);
    false
}

fn extract_gif_midframe(gif: &Path, out_png: &Path) -> bool {
    let gif_s = gif.to_string_lossy().into_owned();
    let out_s = out_png.to_string_lossy().into_owned();
    if let Some(p) = out_png.parent() {
        let _ = fs::create_dir_all(p);
    }

    if command_exists("ffmpeg") {
        let _ = fs::remove_file(out_png);
        if run_quiet(
            "timeout",
            &[
                "6",
                "ffmpeg",
                "-y",
                "-loglevel",
                "error",
                "-i",
                &gif_s,
                "-vf",
                "thumbnail=24,scale=512:-1",
                "-frames:v",
                "1",
                &out_s,
            ],
        ) && is_frame_usable(out_png)
        {
            return true;
        }
    }
    if command_exists("magick") {
        let _ = fs::remove_file(out_png);
        let gif_mid = format!("{gif_s}[50%]");
        if run_quiet("timeout", &["6", "magick", &gif_mid, &out_s]) && is_frame_usable(out_png) {
            return true;
        }
    }
    let _ = fs::remove_file(out_png);
    false
}

fn extract_scene_screenshot(target: &Path, out_png: &Path) -> bool {
    if !is_live_engine_installed() || !target.is_dir() {
        return false;
    }
    let has_scene = target.join("scene.pkg").is_file()
        || target.join("gifscene.pkg").is_file()
        || target.join("project.json").is_file();
    if !has_scene {
        return false;
    }
    if let Some(p) = out_png.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::remove_file(out_png);
    let out_s = out_png.to_string_lossy().into_owned();
    let tgt_s = target.to_string_lossy().into_owned();
    if run_quiet(
        "timeout",
        &[
            "8",
            "linux-wallpaperengine",
            "--silent",
            "--screenshot",
            &out_s,
            "--screenshot-delay",
            "25",
            &tgt_s,
        ],
    ) && is_frame_usable(out_png)
    {
        return true;
    }
    let _ = fs::remove_file(out_png);
    false
}

fn resolve_live_palette_image(
    target: &Path,
    wa_video: Option<&Path>,
    item_id: &str,
    cache: &Path,
) -> Option<PathBuf> {
    let safe_id: String = item_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let cached_frame = cache
        .join("soberano_thumbnails")
        .join(format!("palette_{safe_id}.png"));

    // 1. Reuse already-verified extracted real frame
    if cached_frame.is_file() && is_frame_usable(&cached_frame) {
        return Some(cached_frame);
    }

    // 2. Real frame from video source (Workshop mp4/webm or Wallpaper Animator video)
    if let Some(vid) = find_live_video_source(target, wa_video) {
        if extract_video_frame(&vid, &cached_frame) {
            return Some(cached_frame);
        }
    }

    // 3. Static full-res image declared in project.json ("file": "bg.jpg")
    if target.is_dir() {
        if let Some(rel) = read_json_string_field(&target.join("project.json"), "file") {
            let cand = target.join(rel);
            if cand.is_file() && is_static_image_ext(&cand) && is_frame_usable(&cand) {
                return Some(cand);
            }
        }
    }

    // 4. Rendered real screenshot for Wallpaper Engine scene.pkg / gifscene.pkg
    if extract_scene_screenshot(target, &cached_frame) {
        return Some(cached_frame);
    }

    // 5. High-res static preview images (skipping animated GIFs)
    let hires_preview = cache
        .join("soberano_thumbnails")
        .join(format!("hires_{item_id}.jpg"));
    if hires_preview.is_file() && is_frame_usable(&hires_preview) {
        return Some(hires_preview);
    }
    if target.is_dir() {
        for cand in ["thumb.jpg", "image.png", "preview.jpg", "preview.png", "preview.webp"] {
            let p = target.join(cand);
            if p.is_file() && is_frame_usable(&p) {
                return Some(p);
            }
        }
        // 6. Last resort: extract representative non-black mid-frame from preview.gif (never pass raw GIF!)
        let gif = target.join("preview.gif");
        if gif.is_file() && extract_gif_midframe(&gif, &cached_frame) {
            return Some(cached_frame);
        }
    } else if target.is_file() {
        let parent = target.parent().unwrap_or_else(|| Path::new("/"));
        for cand in ["thumb.jpg", "image.png", "preview.jpg", "preview.png", "preview.webp"] {
            let p = parent.join(cand);
            if p.is_file() && is_frame_usable(&p) {
                return Some(p);
            }
        }
        if is_static_image_ext(target) && is_frame_usable(target) {
            return Some(target.to_path_buf());
        }
    }
    None
}

pub fn restore_wallpaper_smart() -> Result<(), String> {
    let cache = dirs_or_home_cache();
    let live_state = cache.join("soberano_livewallpaper.state");
    if let Ok(raw) = fs::read_to_string(&live_state) {
        let saved = raw.trim();
        if !saved.is_empty() {
            let resolved = resolve_live_target(saved);
            if resolved.exists()
                && (detect_wa_video(&resolved).is_some() || is_live_engine_installed())
            {
                return apply_live_wallpaper(saved);
            }
        }
    }
    restore_static_wallpaper()
}

pub fn apply_live_wallpaper(target_arg: &str) -> Result<(), String> {
    let target = resolve_live_target(target_arg);
    let wa_video = detect_wa_video(&target);

    if wa_video.is_none() && !is_live_engine_installed() {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Engine Ausente",
            "O linux-wallpaperengine não está instalado. Ative pelo instalador ou instale 'linux-wallpaperengine-git'.",
        );
        return Err("Aviso: linux-wallpaperengine não está instalado no sistema.".to_string());
    }

    if !target.exists() {
        notify(
            "critical",
            "Soberano Wallpapers",
            "Erro ao Carregar Wallpaper",
            &format!("Caminho ou ID inválido: {}", target.display()),
        );
        return Err(format!("Caminho ou ID inválido: {}", target.display()));
    }

    let cfg = load_live_config();
    let mon = detect_monitor();
    let dotfiles = dotfiles_dir();
    let cache = dirs_or_home_cache();
    let state_file = cache.join("soberano_livewallpaper.state");
    let scheme_file = cache.join("soberano_matugen_scheme.txt");
    let contrast_file = cache.join("soberano_matugen_contrast.txt");

    // 1. Cleanly terminate any running live wallpaper and suspend awww-daemon
    stop_live_units_and_procs();
    run_quiet("systemctl", &["--user", "stop", "awww-daemon.service"]);
    kill_procs_by_name("awww-daemon", SIGKILL);

    // 2. Extract real representative frame for palette & title (never raw black-frame preview.gif)
    let item_id = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("live");
    let palette_img = resolve_live_palette_image(&target, wa_video.as_deref(), item_id, &cache);

    let mut title = item_id.to_string();
    if target.is_dir() {
        if let Some(t) = read_json_string_field(&target.join("project.json"), "title")
            .or_else(|| read_json_string_field(&target.join("meta.json"), "title"))
        {
            title = t;
        }
    } else if let Some(parent) = target.parent() {
        if let Some(t) = read_json_string_field(&parent.join("meta.json"), "title") {
            title = t;
        }
    }

    if let Some(ref prev) = palette_img {
        if prev.is_file() {
            let scheme = fs::read_to_string(&scheme_file)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "vibrant".to_string());
            let contrast = fs::read_to_string(&contrast_file)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "0.0".to_string());
            let scheme_arg = format!("scheme-{scheme}");
            if !matugen_would_fallback_black(prev, &scheme_arg, &contrast) {
                kill_procs_by_name("matugen", SIGTERM);
                let prev_str = prev.to_string_lossy().into_owned();
                run_quiet(
                    "matugen",
                    &[
                        "image",
                        &prev_str,
                        "--source-color-index",
                        "0",
                        "-t",
                        &scheme_arg,
                        "-m",
                        "dark",
                        "--prefer",
                        "dominant",
                        "--contrast",
                        &contrast,
                    ],
                );
                update_wayle_config_wallpaper(&dotfiles, prev);
                run_quiet("timeout", &["2", "wayle", "wallpaper", "set", &prev_str]);
                refresh_adaptive_shader(&dotfiles);
            }
        }
    }

    let target_str = target.to_string_lossy().into_owned();

    // 3. Standalone video / Wallpaper Animator folder -> mpvpaper
    if let Some(video_file) = wa_video {
        let mut mpvpaper_cmd = "mpvpaper".to_string();
        if !command_exists("mpvpaper") {
            let bundled = home_dir()
                .join(".local/share/Steam/steamapps/common/Wallpaper Animator/usr/bin/mpvpaper");
            if bundled.is_file() && is_executable(&bundled) {
                mpvpaper_cmd = bundled.to_string_lossy().into_owned();
            }
        }
        let audio_opts = if cfg.silent {
            "loop no-audio".to_string()
        } else {
            format!("loop volume={}", map_perceptual_volume(cfg.volume))
        };
        let vid_str = video_file.to_string_lossy().into_owned();
        run_quiet(
            "systemd-run",
            &[
                "--user",
                "--unit=soberano-livewallpaper",
                &mpvpaper_cmd,
                "-p",
                "-o",
                &audio_opts,
                &mon,
                &vid_str,
            ],
        );
        atomic_write_string(&state_file, &format!("{target_str}\n"));
        notify(
            "normal",
            "Soberano Wallpapers",
            "🎬 Live Wallpaper IA Ativo",
            &format!("{title} ({mon} • mpvpaper • Vol: {}%)", cfg.volume),
        );
        return Ok(());
    }

    // 4. Assemble linux-wallpaperengine flags
    let fps_str = cfg.fps.to_string();
    let eff_vol_str = map_perceptual_volume(cfg.volume).to_string();
    let mut cmd_args: Vec<&str> = vec![
        "--user",
        "--unit=soberano-livewallpaper",
        "linux-wallpaperengine",
        "--screen-root",
        &mon,
        "--fps",
        &fps_str,
        "--scaling",
        &cfg.scaling,
        "--clamp",
        "border",
        "--layer",
        "background",
    ];

    if cfg.silent {
        cmd_args.push("--silent");
    } else {
        cmd_args.push("--volume");
        cmd_args.push(&eff_vol_str);
    }

    // Dynamic workspace/focus auto-mute is handled by soberano-wallpaper-watcher-rs
    cmd_args.push("--noautomute");

    if !cfg.audio_processing {
        cmd_args.extend_from_slice(&[
            "--no-audio-processing",
            "--set-property",
            "audioresponsive=0",
            "--set-property",
            "glitchaudioresponsive=0",
            "--set-property",
            "visualizer=0",
            "--set-property",
            "audiobars1=0",
            "--set-property",
            "audiovisualiser=0",
            "--set-property",
            "rain=0",
        ]);
    } else {
        cmd_args.extend_from_slice(&[
            "--set-property",
            "audioresponsive=1",
            "--set-property",
            "glitchaudioresponsive=1",
            "--set-property",
            "visualizer=1",
            "--set-property",
            "audiobars1=1",
            "--set-property",
            "audiovisualiser=1",
            "--set-property",
            "rain=1",
        ]);
    }

    if cfg.fullscreen_pause {
        cmd_args.push("--fullscreen-pause-only-active");
    } else {
        cmd_args.push("--no-fullscreen-pause");
    }

    if !cfg.mouse_interaction {
        cmd_args.extend_from_slice(&["--disable-mouse", "--set-property", "mouseinfluence=0"]);
    } else {
        cmd_args.extend_from_slice(&["--set-property", "mouseinfluence=1"]);
    }

    if !cfg.parallax {
        cmd_args.push("--disable-parallax");
    }

    if !cfg.particles {
        cmd_args.extend_from_slice(&["--disable-particles", "--set-property", "particles=0"]);
    } else {
        cmd_args.extend_from_slice(&["--set-property", "particles=1"]);
    }

    cmd_args.push(&target_str);

    run_quiet("systemd-run", &cmd_args);

    let watcher_bin = dotfiles.join("scripts/soberano-wallpaper-watcher-rs");
    if watcher_bin.is_file() {
        let watcher_str = watcher_bin.to_string_lossy().into_owned();
        run_quiet(
            "systemd-run",
            &["--user", "--unit=soberano-wallpaper-watcher", &watcher_str],
        );
    }

    atomic_write_string(&state_file, &format!("{target_str}\n"));
    notify(
        "normal",
        "Soberano Wallpapers",
        "󰸉 Live Wallpaper Ativo",
        &format!("{title} ({mon} • {} FPS • Vol: {}%)", cfg.fps, cfg.volume),
    );
    Ok(())
}

pub fn stop_live_wallpaper() -> Result<(), String> {
    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    stop_live_units_and_procs();
    let _ = fs::remove_file(&state_file);

    run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);

    // Restore static wallpaper asynchronously via self `--restore-static`
    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .arg("--restore-static")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let _ = restore_static_wallpaper();
    }

    notify(
        "low",
        "Soberano Wallpapers",
        "󰸉 Wallpaper Estático Restaurado",
        "Engine animado encerrado • awww 144Hz ativo",
    );
    Ok(())
}

pub fn reload_live_wallpaper() -> Result<(), String> {
    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    if let Ok(raw) = fs::read_to_string(&state_file) {
        let current = raw.trim();
        if !current.is_empty() && Path::new(current).exists() {
            return apply_live_wallpaper(current);
        }
    }
    notify(
        "low",
        "Soberano Wallpapers",
        "Nenhum Live Wallpaper Ativo",
        "Inicie um wallpaper animado pela galeria antes de recarregar.",
    );
    Ok(())
}

pub fn launch_wa_studio_detached() -> Result<(), String> {
    let wa_run = home_dir().join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun");
    if !wa_run.is_file() || !is_executable(&wa_run) {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Animator Ausente",
            "O aplicativo não foi encontrado na biblioteca Steam.",
        );
        return Err("Wallpaper Animator não encontrado.".to_string());
    }

    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    stop_live_units_and_procs();
    let _ = fs::remove_file(&state_file);

    notify(
        "normal",
        "Soberano Wallpapers",
        "✨ Wallpaper Animator Studio",
        "Iniciando estúdio de IA... Ao fechar, o wallpaper estático será restaurado.",
    );

    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .arg("--wa-studio-supervisor")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        return run_wa_studio_supervisor();
    }
    Ok(())
}

fn run_wa_studio_supervisor() -> Result<(), String> {
    let wa_run = home_dir().join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun");
    if !wa_run.is_file() {
        return Err("Wallpaper Animator AppRun ausente.".to_string());
    }
    let _ = Command::new(&wa_run)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    kill_procs_by_name("mpvpaper", SIGTERM);
    run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);
    let _ = restore_static_wallpaper();
    notify(
        "low",
        "Soberano Wallpapers",
        "󰸉 Wallpaper Restaurado",
        "Wallpaper Animator encerrado • awww restaurado com sucesso.",
    );
    Ok(())
}

pub fn fuzzel_live_menu() -> Result<(), String> {
    if !is_live_engine_installed() {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Engine Ausente",
            "O linux-wallpaperengine não está instalado. Ative pelo instalador ou instale 'linux-wallpaperengine-git'.",
        );
        return Err("linux-wallpaperengine não está instalado.".to_string());
    }

    let mut items = vec!["⏹ [Parar Wallpaper Animado / Voltar ao Estático]".to_string()];
    let mut paths = vec!["__STOP__".to_string()];

    if is_wallpaper_animator_installed() {
        items.push("✨ [Abrir Wallpaper Animator Studio (Steam AI)]".to_string());
        paths.push("__WALLPAPER_ANIMATOR_STUDIO__".to_string());
    }

    for ws_dir in find_workshop_dirs() {
        let Ok(entries) = fs::read_dir(&ws_dir) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();

        for item in subdirs {
            let base = item
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown");
            let mut title = base.to_string();
            let mut item_type = "Unknown".to_string();

            let proj = item.join("project.json");
            if proj.is_file() {
                if let Some(t) = read_json_string_field(&proj, "title") {
                    title = t;
                }
                if let Some(t) = read_json_string_field(&proj, "type") {
                    item_type = t;
                }
            } else if fs::read_dir(&item)
                .map(|rd| {
                    rd.flatten().any(|e| {
                        e.path()
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s.eq_ignore_ascii_case("mp4"))
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false)
            {
                item_type = "Video".to_string();
            }

            items.push(format!("󰑋 {title} [{item_type} • {base}]"));
            paths.push(item.to_string_lossy().into_owned());
        }
    }

    if items.len() <= 1 {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Oficina Steam Vazia",
            "Nenhum wallpaper animado encontrado no Wallpaper Engine (AppID 431960).\nBaixe na Oficina da Steam ou coloque pastas em ~/wallpapers/live/",
        );
        return Ok(());
    }

    let Some(idx_str) = run_fuzzel_dmenu(
        &[
            "--index",
            "--prompt",
            "󰑋 Live Wallpaper Engine > ",
            "--width",
            "50",
        ],
        &items,
    ) else {
        return Ok(());
    };

    let Ok(idx) = idx_str.parse::<usize>() else {
        return Ok(());
    };
    let Some(chosen) = paths.get(idx) else {
        return Ok(());
    };

    match chosen.as_str() {
        "__STOP__" => stop_live_wallpaper(),
        "__WALLPAPER_ANIMATOR_STUDIO__" => launch_wa_studio_detached(),
        target => apply_live_wallpaper(target),
    }
}

pub fn print_live_status() {
    if is_live_engine_running() {
        let state = fs::read_to_string(dirs_or_home_cache().join("soberano_livewallpaper.state"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_string());
        println!("active: {state}");
    } else {
        println!("inactive");
    }
}

fn print_help() {
    println!(
        "wallpaper-picker-rs {} — Soberano Wallpaper Studio + Motor Estático & Live\n\
         \n\
         Uso:\n\
           wallpaper-picker-rs                      Abre o Soberano Wallpaper Studio (GTK4)\n\
           wallpaper-picker-rs --apply <arquivo>    Aplica wallpaper estático (awww + Wayle + Matugen)\n\
           wallpaper-picker-rs --random             Aplica um wallpaper estático aleatório\n\
           wallpaper-picker-rs --restore            Restaura o último wallpaper salvo (live ou estático)\n\
           wallpaper-picker-rs --restore-static     Força restauração do último wallpaper estático\n\
           wallpaper-picker-rs --fuzzel             Abre seletor rápido de wallpaper estático via Fuzzel\n\
           wallpaper-picker-rs --live [caminho|id]  Aplica live wallpaper (ou abre menu Fuzzel se omitido)\n\
           wallpaper-picker-rs --live-stop          Encerra live wallpaper e restaura awww estático\n\
           wallpaper-picker-rs --live-reload        Recarrega o live wallpaper ativo com config atual\n\
           wallpaper-picker-rs --live-volume <0-100> Ajusta volume no livewallpaper.json + PipeWire\n\
           wallpaper-picker-rs --live-mute <0|1>    Define mudo persistente + PipeWire\n\
           wallpaper-picker-rs --live-runtime-mute <0|1> Mudo dinâmico PipeWire (usado pelo watcher)\n\
           wallpaper-picker-rs --live-status        Exibe estado (active: ... | inactive)\n\
           wallpaper-picker-rs --live-toggle        Para live wallpaper se ativo, ou abre seletor\n\
           wallpaper-picker-rs --live-menu          Abre seletor Fuzzel de live wallpapers\n\
           wallpaper-picker-rs --launch-wa-studio   Inicia Wallpaper Animator Studio com auto-restore\n\
           wallpaper-picker-rs --refresh-cache      Reindexa cache do catálogo (estático + Steam + IA)\n\
           wallpaper-picker-rs -h, --help           Exibe esta ajuda\n\
           wallpaper-picker-rs -V, --version        Exibe a versão",
        env!("CARGO_PKG_VERSION")
    );
}

fn finish(res: Result<(), String>) -> Option<i32> {
    match res {
        Ok(()) => Some(0),
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

/// Handles non-GUI CLI subcommands before GTK4 initializes.
/// Returns `Some(exit_code)` when handled, or `None` to proceed into GTK4 UI.
pub fn try_handle_cli(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    match first {
        "-h" | "--help" => {
            print_help();
            Some(0)
        }
        "-V" | "--version" => {
            println!("wallpaper-picker-rs {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        "--apply" => {
            let Some(path) = args.get(1) else {
                eprintln!("Uso: wallpaper-picker-rs --apply <arquivo>");
                return Some(1);
            };
            finish(apply_static_wallpaper(Path::new(path)))
        }
        "--random" => finish(apply_random_wallpaper()),
        "--restore" => finish(restore_wallpaper_smart()),
        "--restore-static" => finish(restore_static_wallpaper()),
        "--fuzzel" => finish(fuzzel_static_menu()),
        "--live" => {
            if let Some(target) = args.get(1) {
                finish(apply_live_wallpaper(target))
            } else {
                finish(fuzzel_live_menu())
            }
        }
        "--live-stop" => finish(stop_live_wallpaper()),
        "--live-reload" => finish(reload_live_wallpaper()),
        "--live-volume" => {
            let vol = args
                .get(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(50);
            set_live_volume(vol);
            Some(0)
        }
        "--live-mute" => {
            let mute = args.get(1).map(|s| s == "1" || s == "true").unwrap_or(true);
            set_live_mute(mute);
            Some(0)
        }
        "--live-runtime-mute" => {
            let mute = args.get(1).map(|s| s == "1" || s == "true").unwrap_or(true);
            set_runtime_mute(mute);
            Some(0)
        }
        "--live-status" => {
            print_live_status();
            Some(0)
        }
        "--live-toggle" => {
            if is_live_engine_running() {
                finish(stop_live_wallpaper())
            } else {
                finish(fuzzel_live_menu())
            }
        }
        "--live-menu" => finish(fuzzel_live_menu()),
        "--launch-wa-studio" => finish(launch_wa_studio_detached()),
        "--wa-studio-supervisor" => finish(run_wa_studio_supervisor()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perceptual_volume_curve_monotonic_and_clamped() {
        assert_eq!(map_perceptual_volume(0), 0);
        assert_eq!(map_perceptual_volume(20), 38);
        assert_eq!(map_perceptual_volume(50), 66);
        assert_eq!(map_perceptual_volume(100), 100);
        assert_eq!(map_perceptual_volume(150), 100);
    }

    #[test]
    fn pactl_parser_matches_wallpaperengine_and_mpv_only() {
        let sample = r#"
Sink Input #42
	Driver: PipeWire
	Properties:
		application.name = "Firefox"
		application.process.binary = "firefox"

Sink Input #107
	Driver: PipeWire
	Properties:
		application.name = "linux-wallpaperengine"
		application.process.binary = "linux-wallpaperengine"

Sink Input #219
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		application.process.binary = "mpvpaper"
"#;
        let ids = parse_pactl_sink_inputs(sample);
        assert_eq!(ids, vec!["107".to_string(), "219".to_string()]);
    }

    #[test]
    fn wayle_wallpaper_line_replacement_preserves_other_lines() {
        let orig = "[modules.wallpaper]\nwallpaper = \"/old/path.png\"\ncycling = false\n";
        let next = replace_wayle_wallpaper_toml(orig, "/home/user/dotfiles/wallpapers/New.webp");
        assert!(next.contains("wallpaper = \"/home/user/dotfiles/wallpapers/New.webp\""));
        assert!(next.contains("cycling = false"));
        assert!(!next.contains("/old/path.png"));
    }

    #[test]
    fn matugen_black_fallback_detector_matches_only_fallback_signature() {
        let black_json = r##"{"colors":{"primary":{"dark":{"color":"#00daf1"}},"surface":{"dark":{"color":"#091517"}}}}"##;
        let pink_json = r##"{"colors":{"primary":{"dark":{"color":"#ffade0"}},"surface":{"dark":{"color":"#1b1017"}}}}"##;
        assert!(is_matugen_black_fallback(black_json));
        assert!(!is_matugen_black_fallback(pink_json));
        assert!(!is_matugen_black_fallback("not json"));
    }

    #[test]
    fn find_live_video_source_resolves_project_json_file() {
        let dir = env::temp_dir().join(format!("soberano-live-vid-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Comp 1_3_1.mp4"), b"dummy").unwrap();
        fs::write(
            dir.join("project.json"),
            r#"{"title":"Demo","file":"Comp 1_3_1.mp4","type":"video"}"#,
        )
        .unwrap();
        let found = find_live_video_source(&dir, None);
        assert_eq!(found, Some(dir.join("Comp 1_3_1.mp4")));
        let _ = fs::remove_dir_all(&dir);
    }
}
