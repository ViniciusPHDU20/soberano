use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

pub const STATE_DIR: &str = "/var/lib/soberano-eac-sandbox";
pub const STATE_FILE: &str = "/var/lib/soberano-eac-sandbox/state.toml";
pub const HELPER_INSTALL_PATH: &str = "/usr/local/lib/soberano-eac-sandbox/soberano-eac-helper";
pub const FSTAB_PATH: &str = "/etc/fstab";
pub const FSTAB_BACKUP_PATH: &str = "/var/lib/soberano-eac-sandbox/fstab.bak";

/// Vendor detected from PCI display controller class (0x0300 / 0x0302).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA",
            Self::Amd => "AMD Radeon",
            Self::Intel => "Intel Graphics",
            Self::Unknown => "Genérica",
        }
    }

    pub fn from_pci_vendor(hex: &str) -> Self {
        match hex.trim().to_ascii_lowercase().as_str() {
            "0x10de" => Self::Nvidia,
            "0x1002" => Self::Amd,
            "0x8086" => Self::Intel,
            _ => Self::Unknown,
        }
    }
}

/// Hyprland configuration dialect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HyprlandDialect {
    Auto,
    Lua,
    LegacyConf,
}

impl HyprlandDialect {
    pub fn resolve(self, hyprland_version: Option<(u32, u32)>) -> ResolvedDialect {
        match self {
            Self::Lua => ResolvedDialect::Lua,
            Self::LegacyConf => ResolvedDialect::LegacyConf,
            Self::Auto => match hyprland_version {
                Some((maj, min)) if maj > 0 || min >= 55 => ResolvedDialect::Lua,
                _ => ResolvedDialect::LegacyConf,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedDialect {
    Lua,
    LegacyConf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub name: String,
    pub description: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32, // hundredths of Hz (e.g. 16500 = 165.00 Hz)
    pub scale_x100: u32, // hundredths (e.g. 100 = 1.00)
    pub focused: bool,
}

impl MonitorInfo {
    pub fn refresh_string(&self) -> String {
        format!("{}.{:02}", self.refresh_hz / 100, self.refresh_hz % 100)
    }

    pub fn scale_string(&self) -> String {
        if self.scale_x100 % 100 == 0 {
            format!("{}", self.scale_x100 / 100)
        } else {
            format!("{:.2}", self.scale_x100 as f64 / 100.0)
        }
    }

    pub fn mode_string(&self) -> String {
        format!("{}x{}@{}", self.width, self.height, self.refresh_string())
    }

    pub fn display_label(&self) -> String {
        format!(
            "{} • {}x{} @ {} Hz",
            self.name,
            self.width,
            self.height,
            self.refresh_string()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskMount {
    pub device: String,
    pub model: String,
    pub label: String,
    pub size: String,
    pub fstype: String,
    pub mountpoint: String,
    pub is_linux_native: bool,
    pub is_ntfs: bool,
    pub is_system_root: bool,
}

impl DiskMount {
    pub fn display_label(&self) -> String {
        let mut parts = vec![self.mountpoint.clone()];
        if !self.model.is_empty() {
            parts.push(self.model.clone());
        } else if !self.label.is_empty() {
            parts.push(self.label.clone());
        }
        parts.push(format!("({} {})", self.size, self.fstype));
        parts.join(" — ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
    Info,
}

impl CheckStatus {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Pass => "OK",
            Self::Warn => "AVISO",
            Self::Fail => "FALHA",
            Self::Info => "INFO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightCheck {
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCompanions {
    pub soberano_polkit_dir: Option<String>,
    pub system_polkit_agent: Option<String>,
    pub soberano_audio_dir: Option<String>,
    pub system_audio_app: Option<String>,
    pub discord_bin: Option<String>,
    pub has_gamemode: bool,
    pub has_mangohud: bool,
    pub terminal_bin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExistingSandboxInfo {
    pub detected: bool,
    pub from_state_file: bool,
    pub sandbox_user: String,
    pub sandbox_home: String,
    pub has_appimage: bool,
    pub user_has_password: bool,
    pub locked_paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProbe {
    pub admin_user: String,
    pub admin_uid: u32,
    pub admin_home: String,
    pub distro_name: String,
    pub distro_id: String,
    pub kernel_release: String,
    pub running_eac_kernel: bool,
    pub hyprland_version: Option<(u32, u32)>,
    pub hyprland_version_str: String,
    pub gpu_vendor: GpuVendor,
    pub gpu_driver: String,
    pub kb_layout: String,
    pub monitors: Vec<MonitorInfo>,
    pub mounts: Vec<DiskMount>,
    pub has_eac_setup: bool,
    pub has_eac_status: bool,
    pub eac_checks: Vec<PreflightCheck>,
    pub companions: DetectedCompanions,
    pub existing_sandbox: Option<ExistingSandboxInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedTarget {
    pub path: String,
    pub fstype: String,
    pub lock_ntfs_fstab: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxConfig {
    pub admin_user: String,
    pub sandbox_user: String,
    /// Parent Linux mountpoint (e.g. "/mnt/ssd") or "/var/lib/soberano-eac" when using root disk.
    pub sandbox_parent: String,
    /// Optional source path to the Epic Games Launcher AppImage (can be empty if already installed in sandbox_home).
    pub appimage_source: String,
    /// Extra mountpoints or directories to hide in 0700 from the sandbox user (admin_home is always included).
    pub protected_targets: Vec<ProtectedTarget>,
    pub gpu_vendor: GpuVendor,
    pub monitor_name: String,
    pub monitor_mode: String,
    pub monitor_scale: String,
    pub allow_tearing: bool,
    pub enable_vrr: bool,
    pub kb_layout: String,
    pub hyprland_dialect: HyprlandDialect,
    pub enable_gamemode: bool,
    pub enable_mangohud: bool,
    pub enable_audio_manager: bool,
    pub enable_discord: bool,
    pub enable_polkit_agent: bool,
    pub soberano_scripts_dir: String,
}

impl SandboxConfig {
    pub fn sandbox_home(&self) -> PathBuf {
        Path::new(&self.sandbox_parent).join(&self.sandbox_user)
    }

    pub fn appimage_dest(&self) -> PathBuf {
        self.sandbox_home().join("EpicGamesLauncher.AppImage")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPathMode {
    pub path: String,
    pub original_mode: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedState {
    pub schema_version: u32,
    pub admin_user: String,
    pub sandbox_user: String,
    pub sandbox_parent: String,
    pub sandbox_home: String,
    pub created_user: bool,
    pub modified_fstab: bool,
    #[serde(default)]
    pub modified_fstab_mounts: Vec<String>,
    pub installed_helper_bins: Vec<String>,
    #[serde(default)]
    pub installed_bin_hashes: BTreeMap<String, String>,
    pub saved_modes: Vec<SavedPathMode>,
    pub protected_paths: Vec<String>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditItem {
    pub target: String,
    pub status: CheckStatus,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditReport {
    pub sandbox_user: String,
    pub sandbox_home: String,
    pub kernel_release: String,
    pub free_space: String,
    pub items: Vec<AuditItem>,
    pub all_passed: bool,
}

/// Reserved system accounts that must never be used as an isolated sandbox user.
const RESERVED_USERS: &[&str] = &[
    "root", "bin", "daemon", "mail", "ftp", "http", "nobody", "dbus", "polkitd", "systemd-journal",
    "greeter", "gdm", "sddm", "lightdm", "wheel", "sudo", "adm", "audio", "video", "disk",
];

pub fn validate_username(name: &str, admin_user: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Nome do usuário isolado não pode ficar vazio.".to_string());
    }
    if name.len() < 2 || name.len() > 24 {
        return Err("Nome do usuário deve ter entre 2 e 24 caracteres.".to_string());
    }
    let bytes = name.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0] == b'_') {
        return Err("Nome do usuário deve começar com letra minúscula ou '_'.".to_string());
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
    {
        return Err(
            "Nome do usuário aceita apenas letras minúsculas, dígitos, '-' e '_'.".to_string(),
        );
    }
    if name == admin_user {
        return Err("O usuário isolado precisa ser diferente da sua conta principal.".to_string());
    }
    if RESERVED_USERS.contains(&name) {
        return Err(format!("'{name}' é um nome reservado do sistema."));
    }
    Ok(())
}

pub fn validate_clean_abs_path(raw: &str, field_name: &str) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err(format!("{field_name} não pode ficar vazio."));
    }
    if raw.contains('\0') || raw.contains('\n') || raw.contains('\r') {
        return Err(format!("{field_name} contém caracteres de controle inválidos."));
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(format!("{field_name} precisa ser um caminho absoluto: {raw}"));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("{field_name} não pode conter '..': {raw}"));
        }
    }
    Ok(path.to_path_buf())
}

pub fn validate_sandbox_parent(raw: &str, admin_home: &str) -> Result<PathBuf, String> {
    let path = validate_clean_abs_path(raw, "Diretório-pai da sandbox")?;
    let forbidden = [
        "/", "/boot", "/etc", "/usr", "/bin", "/sbin", "/lib", "/proc", "/sys", "/dev", "/run",
        "/tmp", "/root",
    ];
    let normalized = path.to_string_lossy();
    if forbidden.contains(&normalized.as_ref()) {
        return Err(format!(
            "'{normalized}' não pode ser usado como diretório-pai da sandbox."
        ));
    }
    if normalized == admin_home || path.starts_with(admin_home) {
        return Err(
            "A sandbox não pode ficar dentro da sua pasta pessoal — escolha outro disco Linux ou /var/lib/soberano-eac."
                .to_string(),
        );
    }
    Ok(path)
}

pub fn validate_kb_layout(layout: &str) -> Result<(), String> {
    if layout.is_empty() || layout.len() > 24 {
        return Err("Layout de teclado inválido.".to_string());
    }
    if !layout
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b',')
    {
        return Err("Layout de teclado contém caracteres não permitidos.".to_string());
    }
    Ok(())
}

pub fn validate_monitor_token(raw: &str, field_name: &str) -> Result<(), String> {
    if raw.len() > 48 {
        return Err(format!("{field_name} excede tamanho máximo."));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'@' | b'x'))
    {
        return Err(format!("{field_name} contém caracteres não permitidos: {raw}"));
    }
    Ok(())
}

/// Checks ELF magic header (\x7fELF) for an AppImage file before installing.
pub fn is_valid_elf_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0..4] == [0x7f, b'E', b'L', b'F']
}

/// Zero-dependency FIPS 180-4 SHA-256 digest used to verify provenance of helper-installed
/// binaries in `/usr/local/bin/soberano-*` before removing them on rollback.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

/// Checks ELF64 x86_64 header (`\x7fELF`, EI_CLASS=2, e_machine=62 LE) to confirm
/// architecture compatibility before installing an AppImage into the sandbox.
pub fn is_valid_x86_64_elf_header(bytes: &[u8]) -> bool {
    if bytes.len() < 20 || !is_valid_elf_magic(bytes) {
        return false;
    }
    let ei_class = bytes[4]; // 2 = ELFCLASS64
    let ei_data = bytes[5]; // 1 = little-endian
    let e_machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    ei_class == 2 && ei_data == 1 && e_machine == 62
}

/// Rejects system roots and critical system trees from DAC `chmod 0700` targets.
pub fn validate_protected_target_path(raw: &str) -> Result<PathBuf, String> {
    let path = validate_clean_abs_path(raw, "Caminho protegido")?;
    let forbidden_exact = [
        "/", "/home", "/var", "/opt", "/srv", "/tmp", "/root", "/mnt", "/media",
    ];
    let forbidden_prefixes = [
        "/boot", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/proc", "/sys", "/dev", "/run",
    ];
    let norm = path.to_string_lossy();
    let trimmed = norm.trim_end_matches('/');
    let trimmed = if trimmed.is_empty() { "/" } else { trimmed };
    if forbidden_exact.contains(&trimmed) {
        return Err(format!("Não é seguro travar permissão do diretório sistêmico '{raw}'."));
    }
    for prefix in forbidden_prefixes {
        if trimmed == prefix || trimmed.starts_with(&format!("{prefix}/")) {
            return Err(format!("Não é seguro travar permissão dentro de '{prefix}': '{raw}'."));
        }
    }
    Ok(path)
}

/// Pure confinement guard for `rollback --purge-data`: requires the target directory to be
/// strictly `<sandbox_parent>/<sandbox_user>` and rejects system roots, `/home/*`, and admin HOME.
pub fn validate_purge_target(
    sandbox_home: &Path,
    sandbox_parent: &Path,
    sandbox_user: &str,
    admin_home: Option<&str>,
) -> Result<(), String> {
    let home_str = sandbox_home.to_string_lossy();
    let parent_str = sandbox_parent.to_string_lossy();
    let clean_home = validate_clean_abs_path(&home_str, "HOME da sandbox")?;
    let clean_parent = validate_clean_abs_path(&parent_str, "Diretório-pai da sandbox")?;

    if sandbox_user.is_empty() || sandbox_user == "root" || sandbox_user.contains('/') {
        return Err("Usuário de sandbox inválido para purge.".to_string());
    }
    let expected = clean_parent.join(sandbox_user);
    if clean_home != expected {
        return Err(format!(
            "Recusando purge: '{}' não corresponde exatamente ao diretório gerenciado '{}'.",
            clean_home.display(),
            expected.display()
        ));
    }
    let trimmed = home_str.trim_end_matches('/');
    let trimmed = if trimmed.is_empty() { "/" } else { trimmed };
    let forbidden_prefixes = [
        "/home", "/etc", "/usr", "/boot", "/bin", "/sbin", "/lib", "/lib64", "/proc", "/sys",
        "/dev", "/run", "/root", "/tmp",
    ];
    if trimmed == "/" || trimmed == "/var" || trimmed == "/var/lib" {
        return Err(format!("Recusando purge em diretório sistêmico '{}'.", home_str));
    }
    for prefix in forbidden_prefixes {
        if trimmed == prefix || trimmed.starts_with(&format!("{prefix}/")) {
            return Err(format!("Recusando purge dentro de '{prefix}': '{}'.", home_str));
        }
    }
    if let Some(ah) = admin_home {
        let ah_path = Path::new(ah);
        if clean_home == ah_path || clean_home.starts_with(ah_path) || ah_path.starts_with(&clean_home) {
            return Err("Recusando purge que intercepta o HOME do administrador.".to_string());
        }
    }
    Ok(())
}

pub fn validate_config(cfg: &SandboxConfig) -> Result<(), String> {
    if cfg.admin_user.is_empty() || cfg.admin_user == "root" {
        return Err("Usuário administrador inválido.".to_string());
    }
    validate_username(&cfg.sandbox_user, &cfg.admin_user)?;
    let admin_home = format!("/home/{}", cfg.admin_user);
    validate_sandbox_parent(&cfg.sandbox_parent, &admin_home)?;
    validate_kb_layout(&cfg.kb_layout)?;
    if !cfg.monitor_name.is_empty() {
        validate_monitor_token(&cfg.monitor_name, "Nome do monitor")?;
    }
    if !cfg.monitor_mode.is_empty() {
        validate_monitor_token(&cfg.monitor_mode, "Modo do monitor")?;
    }
    if !cfg.monitor_scale.is_empty() {
        validate_monitor_token(&cfg.monitor_scale, "Escala do monitor")?;
    }
    if !cfg.appimage_source.is_empty() {
        validate_clean_abs_path(&cfg.appimage_source, "Caminho do AppImage")?;
    }
    for target in &cfg.protected_targets {
        validate_protected_target_path(&target.path)?;
    }
    Ok(())
}

/// Updates fmask/dmask on an NTFS line in `/etc/fstab` cleanly without shell sed.
pub fn harden_ntfs_fstab_line(line: &str, mountpoint: &str) -> (String, bool) {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return (line.to_string(), false);
    }
    let fields: Vec<&str> = trimmed.split_whitespace().collect();
    if fields.len() < 4 || fields[1] != mountpoint {
        return (line.to_string(), false);
    }
    let fstype = fields[2].to_ascii_lowercase();
    if fstype != "ntfs3" && fstype != "ntfs" && fstype != "ntfs-3g" {
        return (line.to_string(), false);
    }
    let mut opts: Vec<String> = fields[3].split(',').map(|s| s.to_string()).collect();
    let mut had_fmask = false;
    let mut had_dmask = false;
    let mut changed = false;

    for opt in &mut opts {
        if let Some(val) = opt.strip_prefix("fmask=") {
            had_fmask = true;
            if val != "0077" {
                *opt = "fmask=0077".to_string();
                changed = true;
            }
        } else if let Some(val) = opt.strip_prefix("dmask=") {
            had_dmask = true;
            if val != "0077" {
                *opt = "dmask=0077".to_string();
                changed = true;
            }
        }
    }
    if !had_fmask {
        opts.push("fmask=0077".to_string());
        changed = true;
    }
    if !had_dmask {
        opts.push("dmask=0077".to_string());
        changed = true;
    }
    if !changed {
        return (line.to_string(), false);
    }

    let mut rebuilt = vec![
        fields[0].to_string(),
        fields[1].to_string(),
        fields[2].to_string(),
        opts.join(","),
    ];
    for extra in &fields[4..] {
        rebuilt.push((*extra).to_string());
    }
    (rebuilt.join(" "), true)
}

/// Surgically removes ONLY the `fmask=0077` / `dmask=0077` options added by Soberano on a
/// specific NTFS mountpoint line, preserving all other lines, comments and subsequent edits.
pub fn revert_ntfs_fstab_line(line: &str, mountpoint: &str) -> (String, bool) {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return (line.to_string(), false);
    }
    let fields: Vec<&str> = trimmed.split_whitespace().collect();
    if fields.len() < 4 || fields[1] != mountpoint {
        return (line.to_string(), false);
    }
    let fstype = fields[2].to_ascii_lowercase();
    if fstype != "ntfs3" && fstype != "ntfs" && fstype != "ntfs-3g" {
        return (line.to_string(), false);
    }
    let orig_opts: Vec<&str> = fields[3].split(',').collect();
    let mut new_opts: Vec<&str> = Vec::with_capacity(orig_opts.len());
    let mut changed = false;
    for opt in orig_opts {
        if opt == "fmask=0077" || opt == "dmask=0077" {
            changed = true;
            continue;
        }
        new_opts.push(opt);
    }
    if !changed {
        return (line.to_string(), false);
    }
    let opts_joined = if new_opts.is_empty() {
        "defaults".to_string()
    } else {
        new_opts.join(",")
    };
    let mut rebuilt = vec![
        fields[0].to_string(),
        fields[1].to_string(),
        fields[2].to_string(),
        opts_joined,
    ];
    for extra in &fields[4..] {
        rebuilt.push((*extra).to_string());
    }
    (rebuilt.join(" "), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_usernames() {
        assert!(validate_username("", "vinicius").is_err());
        assert!(validate_username("root", "vinicius").is_err());
        assert!(validate_username("vinicius", "vinicius").is_err());
        assert!(validate_username("BadUser", "vinicius").is_err());
        assert!(validate_username("bad;rm", "vinicius").is_err());
        assert!(validate_username("1abc", "vinicius").is_err());
        assert!(validate_username("fortnite", "vinicius").is_ok());
        assert!(validate_username("epic-box_1", "vinicius").is_ok());
    }

    #[test]
    fn rejects_unsafe_sandbox_parents() {
        assert!(validate_sandbox_parent("/", "/home/vinicius").is_err());
        assert!(validate_sandbox_parent("/etc", "/home/vinicius").is_err());
        assert!(validate_sandbox_parent("/home/vinicius/epic", "/home/vinicius").is_err());
        assert!(validate_sandbox_parent("/mnt/../etc", "/home/vinicius").is_err());
        assert!(validate_sandbox_parent("/mnt/ssd", "/home/vinicius").is_ok());
        assert!(validate_sandbox_parent("/var/lib/soberano-eac", "/home/vinicius").is_ok());
    }

    #[test]
    fn hardens_ntfs_fstab_line_idempotently() {
        let line = "UUID=79C315AD6D30DB1D /mnt/games ntfs3 defaults,noatime,uid=1000,gid=1000,fmask=0022,dmask=0022,nofail 0 0";
        let (out, changed) = harden_ntfs_fstab_line(line, "/mnt/games");
        assert!(changed);
        assert!(out.contains("fmask=0077,dmask=0077"));
        let (out2, changed2) = harden_ntfs_fstab_line(&out, "/mnt/games");
        assert!(!changed2);
        assert_eq!(out, out2);

        let no_mask = "UUID=ABCD /mnt/win ntfs-3g defaults,uid=1000,gid=1000 0 0";
        let (out3, changed3) = harden_ntfs_fstab_line(no_mask, "/mnt/win");
        assert!(changed3);
        assert!(out3.contains("fmask=0077"));
        assert!(out3.contains("dmask=0077"));
    }

    #[test]
    fn elf_magic_check_works() {
        assert!(is_valid_elf_magic(b"\x7fELF\x02\x01\x01\x00"));
        assert!(!is_valid_elf_magic(b"#!/bin/bash"));
        assert!(!is_valid_elf_magic(b""));
    }

    #[test]
    fn resolves_hyprland_dialect() {
        assert_eq!(
            HyprlandDialect::Auto.resolve(Some((0, 57))),
            ResolvedDialect::Lua
        );
        assert_eq!(
            HyprlandDialect::Auto.resolve(Some((0, 55))),
            ResolvedDialect::Lua
        );
        assert_eq!(
            HyprlandDialect::Auto.resolve(Some((0, 49))),
            ResolvedDialect::LegacyConf
        );
        assert_eq!(HyprlandDialect::Auto.resolve(None), ResolvedDialect::LegacyConf);
    }

    #[test]
    fn protected_targets_reject_system_paths_and_home_root() {
        for bad in [
            "/", "/etc", "/etc/fstab", "/usr", "/usr/bin", "/var", "/boot", "/home", "/root",
            "/dev", "/proc", "/sys", "/run",
        ] {
            assert!(
                validate_protected_target_path(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
        assert!(validate_protected_target_path("/mnt/games").is_ok());
        assert!(validate_protected_target_path("/mnt/ssd/SteamLibrary").is_ok());
    }

    #[test]
    fn purge_target_rejects_system_dirs_other_homes_and_mismatch() {
        assert!(validate_purge_target(Path::new("/"), Path::new("/"), "fortnite", Some("/home/admin")).is_err());
        assert!(validate_purge_target(Path::new("/etc"), Path::new("/"), "etc", Some("/home/admin")).is_err());
        assert!(validate_purge_target(Path::new("/var"), Path::new("/"), "var", Some("/home/admin")).is_err());
        assert!(validate_purge_target(Path::new("/home/other"), Path::new("/home"), "other", Some("/home/admin")).is_err());
        assert!(validate_purge_target(Path::new("/mnt/ssd/other"), Path::new("/mnt/ssd"), "fortnite", Some("/home/admin")).is_err());
        assert!(validate_purge_target(Path::new("/mnt/ssd/fortnite"), Path::new("/mnt/ssd"), "fortnite", Some("/home/admin")).is_ok());
        assert!(validate_purge_target(Path::new("/var/lib/soberano-eac/fortnite"), Path::new("/var/lib/soberano-eac"), "fortnite", Some("/home/admin")).is_ok());
    }

    #[test]
    fn revert_ntfs_fstab_preserves_external_lines_and_comments() {
        let original = "\
# Comentario do usuario
UUID=AAA / ext4 defaults 0 1
UUID=79C3 /mnt/games ntfs3 defaults,uid=1000,gid=1000,nofail 0 0
UUID=NEWDISK /mnt/extra ext4 defaults 0 2";
        let hardened: Vec<String> = original
            .lines()
            .map(|l| harden_ntfs_fstab_line(l, "/mnt/games").0)
            .collect();
        assert!(hardened[2].contains("fmask=0077"));
        assert!(hardened[2].contains("dmask=0077"));

        let reverted: Vec<String> = hardened
            .iter()
            .map(|l| revert_ntfs_fstab_line(l, "/mnt/games").0)
            .collect();
        assert_eq!(reverted[0], "# Comentario do usuario");
        assert_eq!(reverted[1], "UUID=AAA / ext4 defaults 0 1");
        assert!(!reverted[2].contains("fmask=0077"));
        assert!(!reverted[2].contains("dmask=0077"));
        assert!(reverted[2].contains("uid=1000,gid=1000,nofail"));
        assert_eq!(reverted[3], "UUID=NEWDISK /mnt/extra ext4 defaults 0 2");
    }

    #[test]
    fn x86_64_elf_header_check_rejects_wrong_arch_and_scripts() {
        let mut valid = [0u8; 20];
        valid[0..4].copy_from_slice(b"\x7fELF");
        valid[4] = 2; // 64-bit
        valid[5] = 1; // LE
        valid[18..20].copy_from_slice(&62u16.to_le_bytes()); // EM_X86_64
        assert!(is_valid_x86_64_elf_header(&valid));

        let mut arm64 = valid;
        arm64[18..20].copy_from_slice(&183u16.to_le_bytes()); // EM_AARCH64
        assert!(!is_valid_x86_64_elf_header(&arm64));
        assert!(!is_valid_x86_64_elf_header(b"\x7fELF\x01\x01"));
    }

    #[test]
    fn sha256_matches_nist_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
