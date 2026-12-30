//! Console Pure Mode (`Modo Console Puro`):
//!
//! Strips the running Wayland desktop down to bare-metal gaming essentials when
//! Soberano Big Picture is active — keeping ONLY Hyprland (zero blur/shadow/
//! animations/shaders), PipeWire + WirePlumber + `soberano-audiod`,
//! `soberano-bigpicture-rs`, and `soberano-steam-rs` / `steam` — and restores
//! every previously active desktop service & Hyprland config atomically on exit.

use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const SYSTEM_SESSION_BIN: &str = "/usr/local/bin/soberano-bigpicture-session";
pub const SYSTEM_SESSION_DESKTOP: &str = "/usr/share/wayland-sessions/soberano-bigpicture.desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DedicatedSessionStatus {
    Installed,
    Outdated,
    NotInstalled,
}

impl DedicatedSessionStatus {
    pub fn summary(self) -> &'static str {
        match self {
            Self::Installed => "Sessão de login ativa (Tab ou clique em BIG PICTURE no Greeter)",
            Self::Outdated => "Sessão de login instalada (nova versão disponível)",
            Self::NotInstalled => "Sessão dedicada 0% desktop ainda não instalada no login",
        }
    }

    pub fn button_label(self) -> &'static str {
        match self {
            Self::Installed => "Remover Sessão de Login",
            Self::Outdated => "Atualizar Sessão de Login",
            Self::NotInstalled => "Instalar Sessão de Login (0% Desktop)",
        }
    }
}

pub fn resolve_session_sources() -> Result<(PathBuf, PathBuf), String> {
    let home = env::var("HOME").map_err(|_| "Variável HOME indisponível.".to_string())?;
    let base = env::var("SOBERANO_DOTFILES")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&home).join("dotfiles"));
    let src_bin = base.join("scripts/soberano-bigpicture-session");
    let src_desktop = base.join("config/wayland-sessions/soberano-bigpicture.desktop");
    if !src_bin.is_file() {
        return Err(format!(
            "Script de sessão não encontrado em {}",
            src_bin.display()
        ));
    }
    if !src_desktop.is_file() {
        return Err(format!(
            "Entrada .desktop não encontrada em {}",
            src_desktop.display()
        ));
    }
    Ok((src_bin, src_desktop))
}

pub fn dedicated_session_status() -> DedicatedSessionStatus {
    let bin_path = Path::new(SYSTEM_SESSION_BIN);
    let desktop_path = Path::new(SYSTEM_SESSION_DESKTOP);
    let bin_ok = fs::metadata(bin_path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false);
    if !bin_ok || !desktop_path.is_file() {
        return DedicatedSessionStatus::NotInstalled;
    }
    if let Ok((src_bin, src_desktop)) = resolve_session_sources() {
        let same_bin = files_identical(&src_bin, bin_path);
        let same_desktop = files_identical(&src_desktop, desktop_path);
        if !same_bin || !same_desktop {
            return DedicatedSessionStatus::Outdated;
        }
    }
    DedicatedSessionStatus::Installed
}

fn files_identical(a: &Path, b: &Path) -> bool {
    match (fs::read(a), fs::read(b)) {
        (Ok(ba), Ok(bb)) => ba == bb,
        _ => false,
    }
}

/// Installs `/usr/local/bin/soberano-bigpicture-session` and
/// `/usr/share/wayland-sessions/soberano-bigpicture.desktop` via Polkit (`pkexec`)
/// using safe positional arguments (zero shell interpolation).
pub fn install_dedicated_session_via_pkexec() -> Result<(), String> {
    let (src_bin, src_desktop) = resolve_session_sources()?;
    let output = Command::new("pkexec")
        .args([
            "/usr/bin/bash",
            "-c",
            "install -Dm755 \"$1\" \"$2\" && install -Dm644 \"$3\" \"$4\"",
            "_",
        ])
        .arg(&src_bin)
        .arg(SYSTEM_SESSION_BIN)
        .arg(&src_desktop)
        .arg(SYSTEM_SESSION_DESKTOP)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Falha ao acionar pkexec: {e}"))?;

    if output.status.success() {
        Ok(())
    } else if output.status.code() == Some(126) || output.status.code() == Some(127) {
        Err("Autenticação Polkit cancelada.".into())
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("Falha ao instalar sessão (código {:?}).", output.status.code())
        } else {
            err
        })
    }
}

