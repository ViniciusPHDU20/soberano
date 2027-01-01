use crate::model::*;
use serde::Deserialize;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const EFI_GLOBAL_GUID: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// Runs a complete non-privileged inspection of hardware, EAC Linux v2 readiness,
/// disks, monitors, companion binaries, and any existing sandbox installation.
pub fn probe_host() -> HostProbe {
    let admin_uid = unsafe { libc::geteuid() };
    let admin_user = detect_admin_user(admin_uid);
    let admin_home = env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("/home/{admin_user}"));

    let (distro_name, distro_id) = read_os_release();
    let kernel_release = read_kernel_release();
    let running_eac_kernel = kernel_release.ends_with("-cachyos-eac");
    let (hyprland_version, hyprland_version_str) = detect_hyprland_version();
    let (gpu_vendor, gpu_driver) = detect_primary_gpu();
    let kb_layout = detect_kb_layout();
    let monitors = detect_monitors();
    let mounts = detect_mounts();
    let has_eac_setup = command_exists("eac-setup") || Path::new("/usr/bin/eac-setup").is_file();
    let has_eac_status = command_exists("eac-status") || Path::new("/usr/bin/eac-status").is_file();
    let eac_checks = build_eac_preflight(
        &kernel_release,
        running_eac_kernel,
        has_eac_setup,
        has_eac_status,
        gpu_vendor,
    );
    let companions = detect_companions(&admin_home);
    let existing_sandbox = detect_existing_sandbox(&admin_user, &mounts);

    HostProbe {
        admin_user,
        admin_uid,
        admin_home,
        distro_name,
        distro_id,
        kernel_release,
        running_eac_kernel,
        hyprland_version,
        hyprland_version_str,
        gpu_vendor,
        gpu_driver,
        kb_layout,
        monitors,
        mounts,
        has_eac_setup,
        has_eac_status,
        eac_checks,
        companions,
        existing_sandbox,
    }
}

/// Builds a sane default `SandboxConfig` from a live `HostProbe`.
pub fn default_config_from_probe(probe: &HostProbe) -> SandboxConfig {
    let mut sandbox_user = "epicbox".to_string();
    let mut sandbox_parent = "/var/lib/soberano-eac".to_string();
    let mut appimage_source = String::new();

    if let Some(ref existing) = probe.existing_sandbox {
        sandbox_user = existing.sandbox_user.clone();
        if let Some(parent) = Path::new(&existing.sandbox_home).parent() {
            sandbox_parent = parent.to_string_lossy().to_string();
        }
    } else if let Some(dedicated) = probe
        .mounts
        .iter()
        .find(|m| m.is_linux_native && !m.is_system_root)
    {
        sandbox_parent = dedicated.mountpoint.clone();
    }

    // Look for an EpicGamesLauncher AppImage in ~/Downloads only if none is installed yet
    let already_installed = probe
        .existing_sandbox
        .as_ref()
        .map(|s| s.has_appimage)
        .unwrap_or(false);
    if !already_installed {
        if let Some(found) = find_appimage_in_downloads(&probe.admin_home) {
            appimage_source = found;
        }
    }

    let mut protected_targets = Vec::new();
    let mut seen = HashSet::new();
    for m in &probe.mounts {
        if m.is_system_root {
            continue;
        }
        if m.mountpoint == sandbox_parent {
            // Protect sibling SteamLibrary inside dedicated sandbox disk if present
            let steam_lib = format!("{}/SteamLibrary", m.mountpoint.trim_end_matches('/'));
            if Path::new(&steam_lib).is_dir() && seen.insert(steam_lib.clone()) {
                protected_targets.push(ProtectedTarget {
                    path: steam_lib,
                    fstype: m.fstype.clone(),
                    lock_ntfs_fstab: false,
                });
            }
            continue;
        }
        if seen.insert(m.mountpoint.clone()) {
            protected_targets.push(ProtectedTarget {
                path: m.mountpoint.clone(),
                fstype: m.fstype.clone(),
                lock_ntfs_fstab: m.is_ntfs,
            });
        }
    }

    let primary_mon = probe
        .monitors
        .iter()
        .find(|m| m.focused)
        .or_else(|| probe.monitors.first());

    let (monitor_name, monitor_mode, monitor_scale) = match primary_mon {
        Some(m) => (m.name.clone(), m.mode_string(), m.scale_string()),
        None => (
            String::new(),
            "preferred".to_string(),
            "1".to_string(),
        ),
    };

    let soberano_scripts_dir = probe
        .companions
        .soberano_polkit_dir
        .clone()
        .or_else(|| probe.companions.soberano_audio_dir.clone())
        .unwrap_or_else(|| format!("{}/dotfiles/scripts", probe.admin_home));

    SandboxConfig {
        admin_user: probe.admin_user.clone(),
        sandbox_user,
        sandbox_parent,
        appimage_source,
        protected_targets,
        gpu_vendor: probe.gpu_vendor,
        monitor_name,
        monitor_mode,
        monitor_scale,
        allow_tearing: true,
        enable_vrr: false,
        kb_layout: probe.kb_layout.clone(),
        hyprland_dialect: HyprlandDialect::Auto,
        // Opt-in only: sandbox user has zero sudo/wheel privileges, so gamemoded's
        // privileged cpugovctl/procsysctl pkexec hooks fail on every Wine helper.
        enable_gamemode: false,
        enable_mangohud: false,
        enable_audio_manager: probe.companions.soberano_audio_dir.is_some()
            || probe.companions.system_audio_app.is_some(),
        enable_discord: probe.companions.discord_bin.is_some(),
        enable_polkit_agent: probe.companions.soberano_polkit_dir.is_some()
            || probe.companions.system_polkit_agent.is_some(),
        soberano_scripts_dir,
    }
}

