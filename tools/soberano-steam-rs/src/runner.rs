//! Hybrid Linux Game Runner + Real POSIX `steamclient.so` ABI Probe + On-Demand Steam Auto-Shutdown.
//!
//! Launches games in 3 modes without leaving Chromium/CEF running at idle:
//! 1. `NativeLinux`: launches Linux ELF inside `SteamLinuxRuntime_sniper` (or native) with SteamAppId.
//! 2. `ProtonDirect`: invokes `SteamLinuxRuntime_sniper/_v2-entry-point --verb=waitforexitandrun -- <proton>/proton waitforexitandrun <exe>`
//!    with full Valve Proton env vars (`STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `PROTON_ENABLE_WAYLAND`).
//! 3. `SteamSilentBridge`: launches EAC/BattlEye/VAC/SteamStub/Steamworks titles via
//!    `steam -silent -nofriendsui -no-browser steam://rungameid/<appid>`, tracks the real game PID via `/proc`,
//!    and automatically runs `steam -shutdown` once the game closes (ONLY if Soberano Steam started Steam itself).

use crate::library::{
    GameEntry, LaunchModePref, LocalSteamEnvironment, PerGameConfig, ProtonTool,
};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SteamClientAbiProbe {
    pub path: Option<PathBuf>,
    pub loaded: bool,
    pub has_create_interface: bool,
    pub has_create_steam_pipe: bool,
    pub has_bget_callback: bool,
    pub detail: String,
}

/// Parses ELF64 section headers (`SHT_DYNSYM` + `SHT_STRTAB`) directly in pure Rust (<2 ms,
/// zero `dlopen` side-effects or Valve C++ static constructors) to verify `steamclient.so` exports.
fn inspect_elf64_dynsym(path: &Path) -> Result<(bool, bool, bool), String> {
    let mut f = File::open(path).map_err(|e| format!("open: {e}"))?;
    let mut ehdr = [0u8; 64];
    f.read_exact(&mut ehdr).map_err(|e| format!("read ehdr: {e}"))?;
    if &ehdr[0..4] != b"\x7fELF" || ehdr[4] != 2 || ehdr[5] != 1 {
        return Err("Não é um ELF64 little-endian válido".to_string());
    }
    let e_machine = u16::from_le_bytes([ehdr[18], ehdr[19]]);
    if e_machine != 62 {
        return Err(format!("Arquitetura ELF inesperada ({e_machine})"));
    }
    let e_shoff = u64::from_le_bytes(ehdr[40..48].try_into().unwrap());
    let e_shentsize = u16::from_le_bytes([ehdr[58], ehdr[59]]) as u64;
    let e_shnum = u16::from_le_bytes([ehdr[60], ehdr[61]]) as usize;
    if e_shoff == 0 || e_shentsize < 64 || e_shnum == 0 || e_shnum > 4096 {
        return Err("Tabela de seções ELF64 ausente".to_string());
    }
    let mut sh_buf = vec![0u8; (e_shentsize as usize) * e_shnum];
    f.seek(SeekFrom::Start(e_shoff))
        .and_then(|_| f.read_exact(&mut sh_buf))
        .map_err(|e| format!("read shdrs: {e}"))?;

    const SHT_DYNSYM: u32 = 11;
    let mut dynsym_off = 0u64;
    let mut dynsym_sz = 0u64;
    let mut dynsym_entsz = 24u64;
    let mut dynstr_idx = 0usize;
    for i in 0..e_shnum {
        let s = &sh_buf[i * e_shentsize as usize..][..64];
        let sh_type = u32::from_le_bytes(s[4..8].try_into().unwrap());
        if sh_type == SHT_DYNSYM {
            dynsym_off = u64::from_le_bytes(s[24..32].try_into().unwrap());
            dynsym_sz = u64::from_le_bytes(s[32..40].try_into().unwrap());
            dynstr_idx = u32::from_le_bytes(s[40..44].try_into().unwrap()) as usize;
            dynsym_entsz = u64::from_le_bytes(s[56..64].try_into().unwrap()).max(24);
            break;
        }
    }
    if dynsym_sz == 0 || dynstr_idx >= e_shnum || dynsym_sz > 16 * 1024 * 1024 {
        return Err("Seção .dynsym não encontrada".to_string());
    }
    let str_sh = &sh_buf[dynstr_idx * e_shentsize as usize..][..64];
    let str_off = u64::from_le_bytes(str_sh[24..32].try_into().unwrap());
    let str_sz = u64::from_le_bytes(str_sh[32..40].try_into().unwrap());
    if str_sz == 0 || str_sz > 32 * 1024 * 1024 {
        return Err("Seção .dynstr inválida".to_string());
    }

    let mut syms = vec![0u8; dynsym_sz as usize];
    let mut strs = vec![0u8; str_sz as usize];
    f.seek(SeekFrom::Start(dynsym_off))
        .and_then(|_| f.read_exact(&mut syms))
        .map_err(|e| format!("read dynsym: {e}"))?;
    f.seek(SeekFrom::Start(str_off))
        .and_then(|_| f.read_exact(&mut strs))
        .map_err(|e| format!("read dynstr: {e}"))?;

    let (mut has_ci, mut has_pipe, mut has_cb) = (false, false, false);
    let mut off = 0usize;
    while off + (dynsym_entsz as usize) <= syms.len() {
        let name_off = u32::from_le_bytes(syms[off..off + 4].try_into().unwrap()) as usize;
        let st_shndx = u16::from_le_bytes(syms[off + 6..off + 8].try_into().unwrap());
        off += dynsym_entsz as usize;
        if st_shndx == 0 || name_off >= strs.len() {
            continue;
        }
        let tail = &strs[name_off..];
        let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
        match &tail[..end] {
            b"CreateInterface" => has_ci = true,
            b"Steam_CreateSteamPipe" => has_pipe = true,
            b"Steam_BGetCallback" => has_cb = true,
            _ => {}
        }
        if has_ci && has_pipe && has_cb {
            break;
        }
    }
    Ok((has_ci, has_pipe, has_cb))
}

