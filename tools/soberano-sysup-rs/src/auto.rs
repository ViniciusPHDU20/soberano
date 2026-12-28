// Hardened Autonomous Headless System & Project Updater (`soberano-sysup-helper`)
//
// Security model:
// - Root-owned immutable binary copied to `/usr/local/libexec/soberano-sysup-helper` (`0:0:755`).
// - `/etc/sudoers.d/50-soberano-sysup` (`0:0:440`, validated with `visudo -cf`) permits ONLY three
//   fixed, argument-less, wildcard-free commands for `%wheel`:
//     1) `--helper-pacman-syu`   : signed official repos via `/usr/bin/pacman -Syu --noconfirm`
//     2) `--helper-trigger-now`  : `systemctl start --no-block soberano-sysup-auto.service`
//     3) `--helper-sync-schedule`: reads ONLY validated enums/HH:MM from target user's `system.conf`
//                                  (never executed as shell) to update the system timer drop-in.
// - Never runs `$HOME/dotfiles` scripts, `makepkg`, or `yay`/`paru` as root: all user-space work
//   drops privileges via `/usr/bin/runuser -u <TARGET_USER>`.
// - Never forces `--overwrite` and never deletes `/var/lib/pacman/db.lck`.

use crate::{parse_hhmm, parse_system_conf_str, AutoSchedule, RebuildScope, UpdateMode};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const HELPER_BIN: &str = "/usr/local/libexec/soberano-sysup-helper";
pub const SUDOERS_PATH: &str = "/etc/sudoers.d/50-soberano-sysup";
pub const ROOT_CONF_PATH: &str = "/etc/soberano/sysup-auto.conf";
pub const SERVICE_PATH: &str = "/etc/systemd/system/soberano-sysup-auto.service";
pub const TIMER_PATH: &str = "/etc/systemd/system/soberano-sysup-auto.timer";
pub const TIMER_DROPIN_DIR: &str = "/etc/systemd/system/soberano-sysup-auto.timer.d";
pub const TIMER_DROPIN_PATH: &str = "/etc/systemd/system/soberano-sysup-auto.timer.d/schedule.conf";
pub const STATE_DIR: &str = "/var/lib/soberano-sysup";
pub const LAST_RUN_PATH: &str = "/var/lib/soberano-sysup/last-run.env";
pub const LOG_PATH: &str = "/var/log/soberano-sysup-auto.log";
const LOCK_PATH: &str = "/run/lock/soberano-sysup.lock";
const PACMAN_LOCK: &str = "/var/lib/pacman/db.lck";
const GAMEMODE_STATE: &str = "/tmp/soberano_gamemode.state";
const MAX_LOG_BYTES: u64 = 512 * 1024;

/// Static root-owned whitelist of retired legacy desktop utility packages replaced by Soberano's
/// native Rust suite. Display managers (SDDM/GDM/LightDM/Ly/tuigreet) are intentionally excluded
/// so autonomous mode never changes the login manager without interactive user consent.
/// Nemo-only extension plugins that cannot operate without `nemo`; retired cleanly together
/// with `nemo` so users with `nemo-fileroller` etc. don't get stuck keeping redundant Nemo.
const NEMO_ONLY_PLUGINS: &[&str] = &[
    "nemo-fileroller",
    "nemo-preview",
    "nemo-share",
    "nemo-seahorse",
    "nemo-image-converter",
    "nemo-terminal",
];

pub const LEGACY_RETIRE_CANDIDATES: &[&str] = &[
    "pavucontrol",
    "hyprlock",
    "swaylock",
    "swaylock-effects",
    "quickshell",
    "fuzzel",
    "gnome-calculator",
    "grim",
    "slurp",
    "swappy",
    "hyprpicker",
    "hyprpolkitagent",
    "wayle",
    "wayle-bin",
    "wayle-git",
    "nemo-fileroller",
    "nemo-preview",
    "nemo-share",
    "nemo-seahorse",
    "nemo-image-converter",
    "nemo-terminal",
    "nemo",
];

/// Static root-owned whitelist of lightweight runtime backends required by `soberano-files-rs`
/// (AES-256 7z/volumes, Trash/SFTP/SMB, disk mount, Type-2 AppImage). Marked `--asexplicit`
/// before retiring `nemo` so `pacman -Rns nemo` never removes shared GVFS/UDisks backends.
const SOBERANO_FILES_RUNTIME_DEPS: &[&str] = &["7zip", "gvfs", "gvfs-smb", "udisks2", "fuse2"];

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn geteuid() -> u32;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoConfig {
    pub target_user: String,
    pub mode: UpdateMode,
    pub scope: RebuildScope,
    pub schedule: AutoSchedule,
    pub time: String,
    pub defer_on_gaming: bool,
    pub defer_on_battery: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRunInfo {
    pub epoch: u64,
    pub status: String,
    pub summary: String,
    pub reboot_recommended: bool,
    pub official_updated: usize,
    pub aur_pending: usize,
    pub legacy_removed: Vec<String>,
    pub orphans_removed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct AutoStatus {
    pub helper_installed: bool,
    pub sudoers_present: bool,
    pub timer_enabled: bool,
    pub timer_active: bool,
    pub service_running: bool,
    pub config: Option<AutoConfig>,
    pub last_run: Option<LastRunInfo>,
}

impl AutoStatus {
    pub fn is_fully_active(&self) -> bool {
        self.helper_installed && self.sudoers_present && self.config.is_some()
    }
}

pub fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn validate_username(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err("Nome de usuário inválido para o modo autônomo.".to_string());
    }
    if trimmed == "root" {
        return Err("O usuário alvo do modo autônomo não pode ser root.".to_string());
    }
    let mut chars = trimmed.chars();
    let first = chars.next().unwrap_or('_');
    if !(first.is_ascii_lowercase() || first == '_') {
        return Err(format!("Nome de usuário inválido: '{trimmed}'."));
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Err(format!("Nome de usuário contém caracteres inválidos: '{trimmed}'."));
    }
    Ok(trimmed.to_string())
}

/// Resolves `(uid, home_dir)` for `username` from `/etc/passwd` content, requiring `uid >= 1000`.
pub fn parse_passwd_user(passwd_text: &str, username: &str) -> Option<(u32, String)> {
    for line in passwd_text.lines() {
        let mut fields = line.split(':');
        let name = fields.next()?;
        if name != username {
            continue;
        }
        let _pw = fields.next()?;
        let uid: u32 = fields.next()?.parse().ok()?;
        let _gid = fields.next()?;
        let _gecos = fields.next()?;
        let home = fields.next()?.trim();
        if uid >= 1000 && !home.is_empty() && home.starts_with('/') {
            return Some((uid, home.to_string()));
        }
        return None;
    }
    None
}

fn resolve_target_user_info(username: &str) -> Result<(u32, String), String> {
    let clean = validate_username(username)?;
    let raw = fs::read_to_string("/etc/passwd")
        .map_err(|e| format!("Falha ao ler /etc/passwd: {e}"))?;
    parse_passwd_user(&raw, &clean).ok_or_else(|| {
        format!("Usuário '{clean}' não encontrado em /etc/passwd ou possui UID < 1000.")
    })
}

pub fn build_sudoers_content() -> &'static str {
    "# Soberano Autonomous Update Helper (root-owned binary, zero wildcards)\n\
     # Installed via `soberano-sysup-rs --install-auto-helper`.\n\
     # Permits ONLY fixed, argument-less privileged actions on official repos and timer sync.\n\
     %wheel ALL=(root) NOPASSWD: /usr/local/libexec/soberano-sysup-helper --helper-pacman-syu, /usr/local/libexec/soberano-sysup-helper --helper-trigger-now, /usr/local/libexec/soberano-sysup-helper --helper-sync-schedule\n"
}

pub fn build_service_unit() -> &'static str {
    "[Unit]\n\
     Description=Soberano Autonomous Headless System & Project Updater\n\
     After=network-online.target\n\
     Wants=network-online.target\n\
     \n\
     [Service]\n\
     Type=oneshot\n\
     ExecStart=/usr/local/libexec/soberano-sysup-helper --helper-run-auto\n\
     Nice=15\n\
     IOSchedulingClass=idle\n\
     TimeoutStartSec=2400\n\
     StandardOutput=journal\n\
     StandardError=journal\n"
}

pub fn build_timer_unit() -> &'static str {
    "[Unit]\n\
     Description=Soberano Autonomous System Updater Timer\n\
     \n\
     [Timer]\n\
     OnBootSec=5min\n\
     OnUnitActiveSec=2h\n\
     RandomizedDelaySec=2min\n\
     Persistent=true\n\
     \n\
     [Install]\n\
     WantedBy=timers.target\n"
}

pub fn build_system_timer_dropin(hhmm: &str) -> Result<String, String> {
    let norm = parse_hhmm(hhmm)?;
    Ok(format!(
        "# Gerenciado pelo Soberano SysUp Autônomo\n\
         [Timer]\n\
         OnBootSec=\n\
         OnUnitActiveSec=\n\
         OnCalendar=*-*-* {norm}:00\n\
         RandomizedDelaySec=2min\n\
         Persistent=true\n"
    ))
}

pub fn render_root_conf(cfg: &AutoConfig) -> String {
    format!(
        "# Soberano Autonomous Update Configuration (root-owned)\n\
         TARGET_USER=\"{}\"\n\
         MODE=\"{}\"\n\
         SCOPE=\"{}\"\n\
         SCHEDULE=\"{}\"\n\
         TIME=\"{}\"\n\
         DEFER_ON_GAMING=\"{}\"\n\
         DEFER_ON_BATTERY=\"{}\"\n",
        cfg.target_user,
        cfg.mode.as_str(),
        cfg.scope.as_str(),
        cfg.schedule.as_str(),
        cfg.time,
        if cfg.defer_on_gaming { "true" } else { "false" },
        if cfg.defer_on_battery { "true" } else { "false" },
    )
}

