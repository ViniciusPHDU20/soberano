mod hibernate;
mod hw;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use crate::hibernate::{print_hibernate_status, run_hibernate_setup, trigger_hibernate};
use crate::hw::{
    apply_hw_action, cpu_freq_bounds_ghz, cpu_name, cpu_threads, print_probe,
    set_user_nvidia_powermizer, set_user_powerprofilesctl, HwAction,
};

const HARDENED_HELPER_PATH: &str = "/usr/local/libexec/soberano-power-helper";
const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn geteuid() -> u32;
    fn isatty(fd: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

fn find_hypr_socket() -> Option<PathBuf> {
    let base = runtime_dir().join("hypr");
    if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let trimmed = sig.trim();
        if !trimmed.is_empty() {
            let cand = base.join(trimmed).join(".socket.sock");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    let entries = fs::read_dir(&base).ok()?;
    entries
        .flatten()
        .filter_map(|e| {
            let sock = e.path().join(".socket.sock");
            if !sock.exists() {
                return None;
            }
            let mtime = fs::metadata(&sock)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            Some((mtime, sock))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

pub fn parse_hypr_activewindow_pid(json: &str) -> Option<i32> {
    let needle = "\"pid\"";
    let mut from = 0usize;
    while let Some(rel) = json[from..].find(needle) {
        let after_key = from + rel + needle.len();
        let rest = json[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val = after_colon.trim_start();
            let mut end = 0usize;
            for (idx, ch) in val.char_indices() {
                if ch.is_ascii_digit() {
                    end = idx + ch.len_utf8();
                } else {
                    break;
                }
            }
            if end > 0 {
                if let Ok(pid) = val[..end].parse::<i32>() {
                    if pid > 1 {
                        return Some(pid);
                    }
                }
            }
            return None;
        }
        from = after_key;
    }
    None
}

fn hypr_socket_send(req: &[u8]) -> Option<String> {
    let sock = find_hypr_socket()?;
    let mut stream = UnixStream::connect(&sock).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    stream.write_all(req).ok()?;
    let mut buf = Vec::with_capacity(4096);
    stream.read_to_end(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

/// Kills the focused Hyprland window process natively without bash or `jq`.
/// Sends `SIGTERM`, polls briefly via `kill(pid, 0)`, escalates to `SIGKILL` if
/// still alive, or falls back to `dispatch killactive` when no PID is exposed.
fn kill_active_process() {
    let self_pid = process::id() as i32;
    let active_pid = hypr_socket_send(b"j/activewindow")
        .and_then(|json| parse_hypr_activewindow_pid(&json))
        .filter(|&pid| pid > 1 && pid != self_pid);

    if let Some(pid) = active_pid {
        // SAFETY: Validated positive non-self PID above; POSIX kill() is safe to call.
        unsafe {
            let _ = kill(pid, SIGTERM);
        }
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(10));
            let alive = unsafe { kill(pid, 0) == 0 };
            if !alive {
                return;
            }
        }
        unsafe {
            let _ = kill(pid, SIGKILL);
        }
    } else {
        let ok = hypr_socket_send(b"dispatch hl.dsp.window.close()")
            .is_some_and(|r| r.trim() == "ok");
        if !ok && hypr_socket_send(b"dispatch killactive").is_none() {
            run_quiet("hyprctl", &["dispatch", "hl.dsp.window.close()"]);
        }
    }
}

fn is_root() -> bool {
    // SAFETY: geteuid() is an infallible POSIX syscall with no preconditions.
    unsafe { geteuid() == 0 }
}

struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    fn try_acquire(path: &Path) -> Option<Self> {
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)
            .ok()?;
        // SAFETY: fd is valid for the lifetime of `file`; flock(LOCK_EX|LOCK_NB) never blocks.
        let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc == 0 {
            Some(Self { _file: file })
        } else {
            None
        }
    }
}

fn runtime_dir() -> PathBuf {
    env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

fn cache_dir() -> PathBuf {
    env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".cache"))
}

const HELPER_HINT: &str = " • Tuning root pendente (rode 1x: soberano-power --install-helper)";

fn profile_state_path() -> PathBuf {
    runtime_dir().join("soberano_power_profile.state")
}

fn gamemode_state_path() -> PathBuf {
    runtime_dir().join("hypr_gamemode.state")
}

fn get_current_profile() -> String {
    if gamemode_state_path().exists() {
        return "game".to_string();
    }
    if let Ok(raw) = fs::read_to_string(profile_state_path()) {
        let trimmed = raw.trim();
        if matches!(trimmed, "eco" | "balanced" | "compute" | "game") {
            return trimmed.to_string();
        }
    }
    "balanced".to_string()
}

fn get_under_profile() -> String {
    if let Ok(raw) = fs::read_to_string(profile_state_path()) {
        let trimmed = raw.trim();
        if matches!(trimmed, "eco" | "balanced" | "compute") {
            return trimmed.to_string();
        }
    }
    "balanced".to_string()
}

fn set_profile_state(profile: &str, dry_run: bool) {
    if dry_run {
        return;
    }
    let _ = fs::write(profile_state_path(), profile);
}

fn run_quiet(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn notify(urgency: &str, app: &str, summary: &str, body: &str, dry_run: bool) -> bool {
    if dry_run {
        return true;
    }
    run_quiet("notify-send", &["-u", urgency, "-a", app, summary, body])
}

/// Strictly non-interactive privileged hardware invocation.
///
/// 1. If already root -> apply directly.
/// 2. If root-owned `/usr/local/libexec/soberano-power-helper` exists -> `timeout 5 sudo -n <helper> --apply-hw <action>`.
/// 3. Fallback -> `timeout 5 sudo -n <current_exe> --apply-hw <action>` (works if user has cached sudo).
///
/// Never invokes interactive sudo (zero SIGTTIN hang, zero pam_faillock lockout).
fn invoke_hw_privileged(action: HwAction, dry_run: bool) -> bool {
    if dry_run {
        apply_hw_action(action, true);
        return true;
    }
    if is_root() {
        apply_hw_action(action, false);
        return true;
    }

    let action_arg = action.as_arg();
    let helper = Path::new(HARDENED_HELPER_PATH);
    if helper.is_file() {
        let ok = run_quiet(
            "timeout",
            &["5", "sudo", "-n", HARDENED_HELPER_PATH, "--apply-hw", action_arg],
        );
        if ok {
            return true;
        }
    }

    if let Ok(self_exe) = env::current_exe() {
        if let Some(self_str) = self_exe.to_str() {
            if run_quiet("timeout", &["5", "sudo", "-n", self_str, "--apply-hw", action_arg]) {
                return true;
            }
        }
    }
    false
}

fn parse_live_state_target(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) || Path::new(trimmed).exists() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn saved_live_wallpaper_target() -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join("soberano_livewallpaper.state")).ok()?;
    parse_live_state_target(&raw)
}

fn resolve_wallpaper_picker_bin() -> Option<PathBuf> {
    let repo_bin = home_dir().join("dotfiles/scripts/wallpaper-picker-rs");
    if repo_bin.is_file() {
        return Some(repo_bin);
    }
    let local_bin = home_dir().join(".local/bin/wallpaper-picker-rs");
    if local_bin.is_file() {
        return Some(local_bin);
    }
    None
}

fn spawn_restore_live_wallpaper(target: &str) -> bool {
    let status = if let Some(picker) = resolve_wallpaper_picker_bin() {
        Command::new(picker)
            .args(["--live-restore", target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    } else {
        Command::new("wallpaper-picker-rs")
            .args(["--live-restore", target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    };
    status.map(|s| s.success()).unwrap_or(false)
}

fn spawn_restore_static_wallpaper() {
    if let Some(picker) = resolve_wallpaper_picker_bin() {
        let _ = Command::new(picker)
            .arg("--restore-static")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        return;
    }
    if let Ok(st) = Command::new("wallpaper-picker-rs")
        .arg("--restore-static")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        drop(st);
        return;
    }
    let script = home_dir().join("dotfiles/scripts/WallpaperSelect.sh");
    if script.is_file() {
        let _ = Command::new(script)
            .arg("--restore")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn toggle_gamemode(dry_run: bool) {
    let lock_path = runtime_dir().join("soberano-gamemode.lock");
    let _guard = if dry_run {
        None
    } else {
        match InstanceLock::try_acquire(&lock_path) {
            Some(g) => Some(g),
            None => return, // Another toggle is already running
        }
    };

    let state = gamemode_state_path();
    let cpu = cpu_name();

    if state.exists() {
        // ---- DISABLE GAMEMODE ----
        if dry_run {
            eprintln!("  [dry] Desativar GameMode (restaurar Hyprland/Wayle/Wallpaper + hardware)");
            apply_hw_action(HwAction::GameOffBalanced, true);
            return;
        }
        let _ = fs::remove_file(&state);

        // 1. Restore desktop FIRST — never depends on root privileges.
        // Preserve active live wallpaper selection (never wipe soberano_livewallpaper.state).
        // Restore Wallpaper Engine BEFORE starting Wayle so Wayle opens once with final engine state.
        run_quiet("hyprctl", &["reload"]);
        let restored_live = if let Some(live_target) = saved_live_wallpaper_target() {
            spawn_restore_live_wallpaper(&live_target)
        } else {
            false
        };
        if !restored_live {
            run_quiet("systemctl", &["--user", "reset-failed", "awww-daemon.service"]);
            run_quiet("systemctl", &["--user", "reset-failed", "soberano-bar.service"]);
            run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);
            // Wait for systemd-owned awww-daemon socket + Wayland outputs before starting Soberano Bar
            for _ in 0..40 {
                if let Ok(out) = Command::new("awww")
                    .arg("query")
                    .stdin(Stdio::null())
                    .stderr(Stdio::null())
                    .output()
                {
                    if out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty() {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(50));
            }
            spawn_restore_static_wallpaper();
        }
        run_quiet("systemctl", &["--user", "start", "soberano-bar.service"]);
        run_quiet("pw-metadata", &["-n", "settings", "0", "clock.force-quantum", "0"]);

        // 2. Restore hardware & kernel VM tuning
        let under = get_under_profile();
        let (hw_action, pp_target) = if under == "eco" {
            (HwAction::GameOffEco, "power-saver")
        } else {
            (HwAction::GameOffBalanced, "balanced")
        };
        let hw_ok = invoke_hw_privileged(hw_action, false);
        set_user_powerprofilesctl(pp_target, false);
        set_user_nvidia_powermizer(0, false);

        let wall_label = if restored_live {
            "Soberano Shell & Live Wallpaper Restaurados"
        } else {
            "Soberano Shell & Wallpaper Estático Restaurados"
        };
        let mut body = format!("{cpu} & GPU Dinâmicos • {wall_label} • Efeitos ON");
        if !hw_ok {
            body.push_str(HELPER_HINT);
        }

        // Soberano Bar just started: retry briefly until org.freedesktop.Notifications is up.
        for _ in 0..6 {
            if notify("normal", "GameMode", "🚀 GameMode: DESATIVADO", &body, false) {
                break;
            }
            thread::sleep(Duration::from_millis(700));
        }
    } else {
        // ---- ENABLE GAMEMODE ----
        if dry_run {
            eprintln!("  [dry] Ativar GameMode (parar Soberano Bar/awww, Hyprland bare-metal + hardware)");
            apply_hw_action(HwAction::GameOn, true);
            return;
        }
        let _ = fs::write(&state, "1\n");

        // 1. Visual & compositor strip FIRST — never depends on root privileges.
        // Stop units individually: systemd aborts the whole batch if any listed unit is not loaded.
        run_quiet("systemctl", &["--user", "stop", "soberano-bar.service"]);
        run_quiet("systemctl", &["--user", "stop", "wayle.service"]);
        run_quiet("systemctl", &["--user", "stop", "soberano-wallpaper-watcher"]);
        run_quiet("systemctl", &["--user", "reset-failed", "soberano-wallpaper-watcher"]);
        run_quiet("systemctl", &["--user", "stop", "soberano-livewallpaper"]);
        run_quiet("systemctl", &["--user", "reset-failed", "soberano-livewallpaper"]);
        if !run_quiet("killall", &["-9", "linux-wallpaperengine"]) {
            run_quiet("pkill", &["-9", "-f", r"(^|/)linux-wallpaperengine([[:space:]]|$)"]);
        }
        if !run_quiet("killall", &["-9", "mpvpaper"]) {
            run_quiet("pkill", &["-9", "-x", "mpvpaper"]);
        }
        run_quiet("systemctl", &["--user", "stop", "awww-daemon.service"]);
        if !run_quiet("killall", &["-9", "awww-daemon"]) {
            run_quiet("pkill", &["-9", "-x", "awww-daemon"]);
        }

        run_quiet(
            "hyprctl",
            &[
                "eval",
                "hl.config({\
                    animations = { enabled = false },\
                    decoration = {\
                        screen_shader = '',\
                        shadow = { enabled = false },\
                        blur = { enabled = false },\
                        rounding = 0,\
                        active_opacity = 1.0,\
                        inactive_opacity = 1.0,\
                        dim_inactive = false,\
                        dim_special = 0\
                    },\
                    general = {\
                        gaps_in = 0,\
                        gaps_out = 0,\
                        border_size = 0,\
                        allow_tearing = true\
                    },\
                    misc = {\
                        disable_hyprland_logo = true,\
                        disable_splash_rendering = true,\
                        force_default_wallpaper = 0,\
                        background_color = 0x000000\
                    }\
                })",
            ],
        );
        run_quiet(
            "hyprctl",
            &[
                "eval",
                "hl.window_rule({ name = 'gamemode-opacity', match = { class = '.*' }, opacity = 1.0 })",
            ],
        );
        run_quiet("pw-metadata", &["-n", "settings", "0", "clock.force-quantum", "256"]);

        // 2. Hardware & kernel low-latency tuning
        let hw_ok = invoke_hw_privileged(HwAction::GameOn, false);
        set_user_powerprofilesctl("performance", false);
        set_user_nvidia_powermizer(1, false);

        let mut body = format!("{cpu} Performance • Clocks GPU Travados • Direct Scanout + Tearing ON");
        if !hw_ok {
            body.push_str(HELPER_HINT);
        }
        notify("low", "GameMode", "⚡ GameMode: ESCOVAR BIT ATIVADO", &body, false);
    }
}

fn exit_gamemode_if_active(dry_run: bool) {
    if !gamemode_state_path().exists() {
        return;
    }
    if dry_run {
        eprintln!("  [dry] Desativar GameMode antes de aplicar novo perfil");
        return;
    }
    toggle_gamemode(false);
}

fn apply_eco(dry_run: bool) {
    exit_gamemode_if_active(dry_run);
    let hw_ok = invoke_hw_privileged(HwAction::Eco, dry_run);
    set_user_powerprofilesctl("power-saver", dry_run);
    set_user_nvidia_powermizer(0, dry_run);
    set_profile_state("eco", dry_run);

    let (min_ghz, _) = cpu_freq_bounds_ghz();
    let cpu = cpu_name();
    let mut body = format!("{cpu} travado a {min_ghz:.2} GHz • GPU Fria / Min TDP • Zero Ruído");
    if !hw_ok {
        body.push_str(HELPER_HINT);
    }
    notify(
        "low",
        "Soberano Power",
        &format!("🌿 Perfil: ECO SILENCIOSO ({min_ghz:.2} GHz)"),
        &body,
        dry_run,
    );
}

fn apply_balanced(dry_run: bool) {
    exit_gamemode_if_active(dry_run);
    let hw_ok = invoke_hw_privileged(HwAction::Balanced, dry_run);
    set_user_powerprofilesctl("balanced", dry_run);
    set_user_nvidia_powermizer(0, dry_run);
    set_profile_state("balanced", dry_run);

    let (min_ghz, max_ghz) = cpu_freq_bounds_ghz();
    let cpu = cpu_name();
    let mut body = format!("{cpu} Dinâmico ({min_ghz:.2}–{max_ghz:.2} GHz) • GPU Auto • Desktop Suave");
    if !hw_ok {
        body.push_str(HELPER_HINT);
    }
    notify("normal", "Soberano Power", "⚖️ Perfil: BALANCEADO", &body, dry_run);
}

fn apply_compute(dry_run: bool) {
    exit_gamemode_if_active(dry_run);
    let hw_ok = invoke_hw_privileged(HwAction::Compute, dry_run);
    set_user_powerprofilesctl("performance", dry_run);
    set_user_nvidia_powermizer(1, dry_run);
    set_profile_state("compute", dry_run);

    let threads = cpu_threads();
    let mut body = format!("{threads} Threads em 100% Performance • GPU Desbloqueada • Desktop Ativo");
    if !hw_ok {
        body.push_str(HELPER_HINT);
    }
    notify("normal", "Soberano Power", "⚡ Perfil: COMPUTAÇÃO BRUTA", &body, dry_run);
}

fn apply_game(dry_run: bool) {
    if !gamemode_state_path().exists() {
        toggle_gamemode(dry_run);
    }
}

fn show_menu(dry_run: bool) {
    if dry_run {
        eprintln!("== PLANO ECO ==");
        apply_eco(true);
        eprintln!("\n== PLANO BALANCEADO ==");
        apply_balanced(true);
        eprintln!("\n== PLANO COMPUTAÇÃO ==");
        apply_compute(true);
        return;
    }

    let current = get_current_profile();
    let (min_ghz, _) = cpu_freq_bounds_ghz();
    let threads = cpu_threads();

    let options = [
        ("eco", format!("🌿  Eco Silencioso ({min_ghz:.2} GHz • GPU Fria / Min TDP • Zero Ruído)")),
        ("balanced", "⚖️  Balanceado (Padrão Diário • Clocks Dinâmicos • Efeitos ON)".to_string()),
        ("compute", format!("⚡  Computação / Render ({threads} Threads no Máximo • Desktop ON)")),
        ("game", "🎮  Modo Escovar Bit (Jogos Competitivos • Zero Overhead • Tearing ON)".to_string()),
        ("hybrid", "💤  Dormir Híbrido (Volta em 1s • Hiberna 0W após 30 min)".to_string()),
        ("hibernate", "🌙  Hibernar Agora (Desliga 0W • Retoma sessão exata)".to_string()),
    ];

    let mut menu_text = String::new();
    for (id, label) in &options {
        if *id == current {
            menu_text.push_str(&format!("👉 {label}\n"));
        } else {
            menu_text.push_str(&format!("   {label}\n"));
        }
    }

    let dmenu_bin = env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join("dotfiles/scripts/soberano-launcher-rs"))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fuzzel".to_string());
    let Ok(mut child) = Command::new(&dmenu_bin)
        .args(["--dmenu", "-p", "⚡ Perfil de Energia ❯ ", "-w", "58", "-l", "6"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(menu_text.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else {
        return;
    };
    let chosen = String::from_utf8_lossy(&out.stdout);
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return;
    }
    if chosen.contains("Eco") {
        apply_eco(false);
    } else if chosen.contains("Balanceado") {
        apply_balanced(false);
    } else if chosen.contains("Computação") {
        apply_compute(false);
    } else if chosen.contains("Escovar") {
        apply_game(false);
    } else if chosen.contains("Dormir Híbrido") {
        process::exit(trigger_hibernate(true, dry_run));
    } else if chosen.contains("Hibernar Agora") {
        process::exit(trigger_hibernate(false, dry_run));
    }
}

fn install_hardened_helper() -> i32 {
    // Explicit interactive CLI setup only — never invoked by keybinds.
    if !is_root() && unsafe { isatty(0) == 0 } {
        eprintln!("Erro: --install-helper requer um terminal interativo (TTY) ou execução como root.");
        return 1;
    }

    let src = env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .filter(|p| p.is_file())
        .unwrap_or_else(|| home_dir().join("dotfiles/scripts/soberano-power-rs"));
    if !src.is_file() {
        eprintln!("Erro: binário soberano-power-rs não encontrado em {}", src.display());
        return 1;
    }

    let sudoers_content = "\
# Soberano Power & GameMode Helper (root-owned binary, zero wildcards)
# Installed by soberano-power-rs --install-helper — permits ONLY the 6 fixed hardware tuning profiles.
%wheel ALL=(root) NOPASSWD: \
/usr/local/libexec/soberano-power-helper --apply-hw eco, \
/usr/local/libexec/soberano-power-helper --apply-hw balanced, \
/usr/local/libexec/soberano-power-helper --apply-hw compute, \
/usr/local/libexec/soberano-power-helper --apply-hw game-on, \
/usr/local/libexec/soberano-power-helper --apply-hw game-off, \
/usr/local/libexec/soberano-power-helper --apply-hw game-off-eco
";
    let tmp_path = env::temp_dir().join(format!("soberano-sudoers-{}", process::id()));
    if let Err(e) = fs::write(&tmp_path, sudoers_content) {
        eprintln!("Erro ao criar arquivo temporário sudoers: {e}");
        return 1;
    }

    let run_root = |prog: &str, args: &[&str]| -> bool {
        if is_root() {
            Command::new(prog).args(args).status().map(|s| s.success()).unwrap_or(false)
        } else {
            Command::new("sudo") /* interactive-setup-only */ .arg(prog).args(args).status().map(|s| s.success()).unwrap_or(false)
        }
    };

    let src_s = src.to_string_lossy().into_owned();
    let tmp_s = tmp_path.to_string_lossy().into_owned();

    let ok = run_root("mkdir", &["-p", "/usr/local/libexec"])
        && run_root("install", &["-o", "root", "-g", "root", "-m", "0755", &src_s, HARDENED_HELPER_PATH])
        && run_root("chmod", &["0440", &tmp_s])
        && run_root("visudo", &["-cf", &tmp_s])
        && run_root("install", &["-o", "root", "-g", "root", "-m", "0440", &tmp_s, "/etc/sudoers.d/50-soberano-power"]);

    let _ = fs::remove_file(&tmp_path);

    if ok {
        println!("✓ Helper root instalado em {HARDENED_HELPER_PATH} (0755) e /etc/sudoers.d/50-soberano-power validado com visudo.");
        0
    } else {
        eprintln!("✗ Falha ao instalar helper root ou validar sudoers.");
        1
    }
}

fn print_help() {
    println!(
        "soberano-power-rs {} — Motor nativo de Perfis de Energia e GameMode\n\
         \n\
         Uso:\n\
           soberano-power-rs --gamemode        Alterna GameMode Extreme (Super + G)\n\
           soberano-power-rs --menu            Abre seletor Fuzzel de perfis (Super + F2)\n\
           soberano-power-rs --eco             Ativa perfil Eco Silencioso\n\
           soberano-power-rs --balanced        Ativa perfil Balanceado\n\
           soberano-power-rs --compute         Ativa perfil Computação Bruta\n\
           soberano-power-rs --game            Ativa GameMode (sem desligar se já ativo)\n\
           soberano-power-rs --toggle-eco      Alterna entre Eco e Balanceado\n\
           soberano-power-rs --status          Exibe perfil atual (eco|balanced|compute|game)\n\
           soberano-power-rs --kill-active     Finaliza janela/processo em foco (Super+Shift+Q)\n\
           soberano-power-rs --hibernate       Hiberna em disco se pronto (ou abre setup seguro)\n\
           soberano-power-rs --suspend-then-hibernate  Dorme em RAM 1s e hiberna após 30 min\n\
           soberano-power-rs --hibernate-status [--json]  Diagnóstico real de hibernação (RAM/ZRAM/GPU/Boot)\n\
           soberano-power-rs --hibernate-setup Configura swapfile/Limine/systemd-boot/GRUB/NVIDIA (interativo)\n\
           soberano-power-rs --probe           Exibe diagnóstico completo de CPU/GPU/cpufreq\n\
           soberano-power-rs --dry-run [modo]  Simula ações de hardware sem aplicar\n\
           soberano-power-rs --install-helper  Instala helper root + regra sudoers segura (interativo)\n\
           soberano-power-rs --apply-hw <ação> Ação privilegiada restrita (eco|balanced|compute|game-on|game-off)",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();

    // Strict privileged entrypoint: rejects any extra flags or unknown actions.
    if raw_args.first().map(String::as_str) == Some("--apply-hw") {
        if raw_args.len() != 2 {
            eprintln!("Uso estrito: --apply-hw <eco|balanced|compute|game-on|game-off|game-off-eco>");
            process::exit(2);
        }
        let Some(action) = HwAction::parse_strict(&raw_args[1]) else {
            eprintln!("Ação --apply-hw inválida: '{}'", raw_args[1]);
            process::exit(2);
        };
        apply_hw_action(action, false);
        return;
    }

    let mut dry_run = env::var("SOB_DRY_RUN").map(|v| v == "true").unwrap_or(false);
    let mut positional: Vec<&str> = Vec::new();
    for arg in &raw_args {
        match arg.as_str() {
            "--dry-run" | "--dry" => dry_run = true,
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-power-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            other => positional.push(other),
        }
    }

    match positional.first().copied().unwrap_or("--menu") {
        "--gamemode" | "gamemode" => toggle_gamemode(dry_run),
        "--eco" | "eco" => apply_eco(dry_run),
        "--balanced" | "balanced" => apply_balanced(dry_run),
        "--compute" | "compute" => apply_compute(dry_run),
        "--game" | "game" => apply_game(dry_run),
        "--toggle-eco" => {
            if get_current_profile() == "eco" {
                apply_balanced(dry_run);
            } else {
                apply_eco(dry_run);
            }
        }
        "--status" | "status" => println!("{}", get_current_profile()),
        "--kill-active" | "kill-active" => kill_active_process(),
        "--hibernate" | "hibernate" => process::exit(trigger_hibernate(false, dry_run)),
        "--suspend-then-hibernate" | "suspend-then-hibernate" => {
            process::exit(trigger_hibernate(true, dry_run))
        }
        "--hibernate-status" | "hibernate-status" => {
            let json = raw_args.iter().any(|a| a == "--json");
            process::exit(print_hibernate_status(json))
        }
        "--hibernate-setup" | "hibernate-setup" => process::exit(run_hibernate_setup(dry_run)),
        "--probe" | "probe" => print_probe(&get_current_profile()),
        "--install-helper" => process::exit(install_hardened_helper()),
        "--menu" | "menu" => show_menu(dry_run),
        _ => show_menu(dry_run),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hw::{pick_governor_from, sanitize_cpu_name, GovMode};

    #[test]
    fn pstate_uses_powersave_for_balanced_and_performance_for_compute() {
        let govs = vec!["performance".to_string(), "powersave".to_string()];
        assert_eq!(
            pick_governor_from(GovMode::Balanced, "amd-pstate-epp", &govs).as_deref(),
            Some("powersave")
        );
        assert_eq!(
            pick_governor_from(GovMode::Eco, "intel_pstate", &govs).as_deref(),
            Some("powersave")
        );
        assert_eq!(
            pick_governor_from(GovMode::Compute, "amd-pstate-epp", &govs).as_deref(),
            Some("performance")
        );
    }

    #[test]
    fn dma_latency_pid_guard_rejects_init_and_invalid_pids() {
        assert!(!hw::pid_is_soberano_power(0));
        assert!(!hw::pid_is_soberano_power(1));
        assert!(!hw::pid_is_soberano_power(-42));
    }

    #[test]
    fn acpi_cpufreq_never_picks_powersave_for_balanced() {
        let govs = vec![
            "powersave".to_string(),
            "schedutil".to_string(),
            "performance".to_string(),
        ];
        assert_eq!(
            pick_governor_from(GovMode::Balanced, "acpi-cpufreq", &govs).as_deref(),
            Some("schedutil")
        );
        assert_eq!(
            pick_governor_from(GovMode::Eco, "acpi-cpufreq", &govs).as_deref(),
            Some("powersave")
        );
        // Without schedutil/ondemand/conservative, falls back to performance, NEVER powersave.
        let min_govs = vec!["powersave".to_string(), "performance".to_string()];
        assert_eq!(
            pick_governor_from(GovMode::Balanced, "acpi-cpufreq", &min_govs).as_deref(),
            Some("performance")
        );
    }

    #[test]
    fn strict_hw_action_parser_rejects_arbitrary_input() {
        assert_eq!(HwAction::parse_strict("eco"), Some(HwAction::Eco));
        assert_eq!(HwAction::parse_strict("balanced"), Some(HwAction::Balanced));
        assert_eq!(HwAction::parse_strict("compute"), Some(HwAction::Compute));
        assert_eq!(HwAction::parse_strict("game-on"), Some(HwAction::GameOn));
        assert_eq!(HwAction::parse_strict("game-off"), Some(HwAction::GameOffBalanced));
        assert_eq!(HwAction::parse_strict("game-off-eco"), Some(HwAction::GameOffEco));
        assert_eq!(HwAction::parse_strict("eco; rm -rf /"), None);
        assert_eq!(HwAction::parse_strict(""), None);
    }

    #[test]
    fn cpu_name_sanitizes_trademarks_and_whitespace() {
        assert_eq!(
            sanitize_cpu_name("  Intel(R)   Core(TM)  i9-14900K  "),
            "Intel Core i9-14900K"
        );
    }

    #[test]
    fn flock_blocks_second_concurrent_holder() {
        let lock_path = std::env::temp_dir().join(format!(
            "soberano-power-lock-test-{}.lock",
            std::process::id()
        ));
        let first = InstanceLock::try_acquire(&lock_path);
        assert!(first.is_some(), "first lock acquisition must succeed");
        let second = InstanceLock::try_acquire(&lock_path);
        assert!(second.is_none(), "concurrent lock acquisition must fail non-blocking");
        drop(first);
        let third = InstanceLock::try_acquire(&lock_path);
        assert!(third.is_some(), "lock must succeed again after drop");
        drop(third);
        let _ = fs::remove_file(&lock_path);
    }

    #[test]
    fn live_state_parser_accepts_existing_path_and_numeric_id_only() {
        assert_eq!(parse_live_state_target(""), None);
        assert_eq!(parse_live_state_target("   \n"), None);
        assert_eq!(
            parse_live_state_target("3602252450\n"),
            Some("3602252450".to_string())
        );
        assert_eq!(parse_live_state_target("/nonexistent/soberano/live/path"), None);
        assert_eq!(parse_live_state_target("/tmp"), Some("/tmp".to_string()));
    }

    #[test]
    fn activewindow_pid_parser_extracts_valid_pid_only() {
        let json = r#"{"address":"0x55a","class":"kitty","pid":42198,"title":"zsh"}"#;
        assert_eq!(parse_hypr_activewindow_pid(json), Some(42198));
        assert_eq!(parse_hypr_activewindow_pid(r#"{"pid":null}"#), None);
        assert_eq!(parse_hypr_activewindow_pid(r#"{"pid":1}"#), None);
        assert_eq!(parse_hypr_activewindow_pid("{}"), None);
    }
}