fn detect_admin_user(uid: u32) -> String {
    if let Ok(u) = env::var("SUDO_USER") {
        if !u.is_empty() && u != "root" {
            return u;
        }
    }
    if let Ok(u) = env::var("USER") {
        if !u.is_empty() && u != "root" {
            return u;
        }
    }
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 3 && parts[2].parse::<u32>().ok() == Some(uid) {
                return parts[0].to_string();
            }
        }
    }
    "user".to_string()
}

fn read_os_release() -> (String, String) {
    let raw = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let mut name = "Linux".to_string();
    let mut id = "linux".to_string();
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            name = v.trim_matches('"').to_string();
        } else if let Some(v) = line.strip_prefix("ID=") {
            id = v.trim_matches('"').to_string();
        }
    }
    (name, id)
}

fn read_kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn parse_hyprland_version(raw: &str) -> Option<(u32, u32)> {
    for token in raw.split_whitespace() {
        let trimmed = token.trim_start_matches('v').trim_end_matches([',', '.']);
        let mut parts = trimmed.split('.');
        if let (Some(maj_s), Some(min_s)) = (parts.next(), parts.next()) {
            if let (Ok(maj), Ok(min)) = (maj_s.parse::<u32>(), min_s.parse::<u32>()) {
                return Some((maj, min));
            }
        }
    }
    None
}

fn detect_hyprland_version() -> (Option<(u32, u32)>, String) {
    let out = Command::new("Hyprland").arg("--version").output();
    if let Ok(out) = out {
        let txt = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = txt.lines().next() {
            let ver = parse_hyprland_version(first);
            let short = match ver {
                Some((maj, min)) => format!("Hyprland {maj}.{min}"),
                None => first.chars().take(32).collect(),
            };
            return (ver, short);
        }
    }
    (None, "Não detectado".to_string())
}

fn detect_primary_gpu() -> (GpuVendor, String) {
    let mut best: Option<(u8, GpuVendor, String)> = None;
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return (GpuVendor::Unknown, "unknown".to_string());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let class = fs::read_to_string(p.join("class"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !class.starts_with("0x0300") && !class.starts_with("0x0302") {
            continue;
        }
        let vendor_hex = fs::read_to_string(p.join("vendor")).unwrap_or_default();
        let vendor = GpuVendor::from_pci_vendor(&vendor_hex);
        let driver = fs::read_link(p.join("driver"))
            .ok()
            .and_then(|l| l.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| "none".to_string());
        // Prefer discrete GPUs (NVIDIA / AMD) over integrated Intel if dual-GPU
        let priority = match vendor {
            GpuVendor::Nvidia => 3,
            GpuVendor::Amd => 2,
            GpuVendor::Intel => 1,
            GpuVendor::Unknown => 0,
        };
        if best.as_ref().map(|b| priority > b.0).unwrap_or(true) {
            best = Some((priority, vendor, driver));
        }
    }
    match best {
        Some((_, v, d)) => (v, d),
        None => (GpuVendor::Unknown, "none".to_string()),
    }
}

fn detect_kb_layout() -> String {
    if let Ok(out) = Command::new("localectl").arg("status").output() {
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            if let Some(v) = line.trim().strip_prefix("X11 Layout:") {
                let candidate = v.trim();
                if validate_kb_layout(candidate).is_ok() {
                    return candidate.to_string();
                }
            }
        }
    }
    if let Ok(vconsole) = fs::read_to_string("/etc/vconsole.conf") {
        for line in vconsole.lines() {
            if let Some(v) = line.trim().strip_prefix("KEYMAP=") {
                let candidate = v.trim_matches('"');
                if candidate.starts_with("br") {
                    return "br".to_string();
                }
                if validate_kb_layout(candidate).is_ok() {
                    return candidate.to_string();
                }
            }
        }
    }
    "us".to_string()
}