pub fn parse_root_conf(raw: &str) -> Option<AutoConfig> {
    let mut target_user = String::new();
    let mut mode = UpdateMode::Fast;
    let mut scope = RebuildScope::Desktop;
    let mut schedule = AutoSchedule::Daily;
    let mut time = "04:00".to_string();
    let mut defer_on_gaming = true;
    let mut defer_on_battery = true;

    for line in raw.lines() {
        let clean = line.trim();
        if clean.is_empty() || clean.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = clean.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match k.trim() {
                "TARGET_USER" => target_user = val.to_string(),
                "MODE" => {
                    mode = match val {
                        "aur" | "partial" => UpdateMode::Aur,
                        "source" => UpdateMode::Source,
                        _ => UpdateMode::Fast,
                    };
                }
                "SCOPE" => {
                    scope = if val == "all" {
                        RebuildScope::All
                    } else {
                        RebuildScope::Desktop
                    };
                }
                "SCHEDULE" => schedule = AutoSchedule::parse(val),
                "TIME" => {
                    if let Ok(norm) = parse_hhmm(val) {
                        time = norm;
                    }
                }
                "DEFER_ON_GAMING" => defer_on_gaming = !matches!(val, "false" | "0" | "no"),
                "DEFER_ON_BATTERY" => defer_on_battery = !matches!(val, "false" | "0" | "no"),
                _ => {}
            }
        }
    }

    let valid_user = validate_username(&target_user).ok()?;
    Some(AutoConfig {
        target_user: valid_user,
        mode,
        scope,
        schedule,
        time,
        defer_on_gaming,
        defer_on_battery,
    })
}

fn sanitize_single_line(raw: &str) -> String {
    raw.replace(['\r', '\n', '"', '\\'], " ")
        .trim()
        .chars()
        .take(240)
        .collect()
}

pub fn render_last_run(info: &LastRunInfo) -> String {
    format!(
        "LAST_RUN_EPOCH=\"{}\"\n\
         LAST_RUN_STATUS=\"{}\"\n\
         LAST_RUN_SUMMARY=\"{}\"\n\
         REBOOT_RECOMMENDED=\"{}\"\n\
         OFFICIAL_UPDATED=\"{}\"\n\
         AUR_PENDING=\"{}\"\n\
         LEGACY_REMOVED=\"{}\"\n\
         ORPHANS_REMOVED=\"{}\"\n",
        info.epoch,
        sanitize_single_line(&info.status),
        sanitize_single_line(&info.summary),
        if info.reboot_recommended { "true" } else { "false" },
        info.official_updated,
        info.aur_pending,
        sanitize_single_line(&info.legacy_removed.join(",")),
        sanitize_single_line(&info.orphans_removed.join(",")),
    )
}

pub fn parse_last_run(raw: &str) -> Option<LastRunInfo> {
    let mut epoch = 0u64;
    let mut status = String::new();
    let mut summary = String::new();
    let mut reboot_recommended = false;
    let mut official_updated = 0usize;
    let mut aur_pending = 0usize;
    let mut legacy_removed = Vec::new();
    let mut orphans_removed = Vec::new();

    for line in raw.lines() {
        let clean = line.trim();
        if clean.is_empty() || clean.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = clean.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match k.trim() {
                "LAST_RUN_EPOCH" => epoch = val.parse().unwrap_or(0),
                "LAST_RUN_STATUS" => status = val.to_string(),
                "LAST_RUN_SUMMARY" => summary = val.to_string(),
                "REBOOT_RECOMMENDED" => reboot_recommended = val == "true",
                "OFFICIAL_UPDATED" => official_updated = val.parse().unwrap_or(0),
                "AUR_PENDING" => aur_pending = val.parse().unwrap_or(0),
                "LEGACY_REMOVED" => {
                    legacy_removed = val
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                "ORPHANS_REMOVED" => {
                    orphans_removed = val
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
    }
    if status.is_empty() {
        return None;
    }
    Some(LastRunInfo {
        epoch,
        status,
        summary,
        reboot_recommended,
        official_updated,
        aur_pending,
        legacy_removed,
        orphans_removed,
    })
}

fn write_root_file(path: &Path, content: &str, mode: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, content)
        .map_err(|e| format!("Falha ao gravar temporário {}: {e}", tmp.display()))?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("Falha ao ajustar permissões de {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Falha ao instalar {}: {e}", path.display())
    })
}

fn apply_system_timer_schedule(schedule: AutoSchedule, hhmm: &str) -> Result<(), String> {
    let dropin_path = Path::new(TIMER_DROPIN_PATH);
    match schedule {
        AutoSchedule::Daily => {
            let content = build_system_timer_dropin(hhmm)?;
            write_root_file(dropin_path, &content, 0o644)?;
            let _ = Command::new("/usr/bin/systemctl")
                .arg("daemon-reload")
                .status();
            let st = Command::new("/usr/bin/systemctl")
                .args(["enable", "--now", "soberano-sysup-auto.timer"])
                .status()
                .map_err(|e| format!("Falha ao habilitar timer systemd: {e}"))?;
            if !st.success() {
                return Err("systemctl enable --now soberano-sysup-auto.timer falhou.".to_string());
            }
        }
        AutoSchedule::Periodic => {
            if dropin_path.exists() {
                let _ = fs::remove_file(dropin_path);
            }
            let _ = Command::new("/usr/bin/systemctl")
                .arg("daemon-reload")
                .status();
            let st = Command::new("/usr/bin/systemctl")
                .args(["enable", "--now", "soberano-sysup-auto.timer"])
                .status()
                .map_err(|e| format!("Falha ao habilitar timer systemd: {e}"))?;
            if !st.success() {
                return Err("systemctl enable --now soberano-sysup-auto.timer falhou.".to_string());
            }
        }
        AutoSchedule::Manual => {
            let _ = Command::new("/usr/bin/systemctl")
                .args(["disable", "--now", "soberano-sysup-auto.timer"])
                .status();
            let _ = Command::new("/usr/bin/systemctl")
                .arg("daemon-reload")
                .status();
        }
    }
    Ok(())
}

pub fn install_auto_helper(
    user_arg: Option<&str>,
    mode: UpdateMode,
    scope: RebuildScope,
    schedule: AutoSchedule,
    time: &str,
) -> Result<(), String> {
    if !is_root() {
        return Err("Instalação do modo autônomo exige privilégios root (use sudo).".to_string());
    }
    let norm_time = parse_hhmm(time)?;
    let chosen_user = match user_arg {
        Some(u) if !u.trim().is_empty() => u.trim().to_string(),
        _ => std::env::var("SUDO_USER")
            .ok()
            .filter(|s| !s.trim().is_empty() && s.trim() != "root")
            .ok_or_else(|| {
                "Informe --user <usuario> ou execute via sudo a partir de um usuário normal."
                    .to_string()
            })?,
    };
    let (_uid, _home) = resolve_target_user_info(&chosen_user)?;

    // 1. Install root-owned immutable copy of this binary at /usr/local/libexec/soberano-sysup-helper
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Falha ao resolver caminho do binário atual: {e}"))?;
    let helper_path = Path::new(HELPER_BIN);
    if current_exe != helper_path {
        if let Some(parent) = helper_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
        }
        let st = Command::new("/usr/bin/install")
            .args(["-o", "root", "-g", "root", "-m", "0755"])
            .arg(&current_exe)
            .arg(helper_path)
            .status()
            .map_err(|e| format!("Falha ao executar /usr/bin/install: {e}"))?;
        if !st.success() {
            return Err(format!("Falha ao instalar {HELPER_BIN}."));
        }
    }

    // 2. Install root-owned config & systemd units
    let cfg = AutoConfig {
        target_user: chosen_user,
        mode,
        scope,
        schedule,
        time: norm_time.clone(),
        defer_on_gaming: true,
        defer_on_battery: true,
    };
    write_root_file(Path::new(ROOT_CONF_PATH), &render_root_conf(&cfg), 0o644)?;
    write_root_file(Path::new(SERVICE_PATH), build_service_unit(), 0o644)?;
    write_root_file(Path::new(TIMER_PATH), build_timer_unit(), 0o644)?;

    // 3. Validate sudoers drop-in with visudo -cf BEFORE installing atomically
    let sudoers_tmp = PathBuf::from(format!(
        "/etc/sudoers.d/.soberano-sysup.tmp.{}",
        std::process::id()
    ));
    fs::write(&sudoers_tmp, build_sudoers_content())
        .map_err(|e| format!("Falha ao gravar sudoers temporário: {e}"))?;
    fs::set_permissions(&sudoers_tmp, fs::Permissions::from_mode(0o440))
        .map_err(|e| format!("Falha ao ajustar permissão 0440 do sudoers: {e}"))?;
    let visudo_ok = Command::new("/usr/bin/visudo")
        .args(["-cf"])
        .arg(&sudoers_tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !visudo_ok {
        let _ = fs::remove_file(&sudoers_tmp);
        return Err("Validação visudo -cf falhou — regra sudoers não foi instalada.".to_string());
    }
    fs::rename(&sudoers_tmp, SUDOERS_PATH).map_err(|e| {
        let _ = fs::remove_file(&sudoers_tmp);
        format!("Falha ao instalar {SUDOERS_PATH}: {e}")
    })?;

    // 4. Create state dir & readable log file
    fs::create_dir_all(STATE_DIR)
        .map_err(|e| format!("Falha ao criar {STATE_DIR}: {e}"))?;
    if !Path::new(LOG_PATH).exists() {
        let _ = write_root_file(Path::new(LOG_PATH), "", 0o644);
    }

    // 5. Enable/configure system timer
    apply_system_timer_schedule(schedule, &norm_time)?;

    println!("✓ Modo Autônomo Soberano ativado com segurança!");
    println!("  • Helper root : {HELPER_BIN} (root:root 0755)");
    println!("  • Sudoers     : {SUDOERS_PATH} (validado com visudo, zero wildcards)");
    println!(
        "  • Agendamento : {} ({}) • Perfil: {} • Usuário: {}",
        cfg.schedule.as_str(),
        cfg.time,
        cfg.mode.as_str(),
        cfg.target_user
    );
    Ok(())
}