/// Probes local `linux64/steamclient.so` ABI exports safely via pure-Rust ELF64 `.dynsym`.
pub fn probe_steamclient_so(steam_root: Option<&Path>) -> SteamClientAbiProbe {
    let mut candidates = Vec::new();
    if let Some(sr) = steam_root {
        candidates.push(sr.join("linux64/steamclient.so"));
        candidates.push(sr.join("steamrt64/steamclient.so"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".local/share/Steam/linux64/steamclient.so"));
        candidates.push(home.join(".steam/sdk64/steamclient.so"));
    }

    let Some(found) = candidates.into_iter().find(|p| p.is_file()) else {
        return SteamClientAbiProbe {
            path: None,
            loaded: false,
            has_create_interface: false,
            has_create_steam_pipe: false,
            has_bget_callback: false,
            detail: "steamclient.so não encontrado (~/.local/share/Steam/linux64/steamclient.so)".to_string(),
        };
    };

    match inspect_elf64_dynsym(&found) {
        Ok((has_ci, has_pipe, has_cb)) => SteamClientAbiProbe {
            path: Some(found),
            loaded: has_ci && has_pipe,
            has_create_interface: has_ci,
            has_create_steam_pipe: has_pipe,
            has_bget_callback: has_cb,
            detail: format!(
                "ELF64 x86_64 .dynsym OK (CreateInterface={} · SteamPipe={} · Callback={})",
                if has_ci { "✓" } else { "✗" },
                if has_pipe { "✓" } else { "✗" },
                if has_cb { "✓" } else { "✗" },
            ),
        },
        Err(msg) => SteamClientAbiProbe {
            path: Some(found),
            loaded: false,
            has_create_interface: false,
            has_create_steam_pipe: false,
            has_bget_callback: false,
            detail: format!("ELF64 probe: {msg}"),
        },
    }
}

/// Pure classifier for `/proc/<pid>/{comm,cmdline}` to detect an active official Valve Steam client
/// while ignoring `soberano-steam-rs`, `steamwebhelper`, and game runtimes.
pub fn is_official_steam_cmdline(comm: &str, cmdline: &[u8]) -> bool {
    let first_arg = cmdline
        .split(|&b| b == 0)
        .next()
        .map(|s| String::from_utf8_lossy(s))
        .unwrap_or_default();
    let first_lower = first_arg.to_ascii_lowercase();
    if first_lower.contains("soberano-steam") || first_lower.contains("steamwebhelper") {
        return false;
    }
    if first_lower.ends_with("/ubuntu12_32/steam")
        || first_lower.ends_with("/steam.sh")
        || first_lower.ends_with("/bin/steam")
        || first_lower == "steam"
    {
        return true;
    }
    comm.trim() == "steam" && (first_lower.contains("steam") || first_lower.is_empty())
}