#[derive(Deserialize)]
struct RawHyprMonitor {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(rename = "refreshRate", default)]
    refresh_rate: f64,
    #[serde(default = "default_one")]
    scale: f64,
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    disabled: bool,
}

fn default_one() -> f64 {
    1.0
}

fn detect_monitors() -> Vec<MonitorInfo> {
    if let Ok(out) = Command::new("hyprctl").args(["monitors", "-j"]).output() {
        if out.status.success() {
            if let Ok(raw_list) = serde_json::from_slice::<Vec<RawHyprMonitor>>(&out.stdout) {
                let list: Vec<MonitorInfo> = raw_list
                    .into_iter()
                    .filter(|m| !m.disabled && m.width > 0 && m.height > 0)
                    .map(|m| MonitorInfo {
                        name: m.name,
                        description: m.description,
                        width: m.width,
                        height: m.height,
                        refresh_hz: (m.refresh_rate * 100.0).round().clamp(2400.0, 60000.0) as u32,
                        scale_x100: (m.scale * 100.0).round().clamp(50.0, 400.0) as u32,
                        focused: m.focused,
                    })
                    .collect();
                if !list.is_empty() {
                    return list;
                }
            }
        }
    }
    Vec::new()
}

#[derive(Deserialize)]
struct LsblkOutput {
    blockdevices: Vec<LsblkNode>,
}

#[derive(Deserialize)]
struct LsblkNode {
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    fstype: Option<String>,
    #[serde(default)]
    mountpoint: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    children: Vec<LsblkNode>,
}

fn detect_mounts() -> Vec<DiskMount> {
    let mut results = Vec::new();
    let Ok(out) = Command::new("lsblk")
        .args([
            "-J",
            "-o",
            "NAME,TYPE,SIZE,FSTYPE,MOUNTPOINT,MODEL,LABEL",
        ])
        .output()
    else {
        return results;
    };
    if !out.status.success() {
        return results;
    }
    let Ok(parsed) = serde_json::from_slice::<LsblkOutput>(&out.stdout) else {
        return results;
    };

    fn walk(node: &LsblkNode, parent_model: &str, out: &mut Vec<DiskMount>) {
        let model = node
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(parent_model);

        if let (Some(mp), Some(fs_raw)) = (
            node.mountpoint.as_deref().filter(|s| !s.is_empty()),
            node.fstype.as_deref().filter(|s| !s.is_empty()),
        ) {
            let fs_low = fs_raw.to_ascii_lowercase();
            let ignored = matches!(mp, "[SWAP]" | "/boot" | "/boot/efi" | "/efi")
                || mp.starts_with("/run/")
                || mp.starts_with("/snap/");
            if !ignored && node.kind != "loop" {
                let is_linux_native = matches!(
                    fs_low.as_str(),
                    "ext4" | "btrfs" | "xfs" | "f2fs" | "ext3"
                );
                let is_ntfs = matches!(fs_low.as_str(), "ntfs" | "ntfs3" | "ntfs-3g");
                if is_linux_native || is_ntfs || fs_low == "exfat" || fs_low == "vfat" {
                    out.push(DiskMount {
                        device: format!("/dev/{}", node.name),
                        model: model.to_string(),
                        label: node.label.clone().unwrap_or_default(),
                        size: node.size.clone().unwrap_or_default(),
                        fstype: fs_low,
                        mountpoint: mp.to_string(),
                        is_linux_native,
                        is_ntfs,
                        is_system_root: mp == "/",
                    });
                }
            }
        }
        for child in &node.children {
            walk(child, model, out);
        }
    }

    for dev in &parsed.blockdevices {
        walk(dev, "", &mut results);
    }
    results
}

fn read_efivar_flag(name: &str) -> Option<bool> {
    let path = format!("/sys/firmware/efi/efivars/{name}-{EFI_GLOBAL_GUID}");
    let bytes = fs::read(path).ok()?;
    // EFI efivar format: 4-byte attribute header followed by value byte.
    bytes.get(4).map(|b| *b == 1)
}

/// Pacotes da série proprietária NVIDIA 580xx (580.196.11) usados para evitar a
/// regressão Xid 109 / CTX SWITCH TIMEOUT do módulo open 620 em Fortnite/Proton.
/// Usado pelo probe (checagem) e pelo helper (`nvidia-580xx`).
pub const NVIDIA_580XX_PACKAGES: [&str; 7] = [
    "nvidia-580xx-utils",
    "lib32-nvidia-580xx-utils",
    "opencl-nvidia-580xx",
    "lib32-opencl-nvidia-580xx",
    "libxnvctrl-580xx",
    "linux-cachyos-nvidia-580xx",
    "linux-cachyos-eac-nvidia-580xx",
];