pub fn uninstall_auto_helper() -> Result<(), String> {
    if !is_root() {
        return Err("Revogação do modo autônomo exige privilégios root (use sudo).".to_string());
    }
    let _ = Command::new("/usr/bin/systemctl")
        .args(["disable", "--now", "soberano-sysup-auto.timer"])
        .status();
    let _ = Command::new("/usr/bin/systemctl")
        .args(["stop", "soberano-sysup-auto.service"])
        .status();

    for p in [
        TIMER_DROPIN_PATH,
        TIMER_PATH,
        SERVICE_PATH,
        SUDOERS_PATH,
        ROOT_CONF_PATH,
        HELPER_BIN,
        LAST_RUN_PATH,
    ] {
        let path = Path::new(p);
        if path.exists() {
            fs::remove_file(path)
                .map_err(|e| format!("Falha ao remover {}: {e}", path.display()))?;
        }
    }
    let _ = fs::remove_dir(TIMER_DROPIN_DIR);
    let _ = Command::new("/usr/bin/systemctl")
        .arg("daemon-reload")
        .status();
    println!("✓ Modo Autônomo Soberano revogado e removido completamente.");
    Ok(())
}

/// Strictly parses target user's `system.conf` as plain text (never executed as shell) and syncs
/// only whitelisted enum/HH:MM values into `/etc/soberano/sysup-auto.conf` and the system timer.
pub fn helper_sync_schedule() -> Result<(), String> {
    if !is_root() {
        return Err("--helper-sync-schedule exige root.".to_string());
    }
    let raw_root = fs::read_to_string(ROOT_CONF_PATH)
        .map_err(|_| "Modo autônomo não está configurado em /etc/soberano/sysup-auto.conf.".to_string())?;
    let mut cfg = parse_root_conf(&raw_root)
        .ok_or_else(|| "Configuração raiz /etc/soberano/sysup-auto.conf inválida.".to_string())?;
    let (_uid, target_home) = resolve_target_user_info(&cfg.target_user)?;

    let user_conf_path = PathBuf::from(&target_home).join(".config/soberano/system.conf");
    let meta = fs::metadata(&user_conf_path)
        .map_err(|e| format!("Não foi possível ler {}: {e}", user_conf_path.display()))?;
    if meta.len() > 16 * 1024 {
        return Err("system.conf excede o limite seguro de 16 KiB.".to_string());
    }
    let raw_user = fs::read_to_string(&user_conf_path)
        .map_err(|e| format!("Falha ao ler {}: {e}", user_conf_path.display()))?;
    let parsed = parse_system_conf_str(&raw_user, cfg.schedule);

    cfg.mode = parsed.mode;
    cfg.scope = parsed.scope;
    cfg.schedule = parsed.auto_mode;
    cfg.time = parse_hhmm(&parsed.auto_time)?;

    write_root_file(Path::new(ROOT_CONF_PATH), &render_root_conf(&cfg), 0o644)?;
    apply_system_timer_schedule(cfg.schedule, &cfg.time)?;
    Ok(())
}

struct FlockGuard {
    _file: fs::File,
}