/// Returns `true` if Valve's official Steam client process is currently running for this user.
pub fn is_official_steam_running() -> bool {
    let my_pid = std::process::id();
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let pdir = ent.path();
        let comm = fs::read_to_string(pdir.join("comm")).unwrap_or_default();
        let cmdline = fs::read(pdir.join("cmdline")).unwrap_or_default();
        if cmdline.is_empty() {
            continue;
        }
        if is_official_steam_cmdline(&comm, &cmdline) {
            return true;
        }
    }
    false
}

/// Pure matcher checking whether a process's `/proc/<pid>/environ` or `/proc/<pid>/cmdline`
/// belongs to a running Steam game with `app_id` (excluding the Steam client / `steam://` URL launcher).
pub fn matches_game_process(
    app_id: u32,
    exe_basename: Option<&str>,
    environ: &[u8],
    cmdline: &[u8],
) -> bool {
    if cmdline.is_empty() {
        return false;
    }
    let cmd_lossy = String::from_utf8_lossy(cmdline).to_ascii_lowercase();
    if cmd_lossy.contains("soberano-steam")
        || cmd_lossy.contains("steam://")
        || cmd_lossy.contains("/ubuntu12_32/steam")
        || cmd_lossy.contains("steamwebhelper")
        || cmd_lossy.contains("crashhandler")
    {
        return false;
    }

    let needle_app = format!("SteamAppId={app_id}");
    let needle_game = format!("SteamGameId={app_id}");
    for kv in environ.split(|&b| b == 0) {
        if kv == needle_app.as_bytes() || kv == needle_game.as_bytes() {
            return true;
        }
    }

    // Match Valve's `reaper SteamLaunch AppId=<id>` supervisor process, which stays alive for
    // the exact lifetime of Proton/EAC/BattlEye/native process trees.
    let reaper_needle = format!("appid={app_id}");
    if cmd_lossy.contains("/reaper") && cmd_lossy.contains("steamlaunch") {
        for arg in cmdline.split(|&b| b == 0) {
            if String::from_utf8_lossy(arg).to_ascii_lowercase() == reaper_needle {
                return true;
            }
        }
    }

    if let Some(exe) = exe_basename {
        let exe_l = exe.to_ascii_lowercase();
        if exe_l.len() >= 4 {
            for arg in cmdline.split(|&b| b == 0) {
                let a = String::from_utf8_lossy(arg).to_ascii_lowercase();
                if a == exe_l
                    || a.ends_with(&format!("/{exe_l}"))
                    || a.ends_with(&format!("\\{exe_l}"))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Scans `/proc` for a live game process matching `app_id` (via `SteamAppId=`/`SteamGameId=` env
/// or fallback `exe_basename` in cmdline). Returns its PID if active.
pub fn find_running_game_pid(app_id: u32, exe_basename: Option<&str>) -> Option<u32> {
    let my_pid = std::process::id();
    let Ok(rd) = fs::read_dir("/proc") else {
        return None;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let pdir = ent.path();
        let Ok(cmdline) = fs::read(pdir.join("cmdline")) else {
            continue;
        };
        if cmdline.is_empty() {
            continue;
        }
        // Ignore zombie processes
        if let Ok(st) = fs::read_to_string(pdir.join("status")) {
            if st.lines().any(|l| l.starts_with("State:") && l.contains("\tZ")) {
                continue;
            }
        }
        let environ = fs::read(pdir.join("environ")).unwrap_or_default();
        if matches_game_process(app_id, exe_basename, &environ, &cmdline) {
            return Some(pid);
        }
    }
    None
}

/// Pure helper checking whether a process's `/proc/<pid>/environ` indicates ANY running Steam game.
pub fn has_any_steam_game_env(environ: &[u8], cmdline: &[u8]) -> bool {
    if cmdline.is_empty() {
        return false;
    }
    let cmd_lossy = String::from_utf8_lossy(cmdline).to_ascii_lowercase();
    if cmd_lossy.contains("soberano-steam")
        || cmd_lossy.contains("steam://")
        || cmd_lossy.contains("/ubuntu12_32/steam")
        || cmd_lossy.contains("steamwebhelper")
        || cmd_lossy.contains("crashhandler")
    {
        return false;
    }
    for kv in environ.split(|&b| b == 0) {
        if let Some(val) = kv
            .strip_prefix(b"SteamAppId=")
            .or_else(|| kv.strip_prefix(b"SteamGameId="))
        {
            if let Ok(s) = std::str::from_utf8(val) {
                if s.trim().parse::<u64>().map(|n| n > 0).unwrap_or(false) {
                    return true;
                }
            }
        }
    }
    if cmd_lossy.contains("/reaper") && cmd_lossy.contains("steamlaunch") {
        for arg in cmdline.split(|&b| b == 0) {
            let a = String::from_utf8_lossy(arg).to_ascii_lowercase();
            if let Some(val) = a.strip_prefix("appid=") {
                if val.trim().parse::<u64>().map(|n| n > 0).unwrap_or(false) {
                    return true;
                }
            }
        }
    }
    false
}

/// Returns `true` if any Steam game process is currently active on the machine.
pub fn is_any_steam_game_running() -> bool {
    let my_pid = std::process::id();
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let pdir = ent.path();
        let Ok(cmdline) = fs::read(pdir.join("cmdline")) else {
            continue;
        };
        if cmdline.is_empty() {
            continue;
        }
        if let Ok(st) = fs::read_to_string(pdir.join("status")) {
            if st.lines().any(|l| l.starts_with("State:") && l.contains("\tZ")) {
                continue;
            }
        }
        let environ = fs::read(pdir.join("environ")).unwrap_or_default();
        if has_any_steam_game_env(&environ, &cmdline) {
            return true;
        }
    }
    false
}

/// Cleanly asks Valve's background Steam client to exit (`steam -shutdown`) so RAM returns to 0 MB.
/// Non-blocking so it is safe to call from the GTK4 main loop.
pub fn shutdown_silent_steam() -> bool {
    if !is_official_steam_running() {
        return false;
    }
    Command::new("steam")
        .arg("-shutdown")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

/// Blocking shutdown with Cloud-sync grace + 1 retry (used only by the headless watcher).
fn shutdown_silent_steam_and_wait() -> bool {
    if !shutdown_silent_steam() {
        return !is_official_steam_running();
    }
    for tick in 0..12 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if !is_official_steam_running() {
            return true;
        }
        if tick == 6 {
            let _ = shutdown_silent_steam();
        }
    }
    !is_official_steam_running()
}

/// Checks if an identical `--watch-bridge <app_id>` supervisor is already running.
fn is_bridge_watcher_running(app_id: u32) -> bool {
    let my_pid = std::process::id();
    let app_s = app_id.to_string();
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let Ok(cmdline) = fs::read(ent.path().join("cmdline")) else {
            continue;
        };
        let args: Vec<String> = cmdline
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        if args.iter().any(|a| a == "--watch-bridge") && args.iter().any(|a| a == &app_s) {
            return true;
        }
    }
    false
}

/// Spawns a tiny detached zero-GTK supervisor (`soberano-steam-rs --watch-bridge ...`) that
/// stays alive (~1.5 MB PSS) even if the user closes or restarts the Soberano Steam GUI mid-game,
/// and calls `steam -shutdown` once the game exits (unless another Steam game is still active).
pub fn spawn_detached_bridge_watcher(
    app_id: u32,
    exe_basename: Option<&str>,
    already_seen: bool,
) -> bool {
    if is_bridge_watcher_running(app_id) {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("--watch-bridge").arg(app_id.to_string());
    if already_seen {
        cmd.arg("--seen");
    }
    if let Some(name) = exe_basename {
        if !name.is_empty() {
            cmd.arg("--exe").arg(name);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Detach into its own session so killing/restarting the GUI never kills the watcher.
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().is_ok()
}

/// Headless `/proc` monitor loop invoked by `soberano-steam-rs --watch-bridge <appid>`.
/// Never initializes GTK4/Wayland/Tokio (~1.5 MB PSS) and exits automatically after cleanup.
pub fn run_headless_bridge_watcher(
    app_id: u32,
    exe_basename: Option<&str>,
    initially_seen: bool,
) {
    let started = Instant::now();
    let mut seen = initially_seen;
    let mut missed: u8 = 0;

    loop {
        if find_running_game_pid(app_id, exe_basename).is_some() {
            seen = true;
            missed = 0;
        } else if seen {
            missed = missed.saturating_add(1);
            if missed >= 2 {
                // Allow a short settle window for Steam Cloud upload before shutdown.
                std::thread::sleep(std::time::Duration::from_secs(3));
                if !is_any_steam_game_running() {
                    let _ = shutdown_silent_steam_and_wait();
                }
                return;
            }
        } else {
            let elapsed = started.elapsed().as_secs();
            // Cold Steam login + Proton shader compile + EAC can take >90s; wait up to 5 min.
            if (elapsed >= 15 && !is_official_steam_running()) || elapsed >= 300 {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}

#[allow(dead_code)]
pub struct RunningGame {
    pub app_id: u32,
    pub name: String,
    pub mode: LaunchModePref,
    pub child: Child,
    pub started_at: Instant,
    pub exe_basename: Option<String>,
    pub started_steam_ourselves: bool,
    pub auto_shutdown_steam: bool,
    pub bridge_game_seen: bool,
    pub bridge_missed_polls: u8,
    pub steam_shutdown_triggered: bool,
}

impl RunningGame {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn maybe_shutdown_bridge(&mut self) -> bool {
        if self.mode == LaunchModePref::SteamSilentBridge
            && self.started_steam_ourselves
            && self.auto_shutdown_steam
            && !self.steam_shutdown_triggered
        {
            self.steam_shutdown_triggered = true;
            if is_any_steam_game_running() {
                return false;
            }
            return shutdown_silent_steam();
        }
        false
    }

    pub fn is_alive(&mut self) -> bool {
        let child_alive = matches!(self.child.try_wait(), Ok(None));
        if self.mode != LaunchModePref::SteamSilentBridge {
            return child_alive;
        }

        // For SteamSilentBridge, track the real game process via /proc instead of the transient
        // `steam steam://rungameid/<id>` IPC wrapper process.
        if find_running_game_pid(self.app_id, self.exe_basename.as_deref()).is_some() {
            self.bridge_game_seen = true;
            self.bridge_missed_polls = 0;
            return true;
        }

        if self.bridge_game_seen {
            self.bridge_missed_polls = self.bridge_missed_polls.saturating_add(1);
            // Allow 1 missed poll (~2.4s) for launcher -> game executable handoff
            if self.bridge_missed_polls < 2 {
                return true;
            }
            let _ = self.maybe_shutdown_bridge();
            return false;
        }

        // Startup grace window (Steam silent login + Proton shader prep + EAC). Never auto-shutdown Steam
        // if we never saw the game appear (e.g. Steam may be downloading a required patch).
        let elapsed = self.started_at.elapsed().as_secs();
        if elapsed >= 15 && !is_official_steam_running() {
            return false;
        }
        elapsed < 300
    }

    pub fn stop(&mut self) {
        if self.mode == LaunchModePref::SteamSilentBridge {
            if let Some(gpid) = find_running_game_pid(self.app_id, self.exe_basename.as_deref()) {
                unsafe {
                    libc::kill(gpid as libc::pid_t, libc::SIGTERM);
                }
                for _ in 0..15 {
                    if find_running_game_pid(self.app_id, self.exe_basename.as_deref()).is_none() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            let _ = self.child.try_wait();
            let _ = self.maybe_shutdown_bridge();
            return;
        }

        let pid = self.child.id() as libc::pid_t;
        if pid > 0 {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            for _ in 0..15 {
                if !self.is_alive() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn select_proton<'a>(
    env: &'a LocalSteamEnvironment,
    game_cfg: &PerGameConfig,
    default_proton_id: &str,
) -> Option<&'a ProtonTool> {
    if !game_cfg.proton_id.is_empty() {
        if let Some(p) = env.protons.iter().find(|p| p.id == game_cfg.proton_id) {
            return Some(p);
        }
    }
    if !default_proton_id.is_empty() {
        if let Some(p) = env.protons.iter().find(|p| p.id == default_proton_id) {
            return Some(p);
        }
    }
    env.protons.first()
}

fn apply_custom_env(cmd: &mut Command, raw: &str) {
    for tok in raw.split_whitespace() {
        if let Some((k, v)) = tok.split_once('=') {
            let k = k.trim();
            if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                cmd.env(k, v.trim());
            }
        }
    }
}

/// Pure builder for safe, hardware-guarded low-latency environment variables:
/// - `PROTON_USE_NTSYNC=1` only when `/dev/ntsync` exists on the host kernel.
/// - `PROTON_ENABLE_NVAPI=1` + `DXVK_ENABLE_NVAPI=1` (NVIDIA Reflex) only when an NVIDIA GPU is present.
/// - `DXVK_CONFIG` 1-frame latency queue on Proton (all GPU vendors) and `__GL_MaxFramesAllowed=1` on OpenGL.
pub fn build_low_latency_env(
    is_proton: bool,
    has_ntsync: bool,
    has_nvidia: bool,
) -> Vec<(&'static str, &'static str)> {
    let mut envs = vec![("__GL_MaxFramesAllowed", "1")];
    if is_proton {
        envs.push((
            "DXVK_CONFIG",
            "dxgi.maxFrameLatency = 1; d3d9.maxFrameLatency = 1",
        ));
        if has_ntsync {
            envs.push(("PROTON_USE_NTSYNC", "1"));
        }
        if has_nvidia {
            envs.push(("PROTON_ENABLE_NVAPI", "1"));
            envs.push(("DXVK_ENABLE_NVAPI", "1"));
        }
    }
    envs
}

/// Activates Soberano GameMode idempotently (`--game`, never toggling off if already active).
fn activate_soberano_gamemode() {
    let bin = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("dotfiles/scripts/soberano-power-rs"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("soberano-power"));
    let _ = Command::new(bin)
        .arg("--game")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Launches an installed game using the resolved hybrid strategy (0% CEF for Direct modes,
/// on-demand silent Steam bridge with auto-shutdown for Steamworks/EAC/BattlEye/DRM titles).
pub fn launch_game(
    game: &GameEntry,
    env: &LocalSteamEnvironment,
    game_cfg: &PerGameConfig,
    default_proton_id: &str,
    auto_shutdown_steam: bool,
) -> Result<RunningGame, String> {
    let mode = game.effective_mode(game_cfg);
    if game_cfg.gamemode {
        activate_soberano_gamemode();
    }
    let exe_basename = game
        .detected_exe
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().to_ascii_lowercase());
    let steam_root = env
        .steam_root
        .clone()
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/Steam")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    if mode == LaunchModePref::SteamSilentBridge {
        let was_steam_running = is_official_steam_running();
        let steam_bin = env
            .wrappers
            .steam_bin
            .clone()
            .unwrap_or_else(|| PathBuf::from("steam"));
        let mut cmd = Command::new(steam_bin);
        for var in ["GSK_RENDERER", "GDK_DISABLE", "GTK_A11Y", "RAYON_NUM_THREADS"] {
            cmd.env_remove(var);
        }
        cmd.arg("-silent")
            .arg("-nofriendsui")
            .arg("-no-browser")
            .arg(format!("steam://rungameid/{}", game.app_id))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = cmd
            .spawn()
            .map_err(|e| format!("Falha iniciando ponte Steam silenciosa: {e}"))?;
        let started_ourselves = !was_steam_running;
        // Spawn the detached zero-GTK supervisor right away (in its own setsid session) so
        // auto-shutdown still fires even if the GUI is killed, restarted, or closed abruptly.
        if started_ourselves && auto_shutdown_steam {
            let _ = spawn_detached_bridge_watcher(game.app_id, exe_basename.as_deref(), false);
        }
        return Ok(RunningGame {
            app_id: game.app_id,
            name: game.name.clone(),
            mode,
            child,
            started_at: Instant::now(),
            exe_basename,
            started_steam_ourselves: started_ourselves,
            auto_shutdown_steam,
            bridge_game_seen: false,
            bridge_missed_polls: 0,
            steam_shutdown_triggered: false,
        });
    }

    let install_dir = game
        .install_dir
        .as_ref()
        .ok_or_else(|| "Diretório de instalação do jogo não encontrado".to_string())?;
    let exe = game.detected_exe.as_ref().ok_or_else(|| {
        format!(
            "Nenhum executável encontrado em {} — use 'Ponte Steam Silenciosa'",
            install_dir.display()
        )
    })?;

    // Build wrapper chain: [gamemoderun] [gamescope --] [mangohud] [runtime] [proton] <exe> [args]
    let mut argv: Vec<String> = Vec::new();
    if game_cfg.gamemode {
        if let Some(gm) = &env.wrappers.gamemoderun {
            argv.push(gm.to_string_lossy().into_owned());
        }
    }
    if game_cfg.gamescope {
        if let Some(gs) = &env.wrappers.gamescope {
            argv.push(gs.to_string_lossy().into_owned());
            argv.push("--fullscreen".to_string());
            argv.push("--".to_string());
        }
    }
    if game_cfg.mangohud {
        if let Some(mh) = &env.wrappers.mangohud {
            argv.push(mh.to_string_lossy().into_owned());
        }
    }

    if mode == LaunchModePref::ProtonDirect {
        let proton = select_proton(env, game_cfg, default_proton_id)
            .ok_or_else(|| "Nenhum Proton instalado detectado".to_string())?;
        if let Some(rt) = env.runtimes.first() {
            argv.push(rt.entry_point.to_string_lossy().into_owned());
            argv.push("--verb=waitforexitandrun".to_string());
            argv.push("--".to_string());
        }
        argv.push(proton.proton_script.to_string_lossy().into_owned());
        argv.push("waitforexitandrun".to_string());
        argv.push(exe.to_string_lossy().into_owned());
    } else {
        // Native Linux ELF
        if let Some(rt) = env.runtimes.first() {
            argv.push(rt.entry_point.to_string_lossy().into_owned());
            argv.push("--".to_string());
        }
        argv.push(exe.to_string_lossy().into_owned());
    }

    for extra in game_cfg.custom_args.split_whitespace() {
        argv.push(extra.to_string());
    }

    let mut cmd = Command::new(&argv[0]);
    for var in ["GSK_RENDERER", "GDK_DISABLE", "GTK_A11Y", "RAYON_NUM_THREADS"] {
        cmd.env_remove(var);
    }
    cmd.args(&argv[1..])
        .current_dir(install_dir)
        .env("SteamAppId", game.app_id.to_string())
        .env("SteamGameId", game.app_id.to_string())
        .env("STEAM_COMPAT_APP_ID", game.app_id.to_string())
        .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", &steam_root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if mode == LaunchModePref::ProtonDirect {
        let lib_root = game.library_root.as_deref().unwrap_or(&steam_root);
        let compatdata = lib_root
            .join("steamapps/compatdata")
            .join(game.app_id.to_string());
        let _ = fs::create_dir_all(&compatdata);
        cmd.env("STEAM_COMPAT_DATA_PATH", &compatdata);
        if game_cfg.proton_wayland {
            cmd.env("PROTON_ENABLE_WAYLAND", "1");
        }
        if game_cfg.mangohud {
            cmd.env("MANGOHUD", "1");
        }
    } else {
        let sdk64 = steam_root.join("linux64");
        if sdk64.is_dir() {
            let cur_ld = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
            let new_ld = if cur_ld.is_empty() {
                sdk64.to_string_lossy().into_owned()
            } else {
                format!("{}:{cur_ld}", sdk64.display())
            };
            cmd.env("LD_LIBRARY_PATH", new_ld);
        }
    }

    if game_cfg.low_latency {
        let has_ntsync = Path::new("/dev/ntsync").exists();
        let has_nvidia = Path::new("/dev/nvidiactl").exists();
        for (k, v) in build_low_latency_env(
            mode == LaunchModePref::ProtonDirect,
            has_ntsync,
            has_nvidia,
        ) {
            cmd.env(k, v);
        }
    }

    apply_custom_env(&mut cmd, &game_cfg.custom_env);

    let child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao executar '{}': {e}", argv[0]))?;

    Ok(RunningGame {
        app_id: game.app_id,
        name: game.name.clone(),
        mode,
        child,
        started_at: Instant::now(),
        exe_basename,
        started_steam_ourselves: false,
        auto_shutdown_steam: false,
        bridge_game_seen: false,
        bridge_missed_polls: 0,
        steam_shutdown_triggered: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_official_steam_vs_soberano_steam() {
        assert!(is_official_steam_cmdline(
            "steam",
            b"/home/u/.local/share/Steam/ubuntu12_32/steam\0-silent\0"
        ));
        assert!(is_official_steam_cmdline(
            "steam.sh",
            b"/home/u/.local/share/Steam/steam.sh\0"
        ));
        assert!(!is_official_steam_cmdline(
            "soberano-steam-",
            b"/home/u/dotfiles/scripts/soberano-steam-rs\0"
        ));
        assert!(!is_official_steam_cmdline(
            "steamwebhelper",
            b"/home/u/.local/share/Steam/ubuntu12_64/steamwebhelper\0"
        ));
    }

    #[test]
    fn matches_game_process_by_env_and_exe_without_matching_url_launcher() {
        let env = b"PATH=/usr/bin\0SteamAppId=3241660\0HOME=/home/u\0";
        let cmd_game = b"Z:\\mnt\\games\\REPO\\REPO.exe\0-popupwindow\0";
        assert!(matches_game_process(3241660, Some("repo.exe"), env, cmd_game));
        assert!(!matches_game_process(999999, None, env, cmd_game));
        // Exe basename fallback even when environ unreadable
        assert!(matches_game_process(999999, Some("repo.exe"), b"", cmd_game));
        // Never match the transient `steam steam://rungameid/...` launcher invocation
        let cmd_steam = b"/usr/bin/steam\0-silent\0steam://rungameid/3241660\0";
        assert!(!matches_game_process(3241660, Some("repo.exe"), env, cmd_steam));
    }

    #[test]
    fn detects_any_active_steam_game_env_and_ignores_client_or_zero() {
        assert!(has_any_steam_game_env(
            b"HOME=/home/u\0SteamAppId=632360\0",
            b"Z:\\games\\Risk of Rain 2.exe\0"
        ));
        assert!(!has_any_steam_game_env(
            b"SteamAppId=0\0",
            b"/usr/bin/game\0"
        ));
        assert!(!has_any_steam_game_env(
            b"SteamAppId=632360\0",
            b"/home/u/.local/share/Steam/ubuntu12_32/steam\0"
        ));
    }

    #[test]
    fn low_latency_env_guards_ntsync_and_nvidia_cleanly() {
        // AMD + older kernel without /dev/ntsync -> zero NVIDIA/NTSYNC vars leaked
        let amd_old = build_low_latency_env(true, false, false);
        assert!(amd_old.iter().any(|(k, _)| *k == "DXVK_CONFIG"));
        assert!(amd_old.iter().any(|(k, v)| *k == "__GL_MaxFramesAllowed" && *v == "1"));
        assert!(!amd_old.iter().any(|(k, _)| *k == "PROTON_USE_NTSYNC"));
        assert!(!amd_old.iter().any(|(k, _)| *k == "PROTON_ENABLE_NVAPI"));

        // NVIDIA + kernel with /dev/ntsync -> enables NTSYNC + NVAPI/Reflex + 1-frame queue
        let nv_new = build_low_latency_env(true, true, true);
        assert!(nv_new.iter().any(|(k, v)| *k == "PROTON_USE_NTSYNC" && *v == "1"));
        assert!(nv_new.iter().any(|(k, v)| *k == "PROTON_ENABLE_NVAPI" && *v == "1"));
        assert!(nv_new.iter().any(|(k, v)| *k == "DXVK_ENABLE_NVAPI" && *v == "1"));

        // Native Linux ELF -> no DXVK/Proton vars
        let native = build_low_latency_env(false, true, true);
        assert_eq!(native, vec![("__GL_MaxFramesAllowed", "1")]);
    }

    #[test]
    fn matches_valve_reaper_steamlaunch_appid_for_proton_eac_games() {
        let cmd_reaper = b"/home/u/.local/share/Steam/ubuntu12_32/reaper\0SteamLaunch\0AppId=2437170\0--\0/home/u/proton\0";
        assert!(matches_game_process(2437170, Some("hemingway.exe"), b"", cmd_reaper));
        assert!(!matches_game_process(12345, Some("hemingway.exe"), b"", cmd_reaper));
        assert!(has_any_steam_game_env(b"", cmd_reaper));
    }
}