/// Snapshot do estado do driver NVIDIA (puro para permitir testes unitários).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NvidiaDriverSnapshot {
    pub running_version: Option<String>,
    pub running_is_open: bool,
    pub userspace_580xx: bool,
    pub lib32_580xx: bool,
    pub opencl_580xx: bool,
    pub lib32_opencl_580xx: bool,
    pub xnvctrl_580xx: bool,
    pub module_normal_580xx: bool,
    pub module_eac_580xx: bool,
    pub open_normal: bool,
    pub open_eac: bool,
    pub userspace_620: bool,
}

impl NvidiaDriverSnapshot {
    pub fn missing_580xx(&self) -> Vec<&'static str> {
        let flags = [
            self.userspace_580xx,
            self.lib32_580xx,
            self.opencl_580xx,
            self.lib32_opencl_580xx,
            self.xnvctrl_580xx,
            self.module_normal_580xx,
            self.module_eac_580xx,
        ];
        NVIDIA_580XX_PACKAGES
            .iter()
            .zip(flags)
            .filter_map(|(pkg, ok)| if ok { None } else { Some(*pkg) })
            .collect()
    }

    pub fn has_all_580xx(&self) -> bool {
        self.missing_580xx().is_empty()
    }

    pub fn has_any_580xx(&self) -> bool {
        self.userspace_580xx
            || self.lib32_580xx
            || self.opencl_580xx
            || self.lib32_opencl_580xx
            || self.xnvctrl_580xx
            || self.module_normal_580xx
            || self.module_eac_580xx
    }

    pub fn has_open_or_620(&self) -> bool {
        self.open_normal || self.open_eac || self.userspace_620
    }
}

/// Extrai a versão do driver de `/proc/driver/nvidia/version` sem regex externa.
pub fn parse_nvidia_version(text: &str) -> Option<String> {
    for raw in text.split_whitespace() {
        let token = raw
            .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
            .trim_matches('.');
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() >= 2
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(token.to_string());
        }
    }
    None
}