fn acquire_sysup_lock() -> Result<FlockGuard, String> {
    if let Some(parent) = Path::new(LOCK_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(LOCK_PATH)
        .map_err(|e| format!("Falha ao abrir lock {LOCK_PATH}: {e}"))?;
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if rc != 0 {
        return Err("Outra atualização do Soberano já está em andamento (flock ocupado).".to_string());
    }
    Ok(FlockGuard { _file: file })
}

const MIN_ROOT_FREE_MB: u64 = 2048;
const MIN_BOOT_FREE_MB: u64 = 150;

pub fn parse_df_avail_mb(raw: &str) -> Option<(String, u64)> {
    let line = raw.lines().nth(1)?;
    let mut cols = line.split_whitespace();
    let dev = cols.next()?.to_string();
    let _total = cols.next()?;
    let _used = cols.next()?;
    let avail_mb = cols.next()?.parse::<u64>().ok()?;
    Some((dev, avail_mb))
}

pub fn validate_disk_space_thresholds(root_mb: u64, boot_mb: Option<u64>) -> Result<(), String> {
    if root_mb < MIN_ROOT_FREE_MB {
        return Err(format!(
            "Espaço livre insuficiente em / ({root_mb} MiB < {MIN_ROOT_FREE_MB} MiB)."
        ));
    }
    if let Some(bm) = boot_mb {
        if bm < MIN_BOOT_FREE_MB {
            return Err(format!(
                "Espaço livre insuficiente em /boot ({bm} MiB < {MIN_BOOT_FREE_MB} MiB)."
            ));
        }
    }
    Ok(())
}

fn df_avail_mb(path: &str) -> Option<(String, u64)> {
    let out = Command::new("/usr/bin/df")
        .args(["-Pm", path])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_df_avail_mb(&String::from_utf8_lossy(&out.stdout))
}

fn check_disk_space_preflight() -> Result<(), String> {
    let Some((root_dev, root_mb)) = df_avail_mb("/") else {
        return Ok(());
    };
    let boot_mb = if Path::new("/boot").is_dir() {
        df_avail_mb("/boot").and_then(|(bdev, bmb)| {
            if bdev != root_dev {
                Some(bmb)
            } else {
                None
            }
        })
    } else {
        None
    };
    validate_disk_space_thresholds(root_mb, boot_mb)
}

pub fn is_critical_pacnew_path(path: &str) -> bool {
    path.ends_with(".pacnew")
        && (path.starts_with("/etc/pam.d/")
            || path.starts_with("/etc/greetd/")
            || path.starts_with("/etc/sudoers")
            || matches!(
                path,
                "/etc/passwd.pacnew"
                    | "/etc/shadow.pacnew"
                    | "/etc/group.pacnew"
                    | "/etc/gshadow.pacnew"
                    | "/etc/mkinitcpio.conf.pacnew"
                    | "/etc/pacman.conf.pacnew"
                    | "/etc/fstab.pacnew"
            ))
}

fn find_critical_pacnew_files() -> Vec<String> {
    let mut found = Vec::new();
    for dir in ["/etc", "/etc/pam.d", "/etc/greetd", "/etc/sudoers.d"] {
        if let Ok(entries) = fs::read_dir(dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                let s = p.to_string_lossy();
                if is_critical_pacnew_path(&s) {
                    found.push(s.to_string());
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

pub fn helper_pacman_syu() -> Result<(), String> {
    if !is_root() {
        return Err("--helper-pacman-syu exige root.".to_string());
    }
    let _lock = acquire_sysup_lock()?;
    if Path::new(PACMAN_LOCK).exists() {
        return Err("pacman já está em uso (/var/lib/pacman/db.lck presente).".to_string());
    }
    check_disk_space_preflight()?;
    let status = Command::new("/usr/bin/pacman")
        .args(["-Syu", "--noconfirm"])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .status()
        .map_err(|e| format!("Falha ao executar /usr/bin/pacman: {e}"))?;
    if !status.success() {
        return Err(format!(
            "pacman -Syu retornou código {}.",
            status.code().unwrap_or(1)
        ));
    }
    Ok(())
}

pub fn helper_trigger_now() -> Result<(), String> {
    if !is_root() {
        return Err("--helper-trigger-now exige root.".to_string());
    }
    if !Path::new(SERVICE_PATH).is_file() {
        return Err("Serviço soberano-sysup-auto.service não está instalado.".to_string());
    }
    let status = Command::new("/usr/bin/systemctl")
        .args(["start", "--no-block", "soberano-sysup-auto.service"])
        .status()
        .map_err(|e| format!("Falha ao disparar soberano-sysup-auto.service: {e}"))?;
    if !status.success() {
        return Err("systemctl start soberano-sysup-auto.service falhou.".to_string());
    }
    Ok(())
}

/// Returns `true` if the machine is running strictly on discharging battery (no AC online).
pub fn detect_discharging_battery_in(power_supply_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(power_supply_dir) else {
        return false;
    };
    let mut mains_online = false;
    let mut battery_discharging = false;

    for entry in entries.flatten() {
        let p = entry.path();
        let kind = fs::read_to_string(p.join("type"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if kind == "Mains" || kind == "USB" {
            if let Ok(on) = fs::read_to_string(p.join("online")) {
                if on.trim() == "1" {
                    mains_online = true;
                }
            }
        } else if kind == "Battery" {
            if let Ok(st) = fs::read_to_string(p.join("status")) {
                if st.trim().eq_ignore_ascii_case("Discharging") {
                    battery_discharging = true;
                }
            }
        }
    }
    !mains_online && battery_discharging
}

/// Parses `/proc/net/route` and returns `true` if any active default route (`00000000`) exists.
pub fn parse_proc_net_route_has_default(route_text: &str) -> bool {
    for line in route_text.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(_iface) = cols.next() else { continue };
        let Some(dest) = cols.next() else { continue };
        let Some(_gw) = cols.next() else { continue };
        let Some(flags_hex) = cols.next() else { continue };
        let flags = u32::from_str_radix(flags_hex, 16).unwrap_or(0);
        // RTF_UP (0x1) and default destination 00000000
        if dest == "00000000" && (flags & 0x1) != 0 {
            return true;
        }
    }
    false
}

/// Parses Hyprland `j/activewindow` JSON for `"fullscreen": <n>` (`n != 0`).
pub fn parse_hypr_activewindow_fullscreen(json_text: &str) -> bool {
    for line in json_text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("\"fullscreen\"") {
            if let Some((_, val)) = rest.split_once(':') {
                let num_s = val.trim().trim_end_matches(',');
                if let Ok(n) = num_s.parse::<i32>() {
                    return n != 0;
                }
            }
        }
    }
    false
}

fn detect_hyprland_fullscreen(uid: u32) -> bool {
    let hypr_dir = PathBuf::from(format!("/run/user/{uid}/hypr"));
    let Ok(entries) = fs::read_dir(&hypr_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let sock = entry.path().join(".socket.sock");
        if !sock.exists() {
            continue;
        }
        if let Ok(mut stream) = UnixStream::connect(&sock) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
            if stream.write_all(b"j/activewindow").is_ok() {
                let mut buf = String::new();
                if stream.read_to_string(&mut buf).is_ok()
                    && parse_hypr_activewindow_fullscreen(&buf)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn detect_active_game_process() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            let c = comm.trim();
            if matches!(
                c,
                "gamescope"
                    | "wine64-preloader"
                    | "wine-preloader"
                    | "cs2"
                    | "dota2"
                    | "hl2_linux"
            ) {
                return true;
            }
        }
    }
    false
}

fn detect_gaming_or_fullscreen(uid: u32) -> Option<&'static str> {
    if let Ok(raw) = fs::read_to_string(GAMEMODE_STATE) {
        if raw.trim() == "1" {
            return Some("GameMode ativo");
        }
    }
    if detect_active_game_process() {
        return Some("jogo em execução");
    }
    if detect_hyprland_fullscreen(uid) {
        return Some("janela em tela cheia");
    }
    None
}

fn parse_pacman_q_map(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(ver)) = (parts.next(), parts.next()) {
            map.insert(name.to_string(), ver.to_string());
        }
    }
    map
}

/// Returns `(total_upgraded_or_new, kernel_or_nvidia_changed_names)` from two `pacman -Q` snapshots.
pub fn diff_pacman_snapshots(before: &str, after: &str) -> (usize, Vec<String>) {
    let prev = parse_pacman_q_map(before);
    let curr = parse_pacman_q_map(after);
    let mut total = 0usize;
    let mut reboot_pkgs = Vec::new();
    for (pkg, new_ver) in &curr {
        let changed = match prev.get(pkg) {
            Some(old_ver) => old_ver != new_ver,
            None => true,
        };
        if changed {
            total += 1;
            let is_kern = pkg == "linux"
                || pkg.starts_with("linux-")
                    && !pkg.ends_with("-headers")
                    && !pkg.ends_with("-docs")
                    && !pkg.starts_with("linux-api-")
                    && !pkg.starts_with("linux-firmware");
            let is_nv = pkg == "nvidia"
                || pkg.starts_with("nvidia-open")
                || pkg.starts_with("nvidia-dkms")
                || pkg.starts_with("nvidia-utils");
            if is_kern || is_nv {
                reboot_pkgs.push(pkg.clone());
            }
        }
    }
    (total, reboot_pkgs)
}

fn snapshot_pacman_q() -> String {
    Command::new("/usr/bin/pacman")
        .arg("-Q")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

fn append_auto_log(line: &str) {
    if let Ok(meta) = fs::metadata(LOG_PATH) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::write(LOG_PATH, "[log rotacionado pelo soberano-sysup-helper]\n");
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(LOG_PATH) {
        let _ = writeln!(f, "[{}] {line}", now_epoch());
    }
    let _ = fs::set_permissions(LOG_PATH, fs::Permissions::from_mode(0o644));
}

fn write_last_run_state(info: &LastRunInfo) {
    let _ = fs::create_dir_all(STATE_DIR);
    let _ = write_root_file(Path::new(LAST_RUN_PATH), &render_last_run(info), 0o644);
}

fn notify_target_user(
    target_user: &str,
    uid: u32,
    urgency: &str,
    title: &str,
    body: &str,
) {
    let bus = format!("/run/user/{uid}/bus");
    if !Path::new(&bus).exists() {
        return;
    }
    let _ = Command::new("/usr/bin/runuser")
        .args([
            "-u",
            target_user,
            "--",
            "/usr/bin/env",
            &format!("XDG_RUNTIME_DIR=/run/user/{uid}"),
            &format!("DBUS_SESSION_BUS_ADDRESS=unix:path={bus}"),
            "/usr/bin/notify-send",
            "-a",
            "Soberano Update",
            "-u",
            urgency,
            "-t",
            "9000",
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn run_as_target_user_with_env(
    target_user: &str,
    uid: u32,
    home: &str,
    extra_env: &[(&str, &str)],
    program: &str,
    args: &[&str],
) -> std::io::Result<std::process::Output> {
    let bus = format!("/run/user/{uid}/bus");
    let path_env = format!("{home}/.local/bin:/usr/local/bin:/usr/bin:/bin");
    let mut cmd = Command::new("/usr/bin/runuser");
    cmd.args([
        "-u",
        target_user,
        "--",
        "/usr/bin/env",
        &format!("HOME={home}"),
        &format!("USER={target_user}"),
        &format!("LOGNAME={target_user}"),
        &format!("XDG_RUNTIME_DIR=/run/user/{uid}"),
        &format!("DBUS_SESSION_BUS_ADDRESS=unix:path={bus}"),
        &format!("PATH={path_env}"),
    ]);
    for (k, v) in extra_env {
        cmd.arg(format!("{k}={v}"));
    }
    cmd.arg(program);
    cmd.args(args);
    cmd.stdin(Stdio::null());
    cmd.output()
}

fn run_as_target_user(
    target_user: &str,
    uid: u32,
    home: &str,
    program: &str,
    args: &[&str],
) -> std::io::Result<std::process::Output> {
    run_as_target_user_with_env(target_user, uid, home, &[], program, args)
}

fn check_aur_pending_as_user(target_user: &str, uid: u32, home: &str) -> usize {
    for helper in ["/usr/bin/yay", "/usr/bin/paru"] {
        if !Path::new(helper).is_file() {
            continue;
        }
        if let Ok(out) = run_as_target_user(target_user, uid, home, helper, &["-Qua"]) {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count();
        }
    }
    0
}

/// Extracts the reverse-dependency list from `LC_ALL=C pacman -Qi <pkg>` output.
/// Returns `None` when the `Required By` line is missing; `Some(vec![])` when `Required By : None`.
pub fn parse_pacman_qi_required_by(qi_stdout: &str) -> Option<Vec<&str>> {
    for line in qi_stdout.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == "Required By" {
                let val = v.trim();
                if val.is_empty() || val == "None" {
                    return Some(Vec::new());
                }
                return Some(val.split_whitespace().collect());
            }
        }
    }
    None
}

/// Parses `LC_ALL=C pacman -Qi <pkg>` output and returns `true` only when the
/// `Required By` line is present and equals `None` (no installed package depends on it).
pub fn parse_pacman_qi_is_unneeded(qi_stdout: &str) -> bool {
    matches!(parse_pacman_qi_required_by(qi_stdout), Some(deps) if deps.is_empty())
}

/// Returns `true` if `nemo` has either no dependents or only Nemo-only extension plugins.
pub fn parse_nemo_qi_retirable(qi_stdout: &str) -> bool {
    match parse_pacman_qi_required_by(qi_stdout) {
        Some(deps) => deps.iter().all(|d| NEMO_ONLY_PLUGINS.contains(d)),
        None => false,
    }
}

fn pacman_is_installed(pkg: &str) -> bool {
    Command::new("/usr/bin/pacman")
        .args(["-Qq", "--", pkg])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn pacman_qi_stdout(pkg: &str) -> Option<String> {
    let out = Command::new("/usr/bin/pacman")
        .args(["-Qi", "--", pkg])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn pacman_pkg_is_unneeded(pkg: &str) -> bool {
    if !pacman_is_installed(pkg) {
        return false;
    }
    let Some(stdout) = pacman_qi_stdout(pkg) else {
        return false;
    };
    if parse_pacman_qi_is_unneeded(&stdout) {
        return true;
    }
    if pkg == "nemo" && parse_nemo_qi_retirable(&stdout) {
        if let Some(deps) = parse_pacman_qi_required_by(&stdout) {
            return !deps.is_empty()
                && deps.iter().all(|d| {
                    pacman_qi_stdout(d)
                        .map(|s| parse_pacman_qi_is_unneeded(&s))
                        .unwrap_or(false)
                });
        }
    }
    false
}

fn run_user_health_probe(
    target_user: &str,
    uid: u32,
    home: &str,
    bin_rel: &str,
    flag: &str,
) -> bool {
    let bin = format!("{home}/dotfiles/scripts/{bin_rel}");
    if !Path::new(&bin).is_file() {
        return false;
    }
    run_as_target_user(
        target_user,
        uid,
        home,
        "/usr/bin/timeout",
        &["2", &bin, flag],
    )
    .map(|o| o.status.success())
    .unwrap_or(false)
}

/// Verifies the native Rust replacement for `pkg` strictly as the unprivileged `target_user`
/// (never executing `$HOME/dotfiles` binaries as root).
fn replacement_healthy_as_user(target_user: &str, uid: u32, home: &str, pkg: &str) -> bool {
    match pkg {
        "pavucontrol" => {
            let unit = PathBuf::from(home).join(".config/systemd/user/soberano-audiod.service");
            unit.is_file()
                && run_user_health_probe(target_user, uid, home, "soberano-audiod", "--help")
                && run_user_health_probe(target_user, uid, home, "soberano-audiod-rs", "--help")
        }
        "hyprlock" | "swaylock" | "swaylock-effects" => {
            run_user_health_probe(target_user, uid, home, "soberano-lock-rs", "--check")
        }
        "quickshell" => {
            let qs_running = Command::new("/usr/bin/pgrep")
                .args(["-x", "qs"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            !qs_running
                && run_user_health_probe(target_user, uid, home, "soberano-overview-rs", "--help")
        }
        "fuzzel" | "gnome-calculator" => {
            run_user_health_probe(target_user, uid, home, "soberano-launcher-rs", "--version")
        }
        "grim" | "slurp" | "swappy" | "hyprpicker" => {
            run_user_health_probe(target_user, uid, home, "soberano-shot-rs", "--version")
        }
        "hyprpolkitagent" => {
            let unit = PathBuf::from(home).join(".config/systemd/user/soberano-polkit.service");
            unit.is_file()
                && run_user_health_probe(target_user, uid, home, "soberano-polkitd", "--version")
                && run_user_health_probe(target_user, uid, home, "soberano-polkit-rs", "--version")
        }
        "wayle" | "wayle-bin" | "wayle-git" => {
            let unit = PathBuf::from(home).join(".config/systemd/user/soberano-bar.service");
            unit.is_file()
                && run_user_health_probe(target_user, uid, home, "soberano-bar-rs", "--check")
        }
        "nemo"
        | "nemo-fileroller"
        | "nemo-preview"
        | "nemo-share"
        | "nemo-seahorse"
        | "nemo-image-converter"
        | "nemo-terminal" => {
            let desktop =
                PathBuf::from(home).join(".local/share/applications/soberano-files.desktop");
            desktop.is_file()
                && run_user_health_probe(target_user, uid, home, "soberano-files-rs", "--version")
        }
        _ => false,
    }
}

fn ensure_soberano_files_runtime_deps_auto(home: &str) {
    if Path::new(PACMAN_LOCK).exists() {
        return;
    }
    let files_bin = PathBuf::from(home).join("dotfiles/scripts/soberano-files-rs");
    if !files_bin.is_file() {
        return;
    }

    let mut installed: Vec<&str> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for &pkg in SOBERANO_FILES_RUNTIME_DEPS {
        if pacman_is_installed(pkg) {
            installed.push(pkg);
        } else {
            missing.push(pkg);
        }
    }

    // Mark already-installed deps explicit FIRST so retiring `nemo` offline or online never drops them
    if !installed.is_empty() {
        let mut args = vec!["-D", "--asexplicit", "--noconfirm", "--"];
        args.extend(installed.iter().copied());
        let _ = Command::new("/usr/bin/pacman")
            .args(&args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output();
    }

    if !missing.is_empty() {
        append_auto_log(&format!(
            "files-deps: instalando backends nativos do Soberano Files: {}",
            missing.join(", ")
        ));
        let mut args = vec!["-S", "--needed", "--noconfirm", "--asexplicit", "--"];
        args.extend(missing.iter().copied());
        let _ = Command::new("/usr/bin/pacman")
            .args(&args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output();
    }
}

fn find_eligible_legacy_packages(target_user: &str, uid: u32, home: &str) -> Vec<&'static str> {
    let mut eligible = Vec::new();
    for &pkg in LEGACY_RETIRE_CANDIDATES {
        if pacman_pkg_is_unneeded(pkg) && replacement_healthy_as_user(target_user, uid, home, pkg) {
            eligible.push(pkg);
        }
    }
    eligible
}

fn retire_legacy_packages_auto(target_user: &str, uid: u32, home: &str) -> Vec<String> {
    if Path::new(PACMAN_LOCK).exists() {
        return Vec::new();
    }
    let eligible = find_eligible_legacy_packages(target_user, uid, home);
    if eligible.is_empty() {
        return Vec::new();
    }

    append_auto_log(&format!(
        "legacy: aposentando pacote(s) substituído(s): {}",
        eligible.join(", ")
    ));

    if eligible.contains(&"hyprpolkitagent") {
        let _ = run_as_target_user(
            target_user,
            uid,
            home,
            "/usr/bin/systemctl",
            &["--user", "disable", "--now", "hyprpolkitagent.service"],
        );
    }
    if eligible.contains(&"nemo") {
        ensure_soberano_files_runtime_deps_auto(home);
        let _ = run_as_target_user(target_user, uid, home, "/usr/bin/pkill", &["-x", "nemo"]);
    }

    let mut args = vec!["-Rns", "--noconfirm", "--"];
    args.extend(eligible.iter().copied());
    let batch_ok = match Command::new("/usr/bin/pacman")
        .args(&args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) => {
            for line in String::from_utf8_lossy(&out.stdout)
                .lines()
                .chain(String::from_utf8_lossy(&out.stderr).lines())
                .take(40)
            {
                if !line.trim().is_empty() {
                    append_auto_log(&format!("legacy-pacman: {line}"));
                }
            }
            out.status.success()
        }
        Err(e) => {
            append_auto_log(&format!("legacy-pacman erro: {e}"));
            false
        }
    };

    if !batch_ok {
        for &pkg in &eligible {
            if !pacman_is_installed(pkg) {
                continue;
            }
            if let Ok(out) = Command::new("/usr/bin/pacman")
                .args(["-Rns", "--noconfirm", "--", pkg])
                .env_clear()
                .env("PATH", "/usr/sbin:/usr/bin")
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .output()
            {
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    append_auto_log(&format!("legacy-pacman fallback ({pkg}): {err}"));
                }
            }
        }
    }

    let mut removed = Vec::new();
    for &pkg in &eligible {
        if !pacman_is_installed(pkg) {
            removed.push(pkg.to_string());
        }
    }

    if removed.iter().any(|p| p == "quickshell") {
        let _ = run_as_target_user(
            target_user,
            uid,
            home,
            "/usr/bin/touch",
            &[
                &format!("{home}/.cache/soberano-quickshell-offered"),
                &format!("{home}/.cache/soberano-quickshell-hinted"),
            ],
        );
    }

    removed
}

/// Strictly validates Arch package names emitted by `pacman -Qdtq` (rejects empty lines,
/// whitespace, or option-like strings starting with `-`) and preserves order without duplicates.
pub fn parse_pacman_qdtq_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let pkg = line.trim();
        if pkg.is_empty() || pkg.starts_with('-') {
            continue;
        }
        let valid = pkg.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-')
        });
        if valid && !out.iter().any(|existing| existing == pkg) {
            out.push(pkg.to_string());
        }
    }
    out
}

/// Queries strict orphans via `pacman -Qdtq` (single `-t` guarantees `optdepends` are preserved).
pub fn find_strict_orphans() -> Vec<String> {
    let Ok(out) = Command::new("/usr/bin/pacman")
        .arg("-Qdtq")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_pacman_qdtq_list(&String::from_utf8_lossy(&out.stdout))
}

/// Removes strict Arch orphan dependencies (`pacman -Qdtq`) in up to 5 bounded passes using
/// `pacman -Rns --noconfirm -- <pkgs>`, preserving every package referenced as `optdepends`.
fn clean_strict_orphans_auto() -> Vec<String> {
    if Path::new(PACMAN_LOCK).exists() {
        return Vec::new();
    }
    let mut total_removed = Vec::new();
    for pass in 1..=5 {
        let orphans = find_strict_orphans();
        if orphans.is_empty() {
            break;
        }
        append_auto_log(&format!(
            "orphans (pass {pass}): removendo {} pacote(s) órfão(s) estrito(s): {}",
            orphans.len(),
            orphans.join(", ")
        ));
        let mut args: Vec<&str> = vec!["-Rns", "--noconfirm", "--"];
        for pkg in &orphans {
            args.push(pkg.as_str());
        }
        match Command::new("/usr/bin/pacman")
            .args(&args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
        {
            Ok(out) => {
                for line in String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .chain(String::from_utf8_lossy(&out.stderr).lines())
                    .take(40)
                {
                    if !line.trim().is_empty() {
                        append_auto_log(&format!("orphans-pacman: {line}"));
                    }
                }
                if !out.status.success() {
                    break;
                }
            }
            Err(e) => {
                append_auto_log(&format!("orphans-pacman erro: {e}"));
                break;
            }
        }
        let mut pass_removed = 0usize;
        for pkg in &orphans {
            if !pacman_is_installed(pkg) {
                if !total_removed.iter().any(|x| x == pkg) {
                    total_removed.push(pkg.clone());
                }
                pass_removed += 1;
            }
        }
        if pass_removed == 0 {
            break;
        }
    }
    total_removed
}

/// Checks whether `~/.local/state/soberano/native-build.stamp` already matches the current
/// CPU arch, `rustc --version`, and git commit (or pre-pull HEAD after selective rebuild).
pub fn native_stamp_is_valid(
    stamp_raw: &str,
    cur_head: &str,
    pre_head: &str,
    cur_cpu: &str,
    cur_rustc: &str,
) -> bool {
    if cur_head.is_empty() || cur_head == "unknown" || cur_rustc.is_empty() || cur_rustc == "unknown" {
        return false;
    }
    let mut st_commit = "";
    let mut st_cpu = "";
    let mut st_rustc = "";
    for line in stamp_raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let val = v.trim();
            match k.trim() {
                "COMMIT" => st_commit = val,
                "CPU_ARCH" => st_cpu = val,
                "RUSTC" => st_rustc = val,
                _ => {}
            }
        }
    }
    if st_commit.is_empty() || st_cpu.is_empty() || st_rustc.is_empty() {
        return false;
    }
    if !cur_cpu.is_empty() && st_cpu != cur_cpu {
        return false;
    }
    if st_rustc != cur_rustc {
        return false;
    }
    st_commit == cur_head || (!pre_head.is_empty() && st_commit == pre_head)
}

fn sync_native_rust_suite_as_user(
    target_user: &str,
    uid: u32,
    home: &str,
    pre_head: &str,
) {
    let build_sh = format!("{home}/dotfiles/tools/build.sh");
    if !Path::new(&build_sh).is_file() {
        return;
    }
    let cur_head = run_as_target_user(
        target_user,
        uid,
        home,
        "/usr/bin/git",
        &["-C", &format!("{home}/dotfiles"), "rev-parse", "HEAD"],
    )
    .ok()
    .filter(|o| o.status.success())
    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    .unwrap_or_else(|| "unknown".to_string());

    let cur_rustc = run_as_target_user(target_user, uid, home, "/usr/bin/rustc", &["--version"])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let cur_cpu = fs::read_to_string(PathBuf::from(home).join(".config/soberano/system.conf"))
        .ok()
        .and_then(|raw| {
            raw.lines().find_map(|l| {
                let (k, v) = l.trim().split_once('=')?;
                if k.trim() == "CPU_ARCH" {
                    let clean = v.trim().trim_matches('"').trim_matches('\'');
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
                None
            })
        })
        .unwrap_or_default();

    let stamp_path = PathBuf::from(home).join(".local/state/soberano/native-build.stamp");
    let stamp_raw = fs::read_to_string(&stamp_path).unwrap_or_default();
    let stamp_ok = native_stamp_is_valid(&stamp_raw, &cur_head, pre_head, &cur_cpu, &cur_rustc);

    let mode_flag = if stamp_ok { "--if-stale" } else { "--force" };
    append_auto_log(&format!(
        "rust-native: executando build.sh {mode_flag} --clean --no-sudo como {target_user} (stamp_ok={stamp_ok})"
    ));

    match run_as_target_user(
        target_user,
        uid,
        home,
        "/usr/bin/bash",
        &[&build_sh, mode_flag, "--clean", "--no-sudo"],
    ) {
        Ok(out) => {
            if !out.status.success() {
                append_auto_log(&format!(
                    "rust-native: build.sh retornou código {:?}",
                    out.status.code()
                ));
            } else if stamp_ok && cur_head != "unknown" && !pre_head.is_empty() && cur_head != pre_head {
                // Stamp matched pre_head and --if-stale succeeded; advance COMMIT to cur_head
                let cpu_for_stamp = if !cur_cpu.is_empty() {
                    cur_cpu.as_str()
                } else {
                    "native"
                };
                let _ = run_as_target_user(
                    target_user,
                    uid,
                    home,
                    "/usr/bin/bash",
                    &[
                        "-c",
                        "mkdir -p \"$1\" && printf 'COMMIT=%s\\nCPU_ARCH=%s\\nRUSTC=%s\\n' \"$2\" \"$3\" \"$4\" > \"$1/native-build.stamp\"",
                        "_",
                        &format!("{home}/.local/state/soberano"),
                        &cur_head,
                        cpu_for_stamp,
                        &cur_rustc,
                    ],
                );
            }
        }
        Err(e) => {
            append_auto_log(&format!("rust-native: falha ao executar build.sh: {e}"));
        }
    }
}

pub fn helper_run_auto(dry_run: bool) -> Result<(), String> {
    if !dry_run && !is_root() {
        return Err("--helper-run-auto exige root (disparado pelo soberano-sysup-auto.service).".to_string());
    }
    let raw_conf = fs::read_to_string(ROOT_CONF_PATH)
        .map_err(|_| "Modo autônomo não está configurado em /etc/soberano/sysup-auto.conf.".to_string())?;
    let cfg = parse_root_conf(&raw_conf)
        .ok_or_else(|| "Configuração inválida em /etc/soberano/sysup-auto.conf.".to_string())?;
    let (uid, home) = resolve_target_user_info(&cfg.target_user)?;

    let _lock = if dry_run {
        None
    } else {
        Some(acquire_sysup_lock()?)
    };

    // Guard 1: Battery discharging
    let on_battery = cfg.defer_on_battery && detect_discharging_battery_in(Path::new("/sys/class/power_supply"));
    // Guard 2: Gaming / Fullscreen
    let gaming_reason = if cfg.defer_on_gaming {
        detect_gaming_or_fullscreen(uid)
    } else {
        None
    };
    // Guard 3: Network default route
    let has_net = fs::read_to_string("/proc/net/route")
        .map(|s| parse_proc_net_route_has_default(&s))
        .unwrap_or(true);
    // Guard 4: Pacman lock
    let pacman_busy = Path::new(PACMAN_LOCK).exists();

    if dry_run {
        let legacy_preview = if is_root() {
            find_eligible_legacy_packages(&cfg.target_user, uid, &home)
                .into_iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let orphans_preview = find_strict_orphans();
        println!("Soberano Autonomous Run (DRY-RUN)");
        println!("  target_user : {} (uid={}, home={})", cfg.target_user, uid, home);
        println!("  profile     : mode={} scope={} schedule={} time={}", cfg.mode.as_str(), cfg.scope.as_str(), cfg.schedule.as_str(), cfg.time);
        println!("  guard_batt  : {}", if on_battery { "DEFER (bateria descarregando)" } else { "OK" });
        println!("  guard_game  : {}", gaming_reason.map(|r| format!("DEFER ({r})")).unwrap_or_else(|| "OK".to_string()));
        println!("  guard_net   : {}", if has_net { "OK" } else { "DEFER (offline)" });
        println!("  guard_lock  : {}", if pacman_busy { "DEFER (/var/lib/pacman/db.lck)" } else { "OK" });
        println!("  legacy_rm   : {}", if legacy_preview.is_empty() { "nenhum".to_string() } else { legacy_preview.join(", ") });
        println!("  orphans_rm  : {}", if orphans_preview.is_empty() { "nenhum".to_string() } else { orphans_preview.join(", ") });
        return Ok(());
    }

    if on_battery {
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "deferred_battery".to_string(),
            summary: "Adiado: equipamento na bateria (aguardando tomada)".to_string(),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&info.summary);
        write_last_run_state(&info);
        return Ok(());
    }
    if let Some(reason) = gaming_reason {
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "deferred_gaming".to_string(),
            summary: format!("Adiado: {reason}"),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&info.summary);
        write_last_run_state(&info);
        return Ok(());
    }
    if !has_net {
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "deferred_offline".to_string(),
            summary: "Adiado: sem conectividade de rede".to_string(),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&info.summary);
        write_last_run_state(&info);
        return Ok(());
    }
    if pacman_busy {
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "deferred_lock".to_string(),
            summary: "Adiado: banco do pacman ocupado (/var/lib/pacman/db.lck)".to_string(),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&info.summary);
        write_last_run_state(&info);
        return Ok(());
    }
    if let Err(disk_msg) = check_disk_space_preflight() {
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "deferred_disk".to_string(),
            summary: format!("Adiado: {disk_msg}"),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&info.summary);
        write_last_run_state(&info);
        notify_target_user(
            &cfg.target_user,
            uid,
            "critical",
            "Soberano Autônomo: pouco espaço em disco",
            &disk_msg,
        );
        return Ok(());
    }

    append_auto_log(&format!(
        "=== Iniciando ciclo autônomo (user={} mode={} scope={}) ===",
        cfg.target_user,
        cfg.mode.as_str(),
        cfg.scope.as_str()
    ));

    // Step 1: Signed official repo upgrade as root (zero user files, never --overwrite)
    let before_q = snapshot_pacman_q();
    let pac_out = Command::new("/usr/bin/pacman")
        .args(["-Syu", "--noconfirm"])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Falha ao executar /usr/bin/pacman: {e}"))?;

    let pac_stdout = String::from_utf8_lossy(&pac_out.stdout);
    let pac_stderr = String::from_utf8_lossy(&pac_out.stderr);
    for line in pac_stdout.lines().chain(pac_stderr.lines()).take(120) {
        if !line.trim().is_empty() {
            append_auto_log(&format!("pacman: {line}"));
        }
    }

    if !pac_out.status.success() {
        let last_err = pac_stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .or_else(|| pac_stdout.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("erro ao executar pacman -Syu");
        let summary = format!("Falha no pacman -Syu: {last_err}");
        let info = LastRunInfo {
            epoch: now_epoch(),
            status: "error".to_string(),
            summary: summary.clone(),
            reboot_recommended: false,
            official_updated: 0,
            aur_pending: 0,
            legacy_removed: Vec::new(),
            orphans_removed: Vec::new(),
        };
        append_auto_log(&format!("ERRO: {summary}"));
        write_last_run_state(&info);
        notify_target_user(
            &cfg.target_user,
            uid,
            "critical",
            "Soberano Autônomo: intervenção necessária",
            &format!("{last_err}\nAbra o Soberano Update para ver o log e atualizar manualmente."),
        );
        return Err(summary);
    }

    let after_q = snapshot_pacman_q();
    let (official_updated, reboot_pkgs) = diff_pacman_snapshots(&before_q, &after_q);
    let reboot_recommended = !reboot_pkgs.is_empty();

    // Step 2: Soberano dotfiles + native Rust rebuild as unprivileged TARGET_USER
    let update_sh = format!("{home}/dotfiles/scripts/soberano-update.sh");
    let pre_head = run_as_target_user(
        &cfg.target_user,
        uid,
        &home,
        "/usr/bin/git",
        &["-C", &format!("{home}/dotfiles"), "rev-parse", "HEAD"],
    )
    .ok()
    .filter(|o| o.status.success())
    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    .unwrap_or_default();

    let mut dot_ok = true;
    if Path::new(&update_sh).is_file() {
        let mode_override = cfg.mode.build_mode_str();
        match run_as_target_user_with_env(
            &cfg.target_user,
            uid,
            &home,
            &[
                ("SOBERANO_BUILD_MODE_OVERRIDE", mode_override),
                ("SOBERANO_SKIP_LEGACY_PROMPT", "1"),
            ],
            "/usr/bin/bash",
            &[&update_sh, "--background"],
        ) {
            Ok(out) => {
                if !out.status.success() {
                    dot_ok = false;
                    append_auto_log(&format!(
                        "soberano-update.sh retornou código {:?}",
                        out.status.code()
                    ));
                }
            }
            Err(e) => {
                dot_ok = false;
                append_auto_log(&format!("Falha ao rodar soberano-update.sh: {e}"));
            }
        }
    }

    // Step 2.2: Ensure native Rust suite obeys native-build.stamp in Partial/Source modes
    // (compiles once if switching from Fast or after rustc upgrade; skips in <0.5s when current)
    if cfg.mode != UpdateMode::Fast {
        sync_native_rust_suite_as_user(&cfg.target_user, uid, &home, &pre_head);
    }

    // Step 2.4: Ensure lightweight runtime backends for soberano-files-rs are marked explicit
    ensure_soberano_files_runtime_deps_auto(&home);

    // Step 2.5: Safely retire legacy desktop packages replaced by Soberano's native Rust suite
    // (strict root-owned whitelist, Required By: None, unprivileged replacement health check)
    let legacy_removed = retire_legacy_packages_auto(&cfg.target_user, uid, &home);

    // Step 2.6: Safely clean strict Arch orphan dependencies (`pacman -Qdtq`, optdepends preserved)
    let orphans_removed = clean_strict_orphans_auto();

    // Step 3: Read-only AUR check + critical .pacnew audit
    let aur_pending = check_aur_pending_as_user(&cfg.target_user, uid, &home);
    let pacnew_files = find_critical_pacnew_files();
    if !pacnew_files.is_empty() {
        append_auto_log(&format!(
            "aviso: .pacnew crítico(s): {}",
            pacnew_files.join(", ")
        ));
    }

    let mut parts = Vec::new();
    if official_updated > 0 {
        parts.push(format!("{official_updated} pacote(s) oficial(is) atualizado(s)"));
    } else {
        parts.push("sistema oficial em dia".to_string());
    }
    if dot_ok {
        parts.push("Soberano sincronizado".to_string());
    } else {
        parts.push("aviso ao sincronizar Soberano".to_string());
    }
    if !legacy_removed.is_empty() {
        parts.push(format!(
            "legados aposentados ({})",
            legacy_removed.join(", ")
        ));
    }
    if !orphans_removed.is_empty() {
        parts.push(format!(
            "órfãos limpos ({})",
            orphans_removed.join(", ")
        ));
    }
    if aur_pending > 0 {
        parts.push(format!("{aur_pending} AUR aguardando revisão"));
    }
    if !pacnew_files.is_empty() {
        parts.push(format!("{} .pacnew crítico(s)", pacnew_files.len()));
    }
    if reboot_recommended {
        parts.push(format!("reinício recomendado ({})", reboot_pkgs.join(", ")));
    }
    let summary = parts.join(" • ");
    let info = LastRunInfo {
        epoch: now_epoch(),
        status: "ok".to_string(),
        summary: summary.clone(),
        reboot_recommended,
        official_updated,
        aur_pending,
        legacy_removed: legacy_removed.clone(),
        orphans_removed: orphans_removed.clone(),
    };
    append_auto_log(&format!("OK: {summary}"));
    write_last_run_state(&info);

    // Notify only when something meaningful happened (zero spam on quiet runs)
    if official_updated > 0
        || reboot_recommended
        || aur_pending > 0
        || !pacnew_files.is_empty()
        || !legacy_removed.is_empty()
        || !orphans_removed.is_empty()
    {
        let title = if reboot_recommended {
            "Soberano Autônomo: atualizado (reinicie quando puder)"
        } else {
            "Soberano Autônomo: atualização concluída"
        };
        notify_target_user(&cfg.target_user, uid, "normal", title, &summary);
    }
    Ok(())
}