/// Removes the dedicated Wayland session entry via Polkit (`pkexec`).
pub fn remove_dedicated_session_via_pkexec() -> Result<(), String> {
    let output = Command::new("pkexec")
        .args([
            "/usr/bin/rm",
            "-f",
            SYSTEM_SESSION_BIN,
            SYSTEM_SESSION_DESKTOP,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Falha ao acionar pkexec: {e}"))?;

    if output.status.success() {
        Ok(())
    } else if output.status.code() == Some(126) || output.status.code() == Some(127) {
        Err("Autenticação Polkit cancelada.".into())
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("Falha ao remover sessão (código {:?}).", output.status.code())
        } else {
            err
        })
    }
}

/// Cleanly exits the dedicated Hyprland console session back to the Greeter.
pub fn exit_dedicated_session() {
    let ok_lua = Command::new("hyprctl")
        .args(["dispatch", "hl.dsp.exit()"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok_lua {
        return;
    }
    let ok_legacy = Command::new("hyprctl")
        .args(["dispatch", "exit"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok_legacy {
        if let Ok(sid) = env::var("XDG_SESSION_ID") {
            let _ = Command::new("loginctl")
                .args(["terminate-session", &sid])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

/// Non-essential desktop shell / visual services stopped during Console Pure Mode.
/// Audio (`pipewire`, `wireplumber`, `soberano-audiod`), Polkit and D-Bus stay alive.
const DESKTOP_SHELL_UNITS: &[&str] = &[
    "soberano-bar.service",
    "soberano-theme-hud.service",
    "awww-daemon.service",
    "wayle.service",
    "soberano-cockpit-bar.service",
    "soberano-wallpaper-watcher.service",
    "swaync.service",
    "mako.service",
    "dunst.service",
];

/// Loose non-systemd visual background processes stopped during Console Pure Mode.
const DESKTOP_LOOSE_PROCS: &[&str] = &[
    "linux-wallpaperengine",
    "soberano-theme-hud-rs",
    "soberano-bar-rs",
    "soberano-cockpit-bar-rs",
    "soberano-wallpaper-watcher-rs",
    "wayle",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConsoleRestoreState {
    pub stopped_units: Vec<String>,
    pub hypr_stripped: bool,
    pub stopped_live_wallpaper: bool,
    pub freed_mib_est: u32,
}

#[derive(Clone, Debug)]
pub struct HeavyAppInfo {
    pub name: String,
    pub rss_mib: u32,
    pub pids: Vec<u32>,
}

pub struct ConsoleModeGuard {
    active: bool,
    dedicated_session: bool,
    state: ConsoleRestoreState,
}

impl ConsoleModeGuard {
    pub fn inactive(dedicated_session: bool) -> Self {
        Self {
            active: false,
            dedicated_session,
            state: ConsoleRestoreState::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active || self.dedicated_session
    }

    pub fn is_dedicated(&self) -> bool {
        self.dedicated_session
    }

    pub fn summary(&self) -> String {
        if self.dedicated_session {
            "Sessão Dedicada (0% desktop carregado)".into()
        } else if self.active {
            let n = self.state.stopped_units.len()
                + usize::from(self.state.stopped_live_wallpaper);
            if self.state.freed_mib_est > 0 {
                format!(
                    "Ativo · {n} serviço(s) pausados (~{} MiB livres) + Hyprland bare-metal",
                    self.state.freed_mib_est
                )
            } else {
                format!("Ativo · {n} serviço(s) pausados + Hyprland bare-metal")
            }
        } else {
            "Desativado (desktop normal em 2º plano)".into()
        }
    }

    /// Engages Console Pure Mode on a running desktop session and persists a
    /// crash-safe restore manifest to `~/.cache/soberano_bigpicture_restore.toml`.
    pub fn engage(dedicated_session: bool) -> Self {
        if dedicated_session {
            return Self::inactive(true);
        }

        // If a previous crash left an unrestored state file, inherit its unit list
        // so exiting cleanly still brings everything back!
        let prev = load_restore_state();
        let mut stopped_units = prev
            .as_ref()
            .map(|p| p.stopped_units.clone())
            .unwrap_or_default();

        let rss_before = measure_desktop_shell_rss_mib();

        for unit in DESKTOP_SHELL_UNITS {
            if is_user_unit_active(unit) {
                let _ = Command::new("systemctl")
                    .args(["--user", "stop", unit])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if !stopped_units.iter().any(|u| u == unit) {
                    stopped_units.push((*unit).to_string());
                }
            }
        }

        let mut stopped_live_wallpaper = prev
            .as_ref()
            .map(|p| p.stopped_live_wallpaper)
            .unwrap_or(false);
        if is_proc_running("linux-wallpaperengine") {
            stopped_live_wallpaper = true;
        }
        for proc_name in DESKTOP_LOOSE_PROCS {
            let _ = Command::new("pkill")
                .args(["-TERM", "-f", &format!("[{}]{}", &proc_name[..1], &proc_name[1..])])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }

        let hypr_stripped = apply_hyprland_bare_metal();

        let state = ConsoleRestoreState {
            stopped_units,
            hypr_stripped,
            stopped_live_wallpaper,
            freed_mib_est: rss_before,
        };
        save_restore_state(&state);

        Self {
            active: true,
            dedicated_session: false,
            state,
        }
    }

    pub fn restore_now(&mut self) {
        if !self.active || self.dedicated_session {
            return;
        }
        restore_from_state(&self.state);
        self.active = false;
        self.state = ConsoleRestoreState::default();
    }
}

impl Drop for ConsoleModeGuard {
    fn drop(&mut self) {
        self.restore_now();
    }
}

/// Restores any previously paused desktop services from `~/.cache/soberano_bigpicture_restore.toml`.
pub fn restore_desktop_if_pending() -> bool {
    let Some(state) = load_restore_state() else {
        return false;
    };
    restore_from_state(&state);
    true
}

fn restore_from_state(state: &ConsoleRestoreState) {
    if state.hypr_stripped {
        let _ = Command::new("hyprctl")
            .arg("reload")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    for unit in &state.stopped_units {
        let _ = Command::new("systemctl")
            .args(["--user", "start", unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = fs::remove_file(restore_state_path());
}

fn apply_hyprland_bare_metal() -> bool {
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return false;
    }
    let batch = "keyword animations:enabled 0 ; \
                 keyword decoration:blur:enabled 0 ; \
                 keyword decoration:shadow:enabled 0 ; \
                 keyword decoration:screen_shader \"\" ; \
                 keyword general:gaps_in 0 ; \
                 keyword general:gaps_out 0 ; \
                 keyword general:border_size 0 ; \
                 keyword general:allow_tearing 1";
    Command::new("hyprctl")
        .args(["--batch", batch])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Lists optional heavy non-gaming user apps (browsers, chat clients, launchers)
/// so the user can close them in 1 click from Quick Access without risking unsaved work.
pub fn list_heavy_background_apps() -> Vec<HeavyAppInfo> {
    let candidates = [
        "discord",
        "discord-phoenix",
        "vesktop",
        "firefox",
        "chromium",
        "brave",
        "zen-bin",
        "vivaldi-bin",
        "obs",
        "spotify",
        "telegram-desktop",
    ];
    let uid = unsafe { libc::geteuid() }.to_string();
    let Ok(out) = Command::new("ps")
        .args(["-u", &uid, "-o", "pid=,rss=,comm=", "--sort=-rss"])
        .output()
    else {
        return Vec::new();
    };
    let mut grouped: Vec<HeavyAppInfo> = Vec::new();
    let mut index_by_comm: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let Ok(pid) = parts[0].parse::<u32>() else { continue };
        let Ok(rss_kb) = parts[1].parse::<u32>() else { continue };
        let comm = parts[2].to_ascii_lowercase();
        if !candidates.iter().any(|c| comm.starts_with(c)) {
            continue;
        }
        if let Some(&idx) = index_by_comm.get(&comm) {
            grouped[idx].rss_mib = grouped[idx].rss_mib.saturating_add(rss_kb / 1024);
            grouped[idx].pids.push(pid);
        } else {
            index_by_comm.insert(comm, grouped.len());
            grouped.push(HeavyAppInfo {
                name: parts[2].to_string(),
                rss_mib: rss_kb / 1024,
                pids: vec![pid],
            });
        }
    }
    grouped.sort_by(|a, b| b.rss_mib.cmp(&a.rss_mib));
    grouped
}

fn read_proc_uid(pid: u32) -> Option<u32> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse::<u32>().ok();
        }
    }
    None
}

fn read_proc_comm(pid: u32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|s| s.trim().to_string())
}

pub(crate) fn pid_matches_expected_app(
    proc_uid: Option<u32>,
    proc_comm: Option<&str>,
    expected_uid: u32,
    expected_name: &str,
) -> bool {
    if proc_uid != Some(expected_uid) {
        return false;
    }
    match proc_comm {
        Some(comm) => comm.eq_ignore_ascii_case(expected_name),
        None => false,
    }
}

/// Terminates only the validated PIDs discovered for a background app, re-checking
/// `/proc/<pid>/status` UID and `/proc/<pid>/comm` right before `kill(pid, SIGTERM)`
/// instead of using broad `pkill -f` pattern matching.
pub fn terminate_background_app(app: &HeavyAppInfo) -> usize {
    let my_uid = unsafe { libc::geteuid() };
    let my_pid = std::process::id();
    let mut signaled = 0usize;
    for &pid in &app.pids {
        if pid <= 1 || pid == my_pid {
            continue;
        }
        let comm = read_proc_comm(pid);
        if !pid_matches_expected_app(read_proc_uid(pid), comm.as_deref(), my_uid, &app.name) {
            continue;
        }
        let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if rc == 0 {
            signaled += 1;
        }
    }
    signaled
}

fn is_user_unit_active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_proc_running(pattern: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let anchored = format!("[{}]{}", &pattern[..1], &pattern[1..]);
    Command::new("pgrep")
        .args(["-f", &anchored])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn measure_desktop_shell_rss_mib() -> u32 {
    let uid = unsafe { libc::geteuid() }.to_string();
    let Ok(out) = Command::new("ps")
        .args(["-u", &uid, "-o", "rss=,args="])
        .output()
    else {
        return 0;
    };
    let mut total_kb = 0u64;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut split = line.trim().splitn(2, char::is_whitespace);
        let Some(rss_s) = split.next() else { continue };
        let Some(args) = split.next() else { continue };
        if DESKTOP_LOOSE_PROCS.iter().any(|p| args.contains(p)) || args.contains("awww-daemon") {
            if let Ok(kb) = rss_s.parse::<u64>() {
                total_kb += kb;
            }
        }
    }
    (total_kb / 1024) as u32
}

fn restore_state_path() -> PathBuf {
    let base = env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".cache")
        });
    base.join("soberano_bigpicture_restore.toml")
}

fn save_restore_state(state: &ConsoleRestoreState) {
    let p = restore_state_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(txt) = toml::to_string_pretty(state) {
        let _ = fs::write(p, txt);
    }
}

fn load_restore_state() -> Option<ConsoleRestoreState> {
    let raw = fs::read_to_string(restore_state_path()).ok()?;
    toml::from_str(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_restore_state_cleanly() {
        let st = ConsoleRestoreState {
            stopped_units: vec!["soberano-bar.service".into(), "awww-daemon.service".into()],
            hypr_stripped: true,
            stopped_live_wallpaper: false,
            freed_mib_est: 120,
        };
        let s = toml::to_string_pretty(&st).unwrap();
        let back: ConsoleRestoreState = toml::from_str(&s).unwrap();
        assert_eq!(back.stopped_units.len(), 2);
        assert!(back.hypr_stripped);
        assert_eq!(back.freed_mib_est, 120);
    }

    #[test]
    fn dedicated_session_status_labels_are_non_empty() {
        for s in [
            DedicatedSessionStatus::Installed,
            DedicatedSessionStatus::Outdated,
            DedicatedSessionStatus::NotInstalled,
        ] {
            assert!(!s.summary().is_empty());
            assert!(!s.button_label().is_empty());
        }
    }

    #[test]
    fn pid_validation_blocks_wrong_uid_or_recycled_comm() {
        assert!(pid_matches_expected_app(Some(1000), Some("obs"), 1000, "obs"));
        assert!(pid_matches_expected_app(Some(1000), Some("OBS"), 1000, "obs"));
        assert!(!pid_matches_expected_app(Some(0), Some("obs"), 1000, "obs"));
        assert!(!pid_matches_expected_app(Some(1000), Some("nvim"), 1000, "obs"));
        assert!(!pid_matches_expected_app(None, Some("obs"), 1000, "obs"));
    }
}