fn installed_pacman_packages() -> HashSet<String> {
    let Ok(out) = Command::new("pacman").arg("-Qq").output() else {
        return HashSet::new();
    };
    if !out.status.success() {
        return HashSet::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn detect_nvidia_snapshot() -> NvidiaDriverSnapshot {
    let raw_version = fs::read_to_string("/proc/driver/nvidia/version").unwrap_or_default();
    let installed = installed_pacman_packages();
    let has = |name: &str| installed.contains(name);
    NvidiaDriverSnapshot {
        running_version: parse_nvidia_version(&raw_version),
        running_is_open: raw_version.contains("Open Kernel Module"),
        userspace_580xx: has("nvidia-580xx-utils"),
        lib32_580xx: has("lib32-nvidia-580xx-utils"),
        opencl_580xx: has("opencl-nvidia-580xx"),
        lib32_opencl_580xx: has("lib32-opencl-nvidia-580xx"),
        xnvctrl_580xx: has("libxnvctrl-580xx"),
        module_normal_580xx: has("linux-cachyos-nvidia-580xx"),
        module_eac_580xx: has("linux-cachyos-eac-nvidia-580xx"),
        open_normal: has("linux-cachyos-nvidia-open"),
        open_eac: has("linux-cachyos-eac-nvidia-open"),
        userspace_620: has("nvidia-utils"),
    }
}

/// Classifica a saúde do driver NVIDIA em relação à regressão Xid 109 do open 620.
pub fn classify_nvidia_driver(
    gpu_vendor: GpuVendor,
    snap: &NvidiaDriverSnapshot,
) -> PreflightCheck {
    if gpu_vendor != GpuVendor::Nvidia {
        return PreflightCheck {
            id: "nvidia_driver".into(),
            title: "Driver NVIDIA (EAC)".into(),
            status: CheckStatus::Info,
            detail: "GPU não-NVIDIA detectada — checagem do driver NVIDIA 580xx não se aplica."
                .into(),
        };
    }

    let running = snap
        .running_version
        .as_deref()
        .unwrap_or("versão desconhecida");
    let running_major = running.split('.').next().unwrap_or("");
    let running_580 = running_major == "580";
    let running_620 = running_major == "620";
    let open_tag = if snap.running_is_open { " (open)" } else { "" };

    if snap.has_all_580xx() {
        return if running_580 {
            PreflightCheck {
                id: "nvidia_driver".into(),
                title: "Driver NVIDIA (EAC)".into(),
                status: CheckStatus::Pass,
                detail: format!(
                    "Driver proprietário NVIDIA 580xx instalado para os kernels normal e EAC (em execução: {running})."
                ),
            }
        } else {
            PreflightCheck {
                id: "nvidia_driver".into(),
                title: "Driver NVIDIA (EAC)".into(),
                status: CheckStatus::Warn,
                detail: format!(
                    "Driver NVIDIA 580xx instalado para os kernels normal e EAC, mas o módulo em execução ainda é {running}{open_tag} — reinicie para ativar (use 'Reiniciar no Kernel EAC')."
                ),
            }
        };
    }

    if snap.has_any_580xx() {
        let missing = snap.missing_580xx().join(", ");
        return PreflightCheck {
            id: "nvidia_driver".into(),
            title: "Driver NVIDIA (EAC)".into(),
            status: CheckStatus::Warn,
            detail: format!(
                "Instalação parcial do driver NVIDIA 580xx — faltam: {missing}. Use o botão 'Instalar driver NVIDIA 580xx' para concluir."
            ),
        };
    }

    if snap.has_open_or_620() || running_620 {
        let open_detail = if snap.open_eac || snap.open_normal {
            "módulos open (linux-cachyos*-nvidia-open) instalados"
        } else if snap.running_is_open {
            "módulo open em execução"
        } else {
            "nvidia-utils 620 instalado"
        };
        return PreflightCheck {
            id: "nvidia_driver".into(),
            title: "Driver NVIDIA (EAC)".into(),
            status: CheckStatus::Fail,
            detail: format!(
                "Driver NVIDIA {running}{open_tag} detectado ({open_detail}) — série com regressão conhecida Xid 109 / CTX SWITCH TIMEOUT em Fortnite/Proton. Troque para a série proprietária 580.196.11 pelo botão 'Instalar driver NVIDIA 580xx'."
            ),
        };
    }

    let detail = if running_580 {
        "Driver NVIDIA 580 em execução, mas não foi possível confirmar todos os pacotes 580xx dos kernels normal e EAC via pacman.".to_string()
    } else {
        format!(
            "Driver NVIDIA 580xx não detectado (em execução: {running}{open_tag}). Para EAC/Proton use a série proprietária 580.196.11 — clique em 'Instalar driver NVIDIA 580xx'."
        )
    };
    PreflightCheck {
        id: "nvidia_driver".into(),
        title: "Driver NVIDIA (EAC)".into(),
        status: CheckStatus::Warn,
        detail,
    }
}

fn build_eac_preflight(
    kernel_release: &str,
    running_eac_kernel: bool,
    has_eac_setup: bool,
    has_eac_status: bool,
    gpu_vendor: GpuVendor,
) -> Vec<PreflightCheck> {
    let mut checks = Vec::new();

    // 1. UEFI
    let uefi = Path::new("/sys/firmware/efi").is_dir();
    checks.push(PreflightCheck {
        id: "uefi".into(),
        title: "Modo UEFI".into(),
        status: if uefi { CheckStatus::Pass } else { CheckStatus::Fail },
        detail: if uefi {
            "Firmware iniciado em modo UEFI.".into()
        } else {
            "Sistema fora de UEFI (obrigatório para Secure Boot + EAC v2).".into()
        },
    });

    // 2. Secure Boot & Setup Mode
    let sb = read_efivar_flag("SecureBoot");
    let setup_mode = read_efivar_flag("SetupMode");
    checks.push(PreflightCheck {
        id: "secure_boot".into(),
        title: "Secure Boot".into(),
        status: match (sb, setup_mode) {
            (Some(true), Some(false)) => CheckStatus::Pass,
            (Some(true), _) => CheckStatus::Warn,
            (Some(false), _) => CheckStatus::Fail,
            _ => CheckStatus::Warn,
        },
        detail: match (sb, setup_mode) {
            (Some(true), Some(false)) => "Ativo e fora de Setup Mode.".into(),
            (Some(true), Some(true)) => "Ativo, mas firmware ainda em Setup Mode.".into(),
            (Some(false), _) => "Desativado na BIOS (necessário ativar após eac-setup).".into(),
            _ => "Não foi possível ler efivar SecureBoot sem root.".into(),
        },
    });

    // 3. TPM 2.0 + SHA-256 PCR
    let tpm_major = fs::read_to_string("/sys/class/tpm/tpm0/tpm_version_major")
        .unwrap_or_default()
        .trim()
        .to_string();
    let pcr_sha256 = Path::new("/sys/class/tpm/tpm0/pcr-sha256").is_dir();
    checks.push(PreflightCheck {
        id: "tpm2".into(),
        title: "TPM 2.0 + PCR SHA-256".into(),
        status: if tpm_major == "2" && pcr_sha256 {
            CheckStatus::Pass
        } else if tpm_major == "2" {
            CheckStatus::Warn
        } else {
            CheckStatus::Fail
        },
        detail: if tpm_major == "2" && pcr_sha256 {
            "Sinal local (sysfs): TPM 2.0 e banco PCR SHA-256 detectados (attestation final depende do kernel EAC).".into()
        } else if tpm_major == "2" {
            "Sinal local (sysfs): TPM 2.0 presente, mas banco PCR SHA-256 não detectado.".into()
        } else {
            "TPM 2.0 ausente no sysfs — ative fTPM (AMD) ou PTT (Intel) na BIOS.".into()
        },
    });

    // 4. IOMMU (ACPI DMAR/IVRS + active DMA groups)
    let has_acpi_iommu = fs::read_dir("/sys/firmware/acpi/tables")
        .map(|rd| {
            rd.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("DMAR") || n.starts_with("IVRS")
            })
        })
        .unwrap_or(false);
    let has_iommu_groups = fs::read_dir("/sys/kernel/iommu_groups")
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false);
    checks.push(PreflightCheck {
        id: "iommu".into(),
        title: "IOMMU (VT-d / AMD-Vi)".into(),
        status: if has_iommu_groups {
            CheckStatus::Pass
        } else if has_acpi_iommu {
            CheckStatus::Warn
        } else {
            CheckStatus::Fail
        },
        detail: if has_iommu_groups {
            "Sinal local: grupos DMA em /sys/kernel/iommu_groups ativos (validação completa via eac-status).".into()
        } else if has_acpi_iommu {
            "Heurística ACPI: tabela DMAR/IVRS presente, mas IOMMU ainda inativo neste boot (ativa no kernel EAC).".into()
        } else {
            "IOMMU não detectado na BIOS/ACPI — habilite Intel VT-d ou AMD-Vi.".into()
        },
    });

    // 5. CachyOS EAC toolchain
    let eac_ca = Path::new("/usr/share/cachyos-eac/cachyos-eac-ca.crt").is_file();
    let eac_pkg_installed = Path::new("/usr/lib/modules")
        .read_dir()
        .map(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with("-cachyos-eac"))
        })
        .unwrap_or(false);
    checks.push(PreflightCheck {
        id: "eac_tools".into(),
        title: "CachyOS EAC Linux v2".into(),
        status: if has_eac_setup && has_eac_status && eac_ca && eac_pkg_installed {
            CheckStatus::Pass
        } else if has_eac_setup {
            CheckStatus::Warn
        } else {
            CheckStatus::Fail
        },
        detail: if has_eac_setup && eac_ca && eac_pkg_installed {
            "Pacotes locais presentes (eac-setup, CA CachyOS e linux-cachyos-eac); suporte final depende do jogo.".into()
        } else if has_eac_setup {
            "eac-setup disponível — clique em 'Configurar Kernel EAC' para instalar.".into()
        } else {
            "eac-setup ausente (requer repositórios CachyOS para EAC Linux v2).".into()
        },
    });

    // 6. Running kernel state
    let lockdown_ok = fs::read_to_string("/sys/kernel/security/lockdown")
        .map(|s| s.contains("[integrity]"))
        .unwrap_or(false);
    let bpf_lsm_ok = fs::read_to_string("/sys/kernel/security/lsm")
        .map(|s| s.contains("bpf"))
        .unwrap_or(false);
    let sig_enforce_ok = fs::read_to_string("/sys/module/module/parameters/sig_enforce")
        .map(|s| s.trim() == "Y")
        .unwrap_or(false);
    let kexec_off = fs::read_to_string("/proc/sys/kernel/kexec_load_disabled")
        .map(|s| s.trim() == "1")
        .unwrap_or(false);

    checks.push(PreflightCheck {
        id: "running_kernel".into(),
        title: "Kernel em Execução".into(),
        status: if running_eac_kernel && lockdown_ok && bpf_lsm_ok && sig_enforce_ok && kexec_off {
            CheckStatus::Pass
        } else if running_eac_kernel {
            CheckStatus::Warn
        } else {
            CheckStatus::Info
        },
        detail: if running_eac_kernel && lockdown_ok && bpf_lsm_ok && sig_enforce_ok && kexec_off {
            format!("{kernel_release} (lockdown=integrity, BPF LSM, sig_enforce, kexec off)")
        } else if running_eac_kernel {
            format!("{kernel_release} — faltam parâmetros EAC na linha de boot; use 'eac-setup boot'.")
        } else {
            format!("{kernel_release} (kernel normal — use 'Reiniciar no Kernel EAC' para jogar)")
        },
    });

    // 7. NVIDIA driver health (Xid 109 regression in 620 open kernel module).
    // Apenas para GPUs NVIDIA; clientes AMD/Intel não recebem checagem nem botão NVIDIA.
    if gpu_vendor == GpuVendor::Nvidia {
        checks.push(classify_nvidia_driver(gpu_vendor, &detect_nvidia_snapshot()));
    }

    checks
}