/// Verifies sudoers authorization without ever prompting for a password.
/// Note: `/etc/sudoers.d` is `0750 root:root` on Arch, so unprivileged `Path::is_file()`
/// always fails with `EACCES`. For non-root callers we query `sudo -n -l` directly.
fn check_sudoers_authorized() -> bool {
    if is_root() {
        return Path::new(SUDOERS_PATH).is_file();
    }
    if !Path::new(HELPER_BIN).is_file() {
        return false;
    }
    Command::new("/usr/bin/sudo")
        .args(["-n", "-l", HELPER_BIN, "--helper-sync-schedule"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn probe_auto_status() -> AutoStatus {
    let helper_installed = Path::new(HELPER_BIN).is_file();
    let sudoers_present = check_sudoers_authorized();
    let config = fs::read_to_string(ROOT_CONF_PATH)
        .ok()
        .and_then(|s| parse_root_conf(&s));
    let last_run = fs::read_to_string(LAST_RUN_PATH)
        .ok()
        .and_then(|s| parse_last_run(&s));

    let timer_enabled = Command::new("/usr/bin/systemctl")
        .args(["is-enabled", "--quiet", "soberano-sysup-auto.timer"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let timer_active = Command::new("/usr/bin/systemctl")
        .args(["is-active", "--quiet", "soberano-sysup-auto.timer"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let service_running = Command::new("/usr/bin/systemctl")
        .args(["is-active", "--quiet", "soberano-sysup-auto.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    AutoStatus {
        helper_installed,
        sudoers_present,
        timer_enabled,
        timer_active,
        service_running,
        config,
        last_run,
    }
}

pub fn sync_system_timer_non_interactive() -> Result<(), String> {
    if !Path::new(HELPER_BIN).is_file() {
        return Ok(());
    }
    let out = Command::new("/usr/bin/sudo")
        .args(["-n", HELPER_BIN, "--helper-sync-schedule"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Falha ao chamar sudo -n: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Falha ao sincronizar timer autônomo de sistema.".to_string()
        } else {
            err
        });
    }
    Ok(())
}

pub fn trigger_auto_now_non_interactive() -> Result<(), String> {
    if !Path::new(HELPER_BIN).is_file() {
        return Err("Modo autônomo não está ativo.".to_string());
    }
    let out = Command::new("/usr/bin/sudo")
        .args(["-n", HELPER_BIN, "--helper-trigger-now"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Falha ao disparar modo autônomo: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Não foi possível iniciar soberano-sysup-auto.service sem senha.".to_string()
        } else {
            err
        });
    }
    Ok(())
}

pub fn print_auto_status() {
    let st = probe_auto_status();
    println!("Soberano Autonomous Update Status");
    println!(
        "  estado       : {}",
        if st.is_fully_active() {
            "ATIVO"
        } else {
            "DESATIVADO (padrão sob demanda)"
        }
    );
    println!(
        "  helper root  : {} ({})",
        if st.helper_installed { "sim" } else { "não" },
        HELPER_BIN
    );
    println!(
        "  sudoers      : {} ({})",
        if st.sudoers_present { "sim" } else { "não" },
        SUDOERS_PATH
    );
    println!(
        "  timer system : enabled={} active={} running={}",
        st.timer_enabled, st.timer_active, st.service_running
    );
    if let Some(cfg) = &st.config {
        println!(
            "  config       : user={} mode={} scope={} schedule={} time={}",
            cfg.target_user,
            cfg.mode.as_str(),
            cfg.scope.as_str(),
            cfg.schedule.as_str(),
            cfg.time
        );
    }
    if let Some(lr) = &st.last_run {
        println!(
            "  última exec. : [{}] {} (oficiais={}, aur={}, legados={}, órfãos={}, reboot={})",
            lr.status,
            lr.summary,
            lr.official_updated,
            lr.aur_pending,
            if lr.legacy_removed.is_empty() {
                "0".to_string()
            } else {
                lr.legacy_removed.join(",")
            },
            if lr.orphans_removed.is_empty() {
                "0".to_string()
            } else {
                lr.orphans_removed.join(",")
            },
            lr.reboot_recommended
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudoers_has_zero_wildcards_and_only_literal_helper_actions() {
        let s = build_sudoers_content();
        assert!(!s.contains('*'), "sudoers must never contain wildcards");
        assert!(s.contains("/usr/local/libexec/soberano-sysup-helper --helper-pacman-syu"));
        assert!(s.contains("/usr/local/libexec/soberano-sysup-helper --helper-trigger-now"));
        assert!(s.contains("/usr/local/libexec/soberano-sysup-helper --helper-sync-schedule"));
        assert!(!s.contains("ALL=(ALL)"));
        assert!(!s.contains("--uninstall"));
        assert!(!s.contains("pacman -U"));
    }

    #[test]
    fn validate_username_rejects_root_and_injection() {
        assert_eq!(validate_username("viniciusphdu").unwrap(), "viniciusphdu");
        assert_eq!(validate_username("soberano_1-a").unwrap(), "soberano_1-a");
        assert!(validate_username("root").is_err());
        assert!(validate_username("").is_err());
        assert!(validate_username("user;rm -rf /").is_err());
        assert!(validate_username("../etc").is_err());
        assert!(validate_username("Admin").is_err());
    }

    #[test]
    fn parse_passwd_requires_non_system_uid() {
        let sample = "root:x:0:0:root:/root:/bin/bash\n\
                      nobody:x:65534:65534:Nobody:/:/usr/bin/nologin\n\
                      soberano:x:1000:1000:Soberano:/home/soberano:/usr/bin/fish\n\
                      daemon:x:2:2:daemon:/sbin:/usr/bin/nologin\n";
        assert_eq!(
            parse_passwd_user(sample, "soberano"),
            Some((1000, "/home/soberano".to_string()))
        );
        assert_eq!(parse_passwd_user(sample, "root"), None);
        assert_eq!(parse_passwd_user(sample, "daemon"), None);
        assert_eq!(parse_passwd_user(sample, "missing"), None);
    }

    #[test]
    fn root_conf_and_last_run_roundtrip() {
        let cfg = AutoConfig {
            target_user: "soberano".to_string(),
            mode: UpdateMode::Source,
            scope: RebuildScope::All,
            schedule: AutoSchedule::Daily,
            time: "03:45".to_string(),
            defer_on_gaming: true,
            defer_on_battery: true,
        };
        let rendered = render_root_conf(&cfg);
        assert_eq!(parse_root_conf(&rendered), Some(cfg));

        let lr = LastRunInfo {
            epoch: 1797865200,
            status: "ok".to_string(),
            summary: "4 pacotes atualizados".to_string(),
            reboot_recommended: true,
            official_updated: 4,
            aur_pending: 2,
            legacy_removed: vec!["fuzzel".to_string(), "hyprpolkitagent".to_string()],
            orphans_removed: vec!["libfoo".to_string(), "bar-base".to_string()],
        };
        let lr_str = render_last_run(&lr);
        assert_eq!(parse_last_run(&lr_str), Some(lr));

        // Backward compatibility with older last-run.env files without LEGACY_REMOVED / ORPHANS_REMOVED
        let legacy_env = "LAST_RUN_EPOCH=\"1797865200\"\nLAST_RUN_STATUS=\"ok\"\nLAST_RUN_SUMMARY=\"em dia\"\nREBOOT_RECOMMENDED=\"false\"\nOFFICIAL_UPDATED=\"0\"\nAUR_PENDING=\"0\"\n";
        let parsed_old = parse_last_run(legacy_env).unwrap();
        assert!(parsed_old.legacy_removed.is_empty());
        assert!(parsed_old.orphans_removed.is_empty());
    }

    #[test]
    fn strict_orphan_parser_sanitizes_and_deduplicates() {
        let raw = "libfoo\n  bar_1+2@3  \n\n--dangerous-flag\nlibfoo\nInvalidUpper\nfoo;rm\nzlib-ng\n";
        assert_eq!(
            parse_pacman_qdtq_list(raw),
            vec![
                "libfoo".to_string(),
                "bar_1+2@3".to_string(),
                "zlib-ng".to_string(),
            ]
        );
        assert!(parse_pacman_qdtq_list("").is_empty());
    }

    #[test]
    fn native_stamp_validation_detects_cpu_rustc_and_commit_changes() {
        let stamp = "COMMIT=abc1234\nCPU_ARCH=znver4\nRUSTC=rustc 1.86.0\n";
        assert!(native_stamp_is_valid(stamp, "abc1234", "abc1234", "znver4", "rustc 1.86.0"));
        assert!(native_stamp_is_valid(stamp, "def5678", "abc1234", "znver4", "rustc 1.86.0"));
        assert!(!native_stamp_is_valid(stamp, "def5678", "9999999", "znver4", "rustc 1.86.0"));
        assert!(!native_stamp_is_valid(stamp, "abc1234", "abc1234", "znver3", "rustc 1.86.0"));
        assert!(!native_stamp_is_valid(stamp, "abc1234", "abc1234", "znver4", "rustc 1.87.0"));
        assert!(!native_stamp_is_valid("", "abc1234", "abc1234", "znver4", "rustc 1.86.0"));
    }

    #[test]
    fn pacman_qi_unneeded_and_legacy_whitelist_invariants() {
        let qi_none = "Name            : fuzzel\nVersion         : 1.11.1-1\nRequired By     : None\nOptional For    : None\n";
        let qi_needed = "Name            : slurp\nRequired By     : grimblast-git\nOptional For    : None\n";
        let qi_missing = "Name            : broken\nVersion         : 1.0\n";
        assert!(parse_pacman_qi_is_unneeded(qi_none));
        assert!(!parse_pacman_qi_is_unneeded(qi_needed));
        assert!(!parse_pacman_qi_is_unneeded(qi_missing));

        assert_eq!(LEGACY_RETIRE_CANDIDATES.len(), 22);
        for required_legacy in [
            "pavucontrol",
            "hyprlock",
            "swaylock",
            "swaylock-effects",
            "quickshell",
            "fuzzel",
            "gnome-calculator",
            "grim",
            "slurp",
            "swappy",
            "hyprpicker",
            "hyprpolkitagent",
            "wayle",
            "wayle-bin",
            "wayle-git",
            "nemo-fileroller",
            "nemo",
        ] {
            assert!(LEGACY_RETIRE_CANDIDATES.contains(&required_legacy));
        }
        assert!(parse_nemo_qi_retirable("Name : nemo\nRequired By : None\n"));
        assert!(parse_nemo_qi_retirable("Name : nemo\nRequired By : nemo-fileroller\n"));
        assert!(!parse_nemo_qi_retirable("Name : nemo\nRequired By : cinnamon nemo-fileroller\n"));
        // Must never touch display managers or core system packages autonomously
        for forbidden in ["sddm", "gdm", "lightdm", "ly", "greetd", "tuigreet", "hyprland", "kitty", "pacman"] {
            assert!(!LEGACY_RETIRE_CANDIDATES.contains(&forbidden));
        }
    }

    #[test]
    fn battery_guard_respects_mains_online() {
        let base = std::env::temp_dir().join(format!("soberano-batt-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("BAT0")).unwrap();
        fs::create_dir_all(base.join("AC")).unwrap();
        fs::write(base.join("BAT0/type"), "Battery\n").unwrap();
        fs::write(base.join("BAT0/status"), "Discharging\n").unwrap();
        fs::write(base.join("AC/type"), "Mains\n").unwrap();
        fs::write(base.join("AC/online"), "0\n").unwrap();
        assert!(detect_discharging_battery_in(&base));

        fs::write(base.join("AC/online"), "1\n").unwrap();
        assert!(!detect_discharging_battery_in(&base));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn route_and_fullscreen_and_pacman_diff_parsers() {
        let route_up = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                        eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\n";
        let route_down = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                          lo\t0000007F\t00000000\t0001\t0\t0\t0\t000000FF\n";
        assert!(parse_proc_net_route_has_default(route_up));
        assert!(!parse_proc_net_route_has_default(route_down));

        assert!(parse_hypr_activewindow_fullscreen("{\n  \"fullscreen\": 2,\n}\n"));
        assert!(!parse_hypr_activewindow_fullscreen("{\n  \"fullscreen\": 0,\n}\n"));

        let before = "glibc 2.41-1\nlinux-cachyos 7.3.8-1\nlinux-cachyos-headers 7.3.8-1\nmesa 25.1-1\n";
        let after = "glibc 2.41-1\nlinux-cachyos 7.3.9-1\nlinux-cachyos-headers 7.3.9-1\nmesa 25.2-1\nnvidia-open-dkms 620.85-1\n";
        let (cnt, reboot) = diff_pacman_snapshots(before, after);
        assert_eq!(cnt, 4);
        assert_eq!(
            reboot,
            vec!["linux-cachyos".to_string(), "nvidia-open-dkms".to_string()]
        );
    }

    #[test]
    fn disk_space_preflight_parses_df_and_enforces_boot_and_root_floors() {
        let sample = "Filesystem 1048576-blocks Used Available Capacity Mounted on\n/dev/nvme0n1p1 1000 850 120 88% /boot\n";
        assert_eq!(parse_df_avail_mb(sample), Some(("/dev/nvme0n1p1".to_string(), 120)));
        assert!(validate_disk_space_thresholds(4096, Some(300)).is_ok());
        assert!(validate_disk_space_thresholds(4096, None).is_ok());
        assert!(validate_disk_space_thresholds(1024, Some(300)).is_err());
        assert!(validate_disk_space_thresholds(4096, Some(80)).is_err());
    }

    #[test]
    fn critical_pacnew_filter_matches_only_high_risk_configs() {
        assert!(is_critical_pacnew_path("/etc/pam.d/system-auth.pacnew"));
        assert!(is_critical_pacnew_path("/etc/greetd/config.toml.pacnew"));
        assert!(is_critical_pacnew_path("/etc/mkinitcpio.conf.pacnew"));
        assert!(is_critical_pacnew_path("/etc/pacman.conf.pacnew"));
        assert!(!is_critical_pacnew_path("/etc/locale.gen.pacnew"));
        assert!(!is_critical_pacnew_path("/etc/pacman.conf"));
    }
}