fn command_exists(name: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

fn first_existing_file(candidates: &[&str]) -> Option<String> {
    for c in candidates {
        if Path::new(c).is_file() {
            return Some((*c).to_string());
        }
    }
    None
}

fn detect_companions(admin_home: &str) -> DetectedCompanions {
    let soberano_dir = format!("{admin_home}/dotfiles/scripts");
    let soberano_polkit_dir = if Path::new(&format!("{soberano_dir}/soberano-polkitd")).is_file()
        && Path::new(&format!("{soberano_dir}/soberano-polkit-rs")).is_file()
    {
        Some(soberano_dir.clone())
    } else if Path::new("/usr/local/bin/soberano-polkitd").is_file()
        && Path::new("/usr/local/bin/soberano-polkit-rs").is_file()
    {
        Some("/usr/local/bin".to_string())
    } else {
        None
    };

    let system_polkit_agent = first_existing_file(&[
        "/usr/local/bin/soberano-polkitd",
        "/usr/lib/hyprpolkitagent/hyprpolkitagent",
        "/usr/lib/polkit-kde-authentication-agent-1",
        "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1",
        "/usr/lib/xfce-polkit/xfce-polkit",
    ]);

    let soberano_audio_dir = if Path::new(&format!("{soberano_dir}/soberano-audiod")).is_file()
        && Path::new(&format!("{soberano_dir}/soberano-audiod-rs")).is_file()
    {
        Some(soberano_dir)
    } else if Path::new("/usr/local/bin/soberano-audiod").is_file()
        && Path::new("/usr/local/bin/soberano-audiod-rs").is_file()
    {
        Some("/usr/local/bin".to_string())
    } else {
        None
    };

    let system_audio_app = if command_exists("pavucontrol") {
        Some("pavucontrol".to_string())
    } else if command_exists("pwvucontrol") {
        Some("pwvucontrol".to_string())
    } else {
        None
    };

    let discord_bin = ["discord-phoenix", "discord", "vesktop", "webcord"]
        .iter()
        .find(|c| command_exists(c))
        .map(|s| (*s).to_string());

    let terminal_bin = ["kitty", "alacritty", "foot", "ghostty", "wezterm", "konsole"]
        .iter()
        .find(|c| command_exists(c))
        .map(|s| (*s).to_string());

    DetectedCompanions {
        soberano_polkit_dir,
        system_polkit_agent,
        soberano_audio_dir,
        system_audio_app,
        discord_bin,
        has_gamemode: command_exists("gamemoderun"),
        has_mangohud: command_exists("mangohud"),
        terminal_bin,
    }
}

fn find_appimage_in_downloads(admin_home: &str) -> Option<String> {
    let dl = Path::new(admin_home).join("Downloads");
    let entries = fs::read_dir(dl).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let low = name.to_ascii_lowercase();
        if low.contains("epic") && low.ends_with(".appimage") {
            return Some(entry.path().to_string_lossy().to_string());
        }
    }
    None
}

fn detect_existing_sandbox(admin_user: &str, mounts: &[DiskMount]) -> Option<ExistingSandboxInfo> {
    // 1. Prefer saved state written by soberano-eac-helper
    if let Ok(raw) = fs::read_to_string(STATE_FILE) {
        if let Ok(state) = toml::from_str::<SavedState>(&raw) {
            if let Some(home) = lookup_user_home(&state.sandbox_user) {
                return Some(ExistingSandboxInfo {
                    detected: true,
                    from_state_file: true,
                    sandbox_user: state.sandbox_user,
                    sandbox_home: home.clone(),
                    has_appimage: Path::new(&home).join("EpicGamesLauncher.AppImage").exists()
                        || Path::new(&home).is_dir(),
                    user_has_password: true,
                    locked_paths: state.protected_paths,
                });
            }
        }
    }

    // 2. Auto-detect legacy or manually created isolated sandbox users (e.g., `fortnite` in `/mnt/ssd/fortnite`)
    let passwd = fs::read_to_string("/etc/passwd").ok()?;
    for line in passwd.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() < 7 {
            continue;
        }
        let user = parts[0];
        let uid: u32 = parts[2].parse().unwrap_or(0);
        let gecos = parts[4];
        let home = parts[5];
        if uid < 1000 || uid >= 60000 || user == admin_user {
            continue;
        }
        let looks_like_sandbox = gecos.contains("Fortnite Isolated")
            || gecos.contains("Soberano EAC Sandbox")
            || user == "fortnite"
            || user == "epicbox"
            || home.starts_with("/var/lib/soberano-eac/");
        if looks_like_sandbox && Path::new(home).exists() {
            let locked = mounts
                .iter()
                .filter(|m| !m.is_system_root && !home.starts_with(&format!("{}/", m.mountpoint)))
                .map(|m| m.mountpoint.clone())
                .collect();
            return Some(ExistingSandboxInfo {
                detected: true,
                from_state_file: false,
                sandbox_user: user.to_string(),
                sandbox_home: home.to_string(),
                // Note: unprivileged user cannot stat inside 0700 sandbox_home, so assume present
                // when directory already exists (helper validates exact binary on root run).
                has_appimage: true,
                user_has_password: true,
                locked_paths: locked,
            });
        }
    }
    None
}

pub fn lookup_user_home(username: &str) -> Option<String> {
    let passwd = fs::read_to_string("/etc/passwd").ok()?;
    for line in passwd.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 6 && parts[0] == username {
            return Some(parts[5].to_string());
        }
    }
    None
}

/// Resolves the helper binary path: prefers installed system path, falls back to sibling of current exe.
pub fn resolve_helper_path() -> PathBuf {
    let installed = PathBuf::from(HELPER_INSTALL_PATH);
    if installed.is_file() {
        return installed;
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("soberano-eac-helper");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    installed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprland_version_banner() {
        assert_eq!(
            parse_hyprland_version("Hyprland 0.57.2 built from branch v0.57.2 at commit 11cbc6c5"),
            Some((0, 57))
        );
        assert_eq!(
            parse_hyprland_version("Hyprland 0.48.1 built from branch main"),
            Some((0, 48))
        );
        assert_eq!(parse_hyprland_version("unknown"), None);
    }

    #[test]
    fn parses_nvidia_version_lines() {
        let open = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  620.85.02  Release Build  (nvidia-340.108)  Fri Jan 01 00:00:00 UTC 2027";
        assert_eq!(parse_nvidia_version(open), Some("620.85.02".into()));
        let proprietary = "NVRM version: NVIDIA UNIX x86_64 Kernel Module  580.196.11  Release Build  (root@host)  Tue Dec 01 00:00:00 UTC 2026";
        assert_eq!(parse_nvidia_version(proprietary), Some("580.196.11".into()));
        assert_eq!(parse_nvidia_version("NVRM version: unknown"), None);
    }

    fn full_580_snapshot(running: Option<&str>, is_open: bool) -> NvidiaDriverSnapshot {
        NvidiaDriverSnapshot {
            running_version: running.map(str::to_string),
            running_is_open: is_open,
            userspace_580xx: true,
            lib32_580xx: true,
            opencl_580xx: true,
            lib32_opencl_580xx: true,
            xnvctrl_580xx: true,
            module_normal_580xx: true,
            module_eac_580xx: true,
            open_normal: false,
            open_eac: false,
            userspace_620: false,
        }
    }

    #[test]
    fn nvidia_driver_580_running_passes() {
        let snap = full_580_snapshot(Some("580.196.11"), false);
        let chk = classify_nvidia_driver(GpuVendor::Nvidia, &snap);
        assert_eq!(chk.status, CheckStatus::Pass);
    }

    #[test]
    fn nvidia_driver_580_installed_but_620_running_warns_reboot() {
        let snap = full_580_snapshot(Some("620.85.02"), true);
        let chk = classify_nvidia_driver(GpuVendor::Nvidia, &snap);
        assert_eq!(chk.status, CheckStatus::Warn);
        assert!(chk.detail.contains("reinicie"));
    }

    #[test]
    fn nvidia_driver_open_620_fails() {
        let snap = NvidiaDriverSnapshot {
            running_version: Some("620.85.02".into()),
            running_is_open: true,
            open_eac: true,
            open_normal: true,
            userspace_620: true,
            ..Default::default()
        };
        let chk = classify_nvidia_driver(GpuVendor::Nvidia, &snap);
        assert_eq!(chk.status, CheckStatus::Fail);
        assert!(chk.detail.contains("Xid 109"));
        assert!(chk.detail.contains("580.196.11"));
    }

    #[test]
    fn nvidia_driver_partial_580_warns_with_missing_list() {
        let mut snap = full_580_snapshot(Some("620.85.02"), true);
        snap.module_eac_580xx = false;
        snap.userspace_620 = true;
        let chk = classify_nvidia_driver(GpuVendor::Nvidia, &snap);
        assert_eq!(chk.status, CheckStatus::Warn);
        assert!(chk.detail.contains("linux-cachyos-eac-nvidia-580xx"));
    }

    #[test]
    fn nvidia_driver_non_nvidia_is_info() {
        let snap = NvidiaDriverSnapshot::default();
        let chk = classify_nvidia_driver(GpuVendor::Amd, &snap);
        assert_eq!(chk.status, CheckStatus::Info);
    }
}
