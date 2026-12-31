//! Native user-space AppImage manager for Soberano (`soberano-sysup-rs`).
//!
//! Security & engineering invariants:
//! - Strictly user-space: refuses every mutating operation when `euid == 0` so the
//!   root `soberano-sysup-helper` binary can never run AppImage handling as root.
//! - Zero-execution metadata extraction: parses the ELF64/ELF32 header in pure Rust
//!   to compute the exact SquashFS payload offset and read `.upd_info`, then extracts
//!   only `.desktop` and icons via `unsquashfs` or `7z` inside a `0700` temp dir with
//!   strict canonical-path confinement (blocking symlink-escape attacks).
//! - Atomic updates with `.prev` rollback backup and optional SHA-256 verification.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_NONCE: AtomicU64 = AtomicU64::new(1);

fn create_unique_temp_file(base_path: &Path, tag: &str) -> Result<(PathBuf, File), String> {
    let parent = base_path
        .parent()
        .ok_or_else(|| format!("Caminho sem diretório pai: {}", base_path.display()))?;
    let name = base_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("appimage");
    for _ in 0..32 {
        let seq = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let cand = parent.join(format!(".{name}.{tag}.{}.{seq}.{nanos}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&cand)
        {
            Ok(f) => return Ok((cand, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Falha ao criar arquivo temporário exclusivo: {e}")),
        }
    }
    Err("Não foi possível alocar nome único para arquivo temporário.".to_string())
}

const DESKTOP_PREFIX: &str = "soberano-appimage-";
const ICON_PREFIX: &str = "soberano-appimage-";
const MAX_ELF_UPD_INFO: usize = 1024;
const MAX_ICON_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ElfAppImageInfo {
    pub is_type2: bool,
    pub elf_end: u64,
    pub has_squashfs: bool,
    pub upd_info: String,
    pub inferred_github_repo: String,
    pub inferred_asset_pattern: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExtractedMetadata {
    pub name: String,
    pub version: String,
    pub comment: String,
    pub categories: String,
    pub wm_class: String,
    pub mime_type: String,
    pub no_sandbox: bool,
    pub terminal: bool,
    pub extra_args: String,
    pub icon_bytes: Option<Vec<u8>>,
    pub icon_ext: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AppImageEntry {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub comment: String,
    pub categories: String,
    pub wm_class: String,
    pub mime_type: String,
    pub exec_path: PathBuf,
    pub desktop_path: PathBuf,
    pub icon_path: String,
    pub bin_symlink: Option<PathBuf>,
    pub no_sandbox: bool,
    pub wayland_flags: bool,
    pub extra_args: String,
    pub terminal: bool,
    pub github_repo: String,
    pub asset_pattern: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub installed_at: u64,
    pub managed_copy: bool,
}

impl AppImageEntry {
    pub(crate) fn prev_backup_path(&self) -> PathBuf {
        PathBuf::from(format!("{}.prev", self.exec_path.display()))
    }

    pub(crate) fn has_rollback(&self) -> bool {
        self.prev_backup_path().is_file()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AppImageRegistry {
    pub install_dir: PathBuf,
    pub apps: Vec<AppImageEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LooseAppImage {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    pub is_type2: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256_digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReleaseUpdate {
    pub slug: String,
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct IntegrateOptions {
    pub in_place: bool,
    pub custom_install_dir: Option<PathBuf>,
    pub create_bin_symlink: bool,
    pub github_repo_override: Option<String>,
    pub asset_pattern_override: Option<String>,
}

impl Default for IntegrateOptions {
    fn default() -> Self {
        Self {
            in_place: false,
            custom_install_dir: None,
            create_bin_symlink: false,
            github_repo_override: None,
            asset_pattern_override: None,
        }
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
}

fn config_home() -> PathBuf {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

fn data_home() -> PathBuf {
    std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"))
}

pub(crate) fn registry_path() -> PathBuf {
    config_home().join("soberano/appimages.toml")
}

pub(crate) fn default_install_dir() -> PathBuf {
    home_dir().join("Applications")
}

fn applications_dir() -> PathBuf {
    data_home().join("applications")
}

fn hicolor_icons_root() -> PathBuf {
    data_home().join("icons/hicolor")
}

fn local_bin_dir() -> PathBuf {
    home_dir().join(".local/bin")
}

pub(crate) fn effective_uid() -> u32 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                let mut parts = rest.split_whitespace();
                let _real = parts.next();
                if let Some(eff) = parts.next() {
                    if let Ok(uid) = eff.parse::<u32>() {
                        return uid;
                    }
                }
            }
        }
    }
    1000
}

pub(crate) fn ensure_not_root() -> Result<(), String> {
    if effective_uid() == 0 {
        return Err(
            "O gestor de AppImages roda exclusivamente em user-space (não execute como root)."
                .to_string(),
        );
    }
    Ok(())
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn human_size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_alphanumeric() {
            out.push(low);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "appimage".to_string()
    } else {
        out
    }
}

/// Derives a clean display title from an AppImage filename when no `.desktop` is present.
pub(crate) fn clean_name_from_filename(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("AppImage");
    let mut base = stem.to_string();
    for suffix in [
        "-linux-x86_64",
        "_linux_x86_64",
        "-x86_64",
        "_x86_64",
        "-amd64",
        "_amd64",
        "-linux",
        "_linux",
    ] {
        if let Some(idx) = base.to_ascii_lowercase().rfind(suffix) {
            base.truncate(idx);
        }
    }
    // Strip trailing semantic version like `-3.2.22` or `_v1.4.0`
    if let Some(idx) = base.rfind(|c| c == '-' || c == '_') {
        let tail = base[idx + 1..].trim_start_matches(['v', 'V']);
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '.') && tail.contains('.')
        {
            base.truncate(idx);
        }
    }
    let clean = base.replace(['_', '-'], " ").trim().to_string();
    if clean.is_empty() {
        stem.to_string()
    } else {
        clean
    }
}

pub(crate) fn validate_github_repo(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let cleaned = trimmed
        .strip_prefix("github:")
        .or_else(|| trimmed.strip_prefix("https://github.com/"))
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .unwrap_or(trimmed)
        .trim_matches('/');
    let mut parts = cleaned.split('/');
    let Some(owner) = parts.next() else {
        return Err("Formato GitHub inválido: use dono/repositorio.".to_string());
    };
    let Some(repo) = parts.next() else {
        return Err("Formato GitHub inválido: use dono/repositorio.".to_string());
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    let valid_part = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid_part(owner) || !valid_part(repo) {
        return Err("Repositório GitHub contém caracteres inválidos.".to_string());
    }
    Ok(format!("{owner}/{repo}"))
}

/// Parses standard AppImage `.upd_info` strings into `(github_repo, asset_pattern)`.
pub(crate) fn parse_upd_info(upd_info: &str) -> (String, String) {
    let parts: Vec<&str> = upd_info.trim().split('|').collect();
    if parts.len() >= 5 && parts[0].eq_ignore_ascii_case("gh-releases-zsync") {
        let repo_candidate = format!("{}/{}", parts[1], parts[2]);
        if let Ok(repo) = validate_github_repo(&repo_candidate) {
            let mut pat = parts[4].trim().to_string();
            if let Some(stripped) = pat.strip_suffix(".zsync") {
                pat = stripped.to_string();
            }
            if pat.is_empty() {
                pat = "*.AppImage".to_string();
            }
            return (repo, pat);
        }
    }
    (String::new(), String::new())
}

/// Pure-Rust ELF64/ELF32 header inspector for AppImages:
/// calculates the exact end of the ELF runtime (start of SquashFS) and extracts `.upd_info`.
pub(crate) fn inspect_elf_appimage(path: &Path) -> Result<ElfAppImageInfo, String> {
    let mut f = File::open(path)
        .map_err(|e| format!("Não foi possível abrir '{}': {e}", path.display()))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Falha ao ler metadados de '{}': {e}", path.display()))?
        .len();
    if file_len < 64 {
        return Err("Arquivo muito pequeno para ser um AppImage válido.".to_string());
    }

    let mut hdr = [0u8; 64];
    f.read_exact(&mut hdr)
        .map_err(|e| format!("Falha ao ler cabeçalho ELF: {e}"))?;
    if &hdr[0..4] != b"\x7fELF" {
        return Err("Arquivo não possui assinatura ELF válida (não é um AppImage Linux).".to_string());
    }

    let is_type2 = &hdr[8..11] == b"AI\x02";
    let ei_class = hdr[4];
    let ei_data = hdr[5];
    if ei_data != 1 {
        return Err("Apenas binários ELF little-endian são suportados.".to_string());
    }

    let (e_shoff, e_shentsize, e_shnum, e_shstrndx) = match ei_class {
        2 => {
            let shoff = u64::from_le_bytes(hdr[40..48].try_into().unwrap());
            let shentsize = u16::from_le_bytes(hdr[58..60].try_into().unwrap()) as u64;
            let shnum = u16::from_le_bytes(hdr[60..62].try_into().unwrap()) as u64;
            let shstrndx = u16::from_le_bytes(hdr[62..64].try_into().unwrap()) as u64;
            (shoff, shentsize, shnum, shstrndx)
        }
        1 => {
            let shoff = u32::from_le_bytes(hdr[32..36].try_into().unwrap()) as u64;
            let shentsize = u16::from_le_bytes(hdr[46..48].try_into().unwrap()) as u64;
            let shnum = u16::from_le_bytes(hdr[48..50].try_into().unwrap()) as u64;
            let shstrndx = u16::from_le_bytes(hdr[50..52].try_into().unwrap()) as u64;
            (shoff, shentsize, shnum, shstrndx)
        }
        _ => return Err("Classe ELF desconhecida.".to_string()),
    };

    let elf_end = e_shoff
        .checked_add(e_shentsize.saturating_mul(e_shnum))
        .unwrap_or(0);
    let mut has_squashfs = false;
    if elf_end > 0 && elf_end + 4 <= file_len {
        if f.seek(SeekFrom::Start(elf_end)).is_ok() {
            let mut sq = [0u8; 4];
            if f.read_exact(&mut sq).is_ok() {
                has_squashfs = &sq == b"hsqs" || &sq == b"sqsh";
            }
        }
    }

    let mut upd_info = String::new();
    if ei_class == 2
        && e_shentsize >= 64
        && e_shnum > 0
        && e_shnum <= 4096
        && e_shstrndx < e_shnum
        && elf_end <= file_len
    {
        if let Some((str_off, str_sz)) = read_elf64_section_range(&mut f, e_shoff, e_shentsize, e_shstrndx)
        {
            if str_off.saturating_add(str_sz) <= file_len && str_sz <= 512 * 1024 {
                let mut strtab = vec![0u8; str_sz as usize];
                if f.seek(SeekFrom::Start(str_off)).is_ok() && f.read_exact(&mut strtab).is_ok() {
                    for i in 0..e_shnum {
                        let sh_pos = e_shoff + i * e_shentsize;
                        if f.seek(SeekFrom::Start(sh_pos)).is_err() {
                            break;
                        }
                        let mut sh = [0u8; 64];
                        if f.read_exact(&mut sh).is_err() {
                            break;
                        }
                        let name_off = u32::from_le_bytes(sh[0..4].try_into().unwrap()) as usize;
                        if name_off < strtab.len() {
                            let rest = &strtab[name_off..];
                            let nul = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                            if &rest[..nul] == b".upd_info" {
                                let sec_off = u64::from_le_bytes(sh[24..32].try_into().unwrap());
                                let sec_sz = u64::from_le_bytes(sh[32..40].try_into().unwrap());
                                if sec_off.saturating_add(sec_sz) <= file_len && sec_sz > 0 {
                                    let to_read = (sec_sz as usize).min(MAX_ELF_UPD_INFO);
                                    let mut buf = vec![0u8; to_read];
                                    if f.seek(SeekFrom::Start(sec_off)).is_ok()
                                        && f.read_exact(&mut buf).is_ok()
                                    {
                                        let nul2 =
                                            buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                                        upd_info = String::from_utf8_lossy(&buf[..nul2])
                                            .trim()
                                            .to_string();
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let (inferred_github_repo, inferred_asset_pattern) = parse_upd_info(&upd_info);

    Ok(ElfAppImageInfo {
        is_type2,
        elf_end,
        has_squashfs,
        upd_info,
        inferred_github_repo,
        inferred_asset_pattern,
    })
}

fn read_elf64_section_range(
    f: &mut File,
    e_shoff: u64,
    e_shentsize: u64,
    idx: u64,
) -> Option<(u64, u64)> {
    let pos = e_shoff.checked_add(idx.checked_mul(e_shentsize)?)?;
    f.seek(SeekFrom::Start(pos)).ok()?;
    let mut sh = [0u8; 64];
    f.read_exact(&mut sh).ok()?;
    let off = u64::from_le_bytes(sh[24..32].try_into().unwrap());
    let sz = u64::from_le_bytes(sh[32..40].try_into().unwrap());
    Some((off, sz))
}

fn command_exists(name: &str) -> bool {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path_var).any(|dir| {
        let cand = dir.join(name);
        cand.is_file()
            && fs::metadata(&cand)
                .map(|m| (m.permissions().mode() & 0o111) != 0)
                .unwrap_or(false)
    })
}

fn make_private_temp_dir(tag: &str) -> Result<TempDirGuard, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "soberano-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar pasta temporária: {e}"))?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    Ok(TempDirGuard(dir))
}

/// Safely reads an extracted icon file only if its canonical path stays strictly inside `root_canon`.
fn read_confined_icon(root_canon: &Path, candidate: &Path) -> Option<(Vec<u8>, String)> {
    let canon = fs::canonicalize(candidate).ok()?;
    if !canon.starts_with(root_canon) || !canon.is_file() {
        return None;
    }
    let meta = fs::metadata(&canon).ok()?;
    if meta.len() == 0 || meta.len() as usize > MAX_ICON_BYTES {
        return None;
    }
    let bytes = fs::read(&canon).ok()?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((bytes, "png".to_string()));
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]);
    if head.contains("<svg") || head.contains("<?xml") {
        return Some((bytes, "svg".to_string()));
    }
    None
}

/// Extracts `.desktop` metadata and the highest-resolution PNG/SVG icon from an AppImage
/// WITHOUT executing the AppImage binary and WITHOUT requiring FUSE.
pub(crate) fn extract_metadata_safe(
    path: &Path,
    elf: &ElfAppImageInfo,
) -> ExtractedMetadata {
    let mut meta = ExtractedMetadata {
        name: clean_name_from_filename(path),
        categories: "Utility;".to_string(),
        ..Default::default()
    };

    let Ok(tmp_guard) = make_private_temp_dir("appimage-ext") else {
        return meta;
    };
    let tmp = &tmp_guard.0;

    let mut extracted = false;
    if elf.has_squashfs && elf.elf_end > 0 && command_exists("unsquashfs") {
        let off = elf.elf_end.to_string();
        let st = Command::new("unsquashfs")
            .args([
                "-o",
                &off,
                "-d",
                &tmp.to_string_lossy(),
                "-f",
                "-no-progress",
                "-n",
            ])
            .arg(path)
            .args(["*.desktop", ".DirIcon", "*.png", "*.svg", "usr/share/icons"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if st.map(|s| s.success()).unwrap_or(false) {
            extracted = true;
        }
    }

    if !extracted && command_exists("7z") {
        let out_arg = format!("-o{}", tmp.display());
        let _ = Command::new("7z")
            .args(["x", "-y", &out_arg])
            .arg(path)
            .args([
                "*.desktop",
                ".DirIcon",
                "*.png",
                "*.svg",
                "usr/share/icons/*",
                "usr/share/applications/*.desktop",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    let Ok(root_canon) = fs::canonicalize(tmp) else {
        return meta;
    };

    // 1. Parse embedded .desktop file (prefer root-level *.desktop, fallback usr/share/applications)
    let mut desktop_file: Option<PathBuf> = None;
    if let Ok(rd) = fs::read_dir(tmp) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
                if let Ok(c) = fs::canonicalize(&p) {
                    if c.starts_with(&root_canon) && c.is_file() {
                        desktop_file = Some(c);
                        break;
                    }
                }
            }
        }
    }
    if desktop_file.is_none() {
        let fallback_dir = tmp.join("usr/share/applications");
        if let Ok(rd) = fs::read_dir(fallback_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
                    if let Ok(c) = fs::canonicalize(&p) {
                        if c.starts_with(&root_canon) && c.is_file() {
                            desktop_file = Some(c);
                            break;
                        }
                    }
                }
            }
        }
    }

    let mut icon_hint = String::new();
    if let Some(df) = desktop_file {
        if let Ok(raw) = fs::read_to_string(&df) {
            let parsed = parse_embedded_desktop(&raw);
            if !parsed.name.is_empty() {
                meta.name = parsed.name;
            }
            if !parsed.version.is_empty() {
                meta.version = parsed.version;
            }
            if !parsed.comment.is_empty() {
                meta.comment = parsed.comment;
            }
            if !parsed.categories.is_empty() {
                meta.categories = parsed.categories;
            }
            if !parsed.wm_class.is_empty() {
                meta.wm_class = parsed.wm_class;
            }
            if !parsed.mime_type.is_empty() {
                meta.mime_type = parsed.mime_type;
            }
            meta.no_sandbox = parsed.no_sandbox;
            meta.terminal = parsed.terminal;
            meta.extra_args = parsed.extra_args;
            icon_hint = parsed.icon_name;
        }
    }

    // 2. Resolve highest-quality confined icon (PNG or SVG)
    let mut candidates: Vec<PathBuf> = vec![tmp.join(".DirIcon")];
    if !icon_hint.is_empty() {
        let clean_hint = Path::new(&icon_hint)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&icon_hint);
        candidates.push(tmp.join(format!("{clean_hint}.svg")));
        candidates.push(tmp.join(format!("{clean_hint}.png")));
        candidates.push(tmp.join(clean_hint));
        for sz in ["scalable", "512x512", "256x256", "128x128", "64x64"] {
            candidates.push(
                tmp.join("usr/share/icons/hicolor")
                    .join(sz)
                    .join("apps")
                    .join(format!("{clean_hint}.svg")),
            );
            candidates.push(
                tmp.join("usr/share/icons/hicolor")
                    .join(sz)
                    .join("apps")
                    .join(format!("{clean_hint}.png")),
            );
        }
    }
    if let Ok(rd) = fs::read_dir(tmp) {
        for ent in rd.flatten() {
            let p = ent.path();
            if matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("svg") | Some("png")
            ) {
                candidates.push(p);
            }
        }
    }

    for cand in candidates {
        if let Some((bytes, ext)) = read_confined_icon(&root_canon, &cand) {
            meta.icon_bytes = Some(bytes);
            meta.icon_ext = ext;
            break;
        }
    }

    // Fallback: scan hicolor directory for largest png/svg if hint didn't match filename
    if meta.icon_bytes.is_none() {
        let mut best: Option<(u64, Vec<u8>, String)> = None;
        collect_best_icon_recursive(&root_canon, &tmp.join("usr/share/icons"), 0, &mut best);
        if let Some((_, bytes, ext)) = best {
            meta.icon_bytes = Some(bytes);
            meta.icon_ext = ext;
        }
    }

    meta
}

fn collect_best_icon_recursive(
    root_canon: &Path,
    dir: &Path,
    depth: usize,
    best: &mut Option<(u64, Vec<u8>, String)>,
) {
    if depth > 5 || !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() && !p.is_symlink() {
            collect_best_icon_recursive(root_canon, &p, depth + 1, best);
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("svg") | Some("png")
        ) {
            if let Some((bytes, ext)) = read_confined_icon(root_canon, &p) {
                let score = if ext == "svg" {
                    10_000_000 + bytes.len() as u64
                } else {
                    bytes.len() as u64
                };
                if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                    *best = Some((score, bytes, ext));
                }
            }
        }
    }
}

#[derive(Default)]
struct ParsedDesktop {
    name: String,
    version: String,
    comment: String,
    categories: String,
    wm_class: String,
    mime_type: String,
    icon_name: String,
    no_sandbox: bool,
    terminal: bool,
    extra_args: String,
}

fn parse_embedded_desktop(raw: &str) -> ParsedDesktop {
    let mut out = ParsedDesktop::default();
    let mut in_main = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_main = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Name" => out.name = val.to_string(),
            "X-AppImage-Version" | "Version" if out.version.is_empty() => {
                if key == "X-AppImage-Version" || val != "1.0" {
                    out.version = val.to_string();
                }
            }
            "Comment" => out.comment = val.to_string(),
            "Categories" => out.categories = val.to_string(),
            "StartupWMClass" => out.wm_class = val.to_string(),
            "MimeType" => out.mime_type = val.to_string(),
            "Icon" => out.icon_name = val.to_string(),
            "Terminal" => out.terminal = val.eq_ignore_ascii_case("true"),
            "Exec" => {
                if val.contains("--no-sandbox") {
                    out.no_sandbox = true;
                }
                for ph in ["%U", "%u", "%F", "%f"] {
                    if val.split_whitespace().any(|tok| tok == ph) {
                        out.extra_args = ph.to_string();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn compute_sha256_checked(path: &Path) -> Result<String, String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| format!("Falha ao executar sha256sum: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "sha256sum retornou erro ({}) para {}",
            out.status,
            path.display()
        ));
    }
    let hex = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(hex)
    } else {
        Err(format!("Saída SHA-256 inválida para {}", path.display()))
    }
}

fn has_parent_dir_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
}

fn is_forbidden_system_or_sensitive_path(path: &Path) -> bool {
    const SYSTEM_PREFIXES: &[&str] = &[
        "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/proc", "/sys", "/dev",
        "/var", "/root",
    ];
    for pref in SYSTEM_PREFIXES {
        if path.starts_with(pref) {
            return true;
        }
    }
    let home = home_dir();
    let sensitive_dirs = [
        home.join(".ssh"),
        home.join(".gnupg"),
        config_home().join("soberano"),
    ];
    for s in sensitive_dirs {
        if path == s || path.starts_with(&s) {
            return true;
        }
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if matches!(
            name,
            ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".xinitrc" | "passwd" | "shadow"
        ) {
            return true;
        }
    }
    false
}

/// Validates a registry `exec_path` before executing, updating, rolling back, or deleting.
pub(crate) fn validate_registered_exec_path(
    exec_path: &Path,
    install_dir: &Path,
    managed_copy: bool,
    must_exist: bool,
) -> Result<PathBuf, String> {
    if !exec_path.is_absolute() || has_parent_dir_component(exec_path) {
        return Err(format!(
            "Caminho de AppImage inválido no registro: '{}'",
            exec_path.display()
        ));
    }
    if is_forbidden_system_or_sensitive_path(exec_path) {
        return Err(format!(
            "Caminho bloqueado por segurança no registro: '{}'",
            exec_path.display()
        ));
    }
    let file_name = exec_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nome de arquivo inválido no registro.".to_string())?;
    if !file_name.to_ascii_lowercase().ends_with(".appimage") {
        return Err(format!(
            "Arquivo registrado não tem extensão .AppImage: '{}'",
            exec_path.display()
        ));
    }
    let parent = exec_path
        .parent()
        .ok_or_else(|| "Diretório pai ausente no registro.".to_string())?;
    let parent_canon = fs::canonicalize(parent).map_err(|e| {
        format!(
            "Diretório do AppImage inacessível '{}': {e}",
            parent.display()
        )
    })?;
    if is_forbidden_system_or_sensitive_path(&parent_canon) {
        return Err(format!(
            "Diretório canônico bloqueado por segurança: '{}'",
            parent_canon.display()
        ));
    }
    if managed_copy {
        let install_canon = fs::canonicalize(install_dir)
            .unwrap_or_else(|_| install_dir.to_path_buf());
        if !parent_canon.starts_with(&install_canon) {
            return Err(format!(
                "AppImage gerenciado fora da pasta configurada ('{}' não está em '{}').",
                parent_canon.display(),
                install_canon.display()
            ));
        }
    }
    let resolved = parent_canon.join(file_name);
    if is_forbidden_system_or_sensitive_path(&resolved) {
        return Err(format!(
            "Caminho resolvido bloqueado por segurança: '{}'",
            resolved.display()
        ));
    }
    match fs::symlink_metadata(&resolved) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!(
                    "Recusando operar em symlink ou não-arquivo no registro: '{}'",
                    resolved.display()
                ));
            }
        }
        Err(_) if must_exist => {
            return Err(format!("Binário ausente em '{}'.", resolved.display()));
        }
        Err(_) => {}
    }
    Ok(resolved)
}

/// Validates a registry `.desktop` path strictly inside `~/.local/share/applications/soberano-appimage-*.desktop`.
pub(crate) fn validate_registered_desktop_path(
    desktop_path: &Path,
    slug: &str,
) -> Result<PathBuf, String> {
    if !desktop_path.is_absolute() || has_parent_dir_component(desktop_path) {
        return Err(format!(
            "Caminho .desktop inválido no registro: '{}'",
            desktop_path.display()
        ));
    }
    let fname = desktop_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nome de arquivo .desktop inválido.".to_string())?;
    let expected = format!("{DESKTOP_PREFIX}{slug}.desktop");
    if fname != expected
        && !(fname.starts_with(DESKTOP_PREFIX) && fname.ends_with(".desktop"))
    {
        return Err(format!(
            "Arquivo .desktop fora do padrão gerenciado: '{fname}'"
        ));
    }
    let apps_dir = applications_dir();
    let apps_canon = fs::canonicalize(&apps_dir).unwrap_or(apps_dir);
    let parent = desktop_path
        .parent()
        .ok_or_else(|| "Diretório pai de .desktop ausente.".to_string())?;
    let parent_canon = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    if parent_canon != apps_canon {
        return Err(format!(
            "Arquivo .desktop fora de '{}': '{}'",
            apps_canon.display(),
            desktop_path.display()
        ));
    }
    let safe_path = apps_canon.join(fname);
    if let Ok(meta) = fs::symlink_metadata(&safe_path) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Recusando operar em symlink .desktop: '{}'",
                safe_path.display()
            ));
        }
    }
    Ok(safe_path)
}

/// Validates a registry `~/.local/bin/<slug>` symlink strictly inside `~/.local/bin`.
pub(crate) fn validate_registered_bin_symlink(sym: &Path) -> Result<PathBuf, String> {
    if !sym.is_absolute() || has_parent_dir_component(sym) {
        return Err(format!("Symlink inválido no registro: '{}'", sym.display()));
    }
    let fname = sym
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nome de symlink inválido.".to_string())?;
    let bin_dir = local_bin_dir();
    let bin_canon = fs::canonicalize(&bin_dir).unwrap_or(bin_dir);
    let parent = sym
        .parent()
        .ok_or_else(|| "Diretório pai do symlink ausente.".to_string())?;
    let parent_canon = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    if parent_canon != bin_canon {
        return Err(format!(
            "Symlink fora de ~/.local/bin: '{}'",
            sym.display()
        ));
    }
    let safe = bin_canon.join(fname);
    let meta = fs::symlink_metadata(&safe)
        .map_err(|_| format!("Symlink ausente: '{}'", safe.display()))?;
    if !meta.file_type().is_symlink() {
        return Err(format!(
            "Recusando remover arquivo comum em ~/.local/bin (não é symlink): '{}'",
            safe.display()
        ));
    }
    Ok(safe)
}

/// Validates a user-configured AppImage install directory uniformly before creating or saving it.
pub(crate) fn validate_install_dir(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_absolute() || has_parent_dir_component(dir) {
        return Err(format!(
            "Diretório de instalação inválido (exige caminho absoluto sem '..'): '{}'",
            dir.display()
        ));
    }
    if is_forbidden_system_or_sensitive_path(dir) {
        return Err(format!(
            "Diretório de instalação bloqueado por segurança: '{}'",
            dir.display()
        ));
    }
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "Diretório de instalação não pode ser symlink ou arquivo: '{}'",
                dir.display()
            ));
        }
    }
    Ok(dir.to_path_buf())
}

/// Parses an HTTP `Location:` header from raw response headers produced by `curl -D`.
pub(crate) fn extract_redirect_location(headers: &str) -> Option<String> {
    let mut loc: Option<String> = None;
    for line in headers.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("location") {
                let target = v.trim();
                if !target.is_empty() && !target.chars().any(|c| c.is_control()) {
                    loc = Some(target.to_string());
                }
            }
        }
    }
    loc
}

fn resolve_redirect_url(base_url: &str, location: &str) -> Result<String, String> {
    let trimmed = location.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return Ok(trimmed.to_string());
    }
    if trimmed.starts_with('/') {
        let rest = base_url
            .strip_prefix("https://")
            .ok_or_else(|| "URL base inválida para redirecionamento.".to_string())?;
        let authority = rest.split('/').next().unwrap_or(rest);
        return Ok(format!("https://{authority}{trimmed}"));
    }
    Err(format!("Cabeçalho Location não suportado: '{location}'"))
}

/// Downloads a GitHub release asset **without `curl -L`**, manually inspecting every HTTP redirect
/// hop and validating each host against `validate_github_download_url` (HTTPS-only allowlist).
fn download_github_release_checked(
    initial_url: &str,
    expected_repo: &str,
    out_path: &Path,
    timeout_secs: u32,
) -> Result<String, String> {
    const MAX_REDIRECTS: usize = 5;
    let mut current_url = initial_url.trim().to_string();

    for hop in 0..=MAX_REDIRECTS {
        validate_github_download_url(&current_url, expected_repo)?;
        let (hdr_path, hdr_file) = create_unique_temp_file(out_path, "hdr")?;
        drop(hdr_file);

        let out = Command::new("curl")
            .args([
                "-fsS",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--max-time",
                &timeout_secs.to_string(),
                "-D",
            ])
            .arg(&hdr_path)
            .args([
                "-H",
                "User-Agent: Soberano-SysUp/1.0",
                "-w",
                "%{http_code}",
                "-o",
            ])
            .arg(out_path)
            .arg(&current_url)
            .output();

        let headers = fs::read_to_string(&hdr_path).unwrap_or_default();
        let _ = fs::remove_file(&hdr_path);

        let out = out.map_err(|e| format!("Falha ao executar curl: {e}"))?;
        let code_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let code: u16 = code_str.parse().unwrap_or(0);

        if (200..300).contains(&code) && out.status.success() {
            return Ok(current_url);
        }
        if matches!(code, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err("Excesso de redirecionamentos ao baixar release do GitHub.".to_string());
            }
            let loc = extract_redirect_location(&headers)
                .ok_or_else(|| format!("Redirecionamento HTTP {code} sem cabeçalho Location."))?;
            let next_url = resolve_redirect_url(&current_url, &loc)?;
            validate_github_download_url(&next_url, expected_repo)?;
            current_url = next_url;
            continue;
        }
        let err_tail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err_tail.is_empty() {
            format!("Falha HTTP {code} ao baixar '{current_url}'.")
        } else {
            format!("Falha HTTP {code} ao baixar '{current_url}': {err_tail}")
        });
    }
    Err("Redirecionamento excedido ao baixar release.".to_string())
}

/// Validates that a release asset download URL strictly points to an official GitHub HTTPS release host.
pub(crate) fn validate_github_download_url(url: &str, expected_repo: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("URL de download bloqueada (exige HTTPS limpo).".to_string());
    }
    let rest = &trimmed["https://".len()..];
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return Err("URL de download sem caminho de release.".to_string()),
    };
    if authority.contains('@') || authority.contains(':') {
        return Err("URL de download com autoridade/porta não permitida.".to_string());
    }
    let host = authority.to_ascii_lowercase();
    match host.as_str() {
        "github.com" => {
            let repo_clean = validate_github_repo(expected_repo)?;
            if repo_clean.is_empty() {
                return Err("Repositório GitHub ausente para validar URL.".to_string());
            }
            let expected_prefix = format!("/{}/releases/download/", repo_clean.to_ascii_lowercase());
            if !path.to_ascii_lowercase().starts_with(&expected_prefix) {
                return Err(format!(
                    "URL de download não pertence às releases oficiais de {repo_clean}."
                ));
            }
            Ok(())
        }
        "objects.githubusercontent.com"
        | "release-assets.githubusercontent.com"
        | "github-releases.githubusercontent.com" => Ok(()),
        _ => Err(format!(
            "Host de download não autorizado para AppImage: '{host}'"
        )),
    }
}

/// Parses standard `SHA256SUMS` / `<asset>.sha256` files and returns the 64-hex SHA-256 matching `asset_name`.
pub(crate) fn extract_sha256_from_checksums(body: &str, asset_name: &str) -> Option<String> {
    let target_lower = asset_name.to_ascii_lowercase();
    let mut single_line_hex: Option<String> = None;
    let mut non_empty_lines = 0usize;
    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        non_empty_lines += 1;
        let mut parts = line.split_whitespace();
        let Some(first) = parts.next() else { continue };
        let hex = first.trim_start_matches("sha256:").to_ascii_lowercase();
        if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if let Some(rest_name) = parts.next() {
            let cleaned = rest_name
                .trim_start_matches('*')
                .rsplit('/')
                .next()
                .unwrap_or(rest_name)
                .to_ascii_lowercase();
            if cleaned == target_lower {
                return Some(hex);
            }
        } else {
            single_line_hex = Some(hex);
        }
    }
    if non_empty_lines == 1 {
        single_line_hex
    } else {
        None
    }
}

fn find_companion_checksum_asset<'a>(
    assets: &'a [ReleaseAsset],
    target_name: &str,
) -> Option<&'a ReleaseAsset> {
    let t_low = target_name.to_ascii_lowercase();
    let exact_names = [
        format!("{t_low}.sha256"),
        format!("{t_low}.sha256sum"),
        format!("{t_low}.sha256.txt"),
    ];
    if let Some(a) = assets
        .iter()
        .find(|a| exact_names.contains(&a.name.to_ascii_lowercase()))
    {
        return Some(a);
    }
    assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        matches!(
            n.as_str(),
            "sha256sums"
                | "sha256sums.txt"
                | "checksums.txt"
                | "checksums-sha256.txt"
                | "sha256.txt"
        )
    })
}

fn fetch_companion_sha256(
    assets: &[ReleaseAsset],
    asset_name: &str,
    repo: &str,
) -> Option<String> {
    let csum = find_companion_checksum_asset(assets, asset_name)?;
    if csum.size > 512 * 1024 {
        return None;
    }
    let tmp = make_private_temp_dir("csum").ok()?;
    let out_file = tmp.0.join("sums.txt");
    download_github_release_checked(&csum.download_url, repo, &out_file, 15).ok()?;
    let len = fs::metadata(&out_file).ok()?.len();
    if len > 512 * 1024 {
        return None;
    }
    let body = fs::read_to_string(&out_file).ok()?;
    extract_sha256_from_checksums(&body, asset_name)
}

fn toml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn toml_unescape(raw: &str) -> String {
    let s = raw.trim();
    if !(s.starts_with('"') && s.ends_with('"') && s.len() >= 2) {
        return s.trim_matches('\'').to_string();
    }
    let inner = &s[1..s.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn render_registry_toml(reg: &AppImageRegistry) -> String {
    let mut out = String::new();
    out.push_str("# Soberano AppImage Manager Registry (~/.config/soberano/appimages.toml)\n");
    out.push_str(&format!(
        "install_dir = {}\n",
        toml_escape(&reg.install_dir.to_string_lossy())
    ));
    for app in &reg.apps {
        out.push_str("\n[[app]]\n");
        out.push_str(&format!("slug = {}\n", toml_escape(&app.slug)));
        out.push_str(&format!("name = {}\n", toml_escape(&app.name)));
        out.push_str(&format!("version = {}\n", toml_escape(&app.version)));
        out.push_str(&format!("comment = {}\n", toml_escape(&app.comment)));
        out.push_str(&format!("categories = {}\n", toml_escape(&app.categories)));
        out.push_str(&format!("wm_class = {}\n", toml_escape(&app.wm_class)));
        out.push_str(&format!("mime_type = {}\n", toml_escape(&app.mime_type)));
        out.push_str(&format!(
            "exec_path = {}\n",
            toml_escape(&app.exec_path.to_string_lossy())
        ));
        out.push_str(&format!(
            "desktop_path = {}\n",
            toml_escape(&app.desktop_path.to_string_lossy())
        ));
        out.push_str(&format!("icon_path = {}\n", toml_escape(&app.icon_path)));
        let sym = app
            .bin_symlink
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        out.push_str(&format!("bin_symlink = {}\n", toml_escape(&sym)));
        out.push_str(&format!("no_sandbox = {}\n", app.no_sandbox));
        out.push_str(&format!("wayland_flags = {}\n", app.wayland_flags));
        out.push_str(&format!("extra_args = {}\n", toml_escape(&app.extra_args)));
        out.push_str(&format!("terminal = {}\n", app.terminal));
        out.push_str(&format!(
            "github_repo = {}\n",
            toml_escape(&app.github_repo)
        ));
        out.push_str(&format!(
            "asset_pattern = {}\n",
            toml_escape(&app.asset_pattern)
        ));
        out.push_str(&format!("sha256 = {}\n", toml_escape(&app.sha256)));
        out.push_str(&format!("size_bytes = {}\n", app.size_bytes));
        out.push_str(&format!("installed_at = {}\n", app.installed_at));
        out.push_str(&format!("managed_copy = {}\n", app.managed_copy));
    }
    out
}

pub(crate) fn parse_registry_toml(raw: &str) -> AppImageRegistry {
    let mut reg = AppImageRegistry {
        install_dir: default_install_dir(),
        apps: Vec::new(),
    };
    let mut cur: Option<BTreeMap<String, String>> = None;

    let flush = |map: BTreeMap<String, String>, apps: &mut Vec<AppImageEntry>| {
        let slug = map.get("slug").cloned().unwrap_or_default();
        let exec_path = map.get("exec_path").cloned().unwrap_or_default();
        if slug.is_empty() || exec_path.is_empty() {
            return;
        }
        let bin_sym = map
            .get("bin_symlink")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        apps.push(AppImageEntry {
            slug: slug.clone(),
            name: map
                .get("name")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| slug.clone()),
            version: map.get("version").cloned().unwrap_or_default(),
            comment: map.get("comment").cloned().unwrap_or_default(),
            categories: map
                .get("categories")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Utility;".to_string()),
            wm_class: map.get("wm_class").cloned().unwrap_or_default(),
            mime_type: map.get("mime_type").cloned().unwrap_or_default(),
            exec_path: PathBuf::from(exec_path),
            desktop_path: PathBuf::from(
                map.get("desktop_path")
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        applications_dir()
                            .join(format!("{DESKTOP_PREFIX}{slug}.desktop"))
                            .to_string_lossy()
                            .to_string()
                    }),
            ),
            icon_path: map
                .get("icon_path")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "application-x-executable".to_string()),
            bin_symlink: bin_sym,
            no_sandbox: map.get("no_sandbox").map(|v| v == "true").unwrap_or(false),
            wayland_flags: map
                .get("wayland_flags")
                .map(|v| v == "true")
                .unwrap_or(false),
            extra_args: map.get("extra_args").cloned().unwrap_or_default(),
            terminal: map.get("terminal").map(|v| v == "true").unwrap_or(false),
            github_repo: map.get("github_repo").cloned().unwrap_or_default(),
            asset_pattern: map.get("asset_pattern").cloned().unwrap_or_default(),
            sha256: map.get("sha256").cloned().unwrap_or_default(),
            size_bytes: map
                .get("size_bytes")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            installed_at: map
                .get("installed_at")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            managed_copy: map
                .get("managed_copy")
                .map(|v| v == "true")
                .unwrap_or(true),
        });
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "[[app]]" {
            if let Some(prev) = cur.take() {
                flush(prev, &mut reg.apps);
            }
            cur = Some(BTreeMap::new());
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_string();
        let val = toml_unescape(v);
        if let Some(map) = cur.as_mut() {
            map.insert(key, val);
        } else if key == "install_dir" && !val.is_empty() {
            reg.install_dir = PathBuf::from(val);
        }
    }
    if let Some(last) = cur.take() {
        flush(last, &mut reg.apps);
    }
    reg
}

pub(crate) fn load_registry() -> AppImageRegistry {
    match fs::read_to_string(registry_path()) {
        Ok(raw) => parse_registry_toml(&raw),
        Err(_) => AppImageRegistry {
            install_dir: default_install_dir(),
            apps: Vec::new(),
        },
    }
}

pub(crate) fn save_registry(reg: &AppImageRegistry) -> Result<(), String> {
    ensure_not_root()?;
    let path = registry_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, render_registry_toml(reg))
        .map_err(|e| format!("Falha ao gravar registro: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Falha ao atualizar registro: {e}")
    })
}

fn quote_desktop_exec_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace(['\n', '\r'], "");
    let needs_quote = s
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\\' | '$' | '`' | '\'' | ';' | '&' | '|'));
    if !needs_quote {
        return s;
    }
    let mut out = String::with_capacity(s.len() + 4);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(crate) fn render_desktop_entry(app: &AppImageEntry) -> String {
    let exec_quoted = quote_desktop_exec_path(&app.exec_path);
    let mut cmd_parts: Vec<String> = Vec::new();
    if app.wayland_flags {
        cmd_parts.push("env".to_string());
        cmd_parts.push("ELECTRON_OZONE_PLATFORM_HINT=auto".to_string());
        cmd_parts.push("SDL_VIDEODRIVER=wayland".to_string());
    }
    cmd_parts.push(exec_quoted);
    if app.no_sandbox {
        cmd_parts.push("--no-sandbox".to_string());
    }
    let extra = app.extra_args.replace(['\n', '\r'], "");
    if !extra.trim().is_empty() {
        cmd_parts.push(extra.trim().to_string());
    }

    let mut out = String::new();
    out.push_str("[Desktop Entry]\n");
    out.push_str("Type=Application\n");
    out.push_str(&format!("Name={}\n", app.name.replace(['\n', '\r'], "")));
    if !app.comment.trim().is_empty() {
        out.push_str(&format!(
            "Comment={}\n",
            app.comment.replace(['\n', '\r'], "")
        ));
    }
    out.push_str(&format!("Exec={}\n", cmd_parts.join(" ")));
    out.push_str(&format!(
        "TryExec={}\n",
        app.exec_path.to_string_lossy().replace(['\n', '\r'], "")
    ));
    out.push_str(&format!(
        "Icon={}\n",
        app.icon_path.replace(['\n', '\r'], "")
    ));
    out.push_str(&format!(
        "Terminal={}\n",
        if app.terminal { "true" } else { "false" }
    ));
    let cats = if app.categories.trim().is_empty() {
        "Utility;"
    } else {
        app.categories.trim()
    };
    out.push_str(&format!("Categories={}\n", cats.replace(['\n', '\r'], "")));
    if !app.wm_class.trim().is_empty() {
        out.push_str(&format!(
            "StartupWMClass={}\n",
            app.wm_class.replace(['\n', '\r'], "")
        ));
    }
    if !app.mime_type.trim().is_empty() {
        out.push_str(&format!(
            "MimeType={}\n",
            app.mime_type.replace(['\n', '\r'], "")
        ));
    }
    out.push_str("X-Soberano-AppImage=true\n");
    out.push_str(&format!("X-Soberano-AppImage-Slug={}\n", app.slug));
    if !app.version.trim().is_empty() {
        out.push_str(&format!(
            "X-AppImage-Version={}\n",
            app.version.replace(['\n', '\r'], "")
        ));
    }
    out
}

fn write_icon_file(slug: &str, bytes: &[u8], ext: &str) -> Result<String, String> {
    let sub = if ext == "svg" {
        "scalable/apps"
    } else {
        "256x256/apps"
    };
    let dir = hicolor_icons_root().join(sub);
    fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar {}: {e}", dir.display()))?;
    let icon_file = dir.join(format!("{ICON_PREFIX}{slug}.{ext}"));
    fs::write(&icon_file, bytes).map_err(|e| format!("Falha ao salvar ícone: {e}"))?;
    Ok(icon_file.to_string_lossy().to_string())
}

fn refresh_desktop_caches() {
    let apps = applications_dir();
    let icons = hicolor_icons_root();
    std::thread::spawn(move || {
        let _ = Command::new("update-desktop-database")
            .arg(&apps)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("gtk-update-icon-cache")
            .args(["-q", "-t", "-f"])
            .arg(&icons)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn sync_bin_symlink(app: &mut AppImageEntry, enable: bool) -> Result<(), String> {
    let link_path = local_bin_dir().join(&app.slug);
    if enable {
        fs::create_dir_all(local_bin_dir())
            .map_err(|e| format!("Falha ao criar ~/.local/bin: {e}"))?;
        if link_path.is_symlink() {
            let _ = fs::remove_file(&link_path);
        } else if link_path.exists() {
            return Err(format!(
                "Já existe um arquivo regular em '{}' (symlink não sobrescrito).",
                link_path.display()
            ));
        }
        symlink(&app.exec_path, &link_path)
            .map_err(|e| format!("Falha ao criar symlink em ~/.local/bin: {e}"))?;
        app.bin_symlink = Some(link_path);
    } else if let Some(existing) = app.bin_symlink.take() {
        if existing.is_symlink() {
            let _ = fs::remove_file(&existing);
        }
    }
    Ok(())
}

fn move_or_copy_verified(src: &Path, dst: &Path) -> Result<(), String> {
    if src == dst {
        return Ok(());
    }
    if let (Ok(sc), Ok(dc)) = (fs::canonicalize(src), fs::canonicalize(dst)) {
        if sc == dc {
            return Ok(());
        }
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório '{}': {e}", parent.display()))?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let (tmp_dst, mut dst_f) = create_unique_temp_file(dst, "copy")?;
    let mut src_f = File::open(src).map_err(|e| {
        let _ = fs::remove_file(&tmp_dst);
        format!("Falha ao abrir origem '{}': {e}", src.display())
    })?;
    let expected = src_f.metadata().map(|m| m.len()).unwrap_or(0);
    let copied = std::io::copy(&mut src_f, &mut dst_f).map_err(|e| {
        let _ = fs::remove_file(&tmp_dst);
        format!("Falha ao copiar AppImage para '{}': {e}", dst.display())
    })?;
    drop(dst_f);
    if copied != expected || expected == 0 {
        let _ = fs::remove_file(&tmp_dst);
        return Err("Verificação de tamanho falhou ao copiar o AppImage.".to_string());
    }
    fs::rename(&tmp_dst, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp_dst);
        format!("Falha ao finalizar cópia: {e}")
    })?;
    let _ = fs::remove_file(src);
    Ok(())
}

/// Integrates an `.AppImage` into the Soberano desktop (`appimages.toml`, `.desktop`, icon, `+x`).
pub(crate) fn integrate_appimage(
    source_path: &Path,
    opts: IntegrateOptions,
) -> Result<AppImageEntry, String> {
    ensure_not_root()?;
    if !source_path.is_file() {
        return Err(format!("Arquivo não encontrado: {}", source_path.display()));
    }

    let elf = inspect_elf_appimage(source_path)?;
    let meta = extract_metadata_safe(source_path, &elf);

    let mut reg = load_registry();
    let install_base = validate_install_dir(
        opts.custom_install_dir
            .as_deref()
            .unwrap_or(&reg.install_dir),
    )?;

    let base_slug = sanitize_slug(&meta.name);
    let src_canon = fs::canonicalize(source_path).unwrap_or_else(|_| source_path.to_path_buf());

    // Re-integrate cleanly if the exact same AppImage or slug is already managed
    let existing_idx = reg.apps.iter().position(|a| {
        a.slug == base_slug
            || fs::canonicalize(&a.exec_path)
                .map(|c| c == src_canon)
                .unwrap_or(false)
    });

    let slug = if let Some(idx) = existing_idx {
        reg.apps[idx].slug.clone()
    } else {
        base_slug
    };

    let target_exec = if opts.in_place {
        validate_registered_exec_path(&src_canon, &install_base, false, true)?
    } else {
        install_base.join(format!("{slug}.AppImage"))
    };

    if !opts.in_place {
        move_or_copy_verified(source_path, &target_exec)?;
    }
    fs::set_permissions(&target_exec, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Falha ao aplicar chmod +x: {e}"))?;

    let icon_path = if let Some(bytes) = &meta.icon_bytes {
        write_icon_file(&slug, bytes, &meta.icon_ext)
            .unwrap_or_else(|_| "application-x-executable".to_string())
    } else {
        "application-x-executable".to_string()
    };

    let desktop_dir = applications_dir();
    fs::create_dir_all(&desktop_dir)
        .map_err(|e| format!("Falha ao criar {}: {e}", desktop_dir.display()))?;
    let desktop_path = validate_registered_desktop_path(
        &desktop_dir.join(format!("{DESKTOP_PREFIX}{slug}.desktop")),
        &slug,
    )?;

    let gh_repo = match opts.github_repo_override {
        Some(r) => validate_github_repo(&r)?,
        None => existing_idx
            .map(|i| reg.apps[i].github_repo.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or(elf.inferred_github_repo),
    };
    let asset_pat = match opts.asset_pattern_override {
        Some(p) => p.trim().to_string(),
        None => existing_idx
            .map(|i| reg.apps[i].asset_pattern.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or(elf.inferred_asset_pattern),
    };

    let size_bytes = fs::metadata(&target_exec).map(|m| m.len()).unwrap_or(0);
    let sha256 = compute_sha256_checked(&target_exec)?;

    let mut entry = AppImageEntry {
        slug: slug.clone(),
        name: meta.name,
        version: meta.version,
        comment: meta.comment,
        categories: meta.categories,
        wm_class: meta.wm_class,
        mime_type: meta.mime_type,
        exec_path: target_exec,
        desktop_path: desktop_path.clone(),
        icon_path,
        bin_symlink: existing_idx.and_then(|i| reg.apps[i].bin_symlink.clone()),
        no_sandbox: existing_idx
            .map(|i| reg.apps[i].no_sandbox)
            .unwrap_or(meta.no_sandbox),
        wayland_flags: existing_idx
            .map(|i| reg.apps[i].wayland_flags)
            .unwrap_or(false),
        extra_args: if meta.extra_args.is_empty() {
            existing_idx
                .map(|i| reg.apps[i].extra_args.clone())
                .unwrap_or_default()
        } else {
            meta.extra_args
        },
        terminal: meta.terminal,
        github_repo: gh_repo,
        asset_pattern: asset_pat,
        sha256,
        size_bytes,
        installed_at: now_unix_secs(),
        managed_copy: !opts.in_place,
    };

    if opts.create_bin_symlink || entry.bin_symlink.is_some() {
        sync_bin_symlink(&mut entry, true)?;
    }

    fs::write(&desktop_path, render_desktop_entry(&entry))
        .map_err(|e| format!("Falha ao gravar {}: {e}", desktop_path.display()))?;

    if let Some(idx) = existing_idx {
        reg.apps[idx] = entry.clone();
    } else {
        reg.apps.push(entry.clone());
    }
    reg.apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    save_registry(&reg)?;
    refresh_desktop_caches();

    Ok(entry)
}

pub(crate) fn update_app_settings(
    slug: &str,
    github_repo: &str,
    asset_pattern: &str,
    no_sandbox: bool,
    wayland_flags: bool,
    enable_bin_symlink: bool,
) -> Result<AppImageEntry, String> {
    ensure_not_root()?;
    let gh = validate_github_repo(github_repo)?;
    let pat = asset_pattern.replace(['\n', '\r'], "").trim().to_string();

    let mut reg = load_registry();
    let install_dir = reg.install_dir.clone();
    let idx = reg
        .apps
        .iter()
        .position(|a| a.slug == slug)
        .ok_or_else(|| format!("AppImage '{slug}' não encontrado no registro."))?;

    let safe_exec = validate_registered_exec_path(
        &reg.apps[idx].exec_path,
        &install_dir,
        reg.apps[idx].managed_copy,
        true,
    )?;
    let safe_desktop =
        validate_registered_desktop_path(&reg.apps[idx].desktop_path, &reg.apps[idx].slug)?;

    {
        let app = &mut reg.apps[idx];
        app.exec_path = safe_exec;
        app.desktop_path = safe_desktop.clone();
        app.github_repo = gh;
        app.asset_pattern = pat;
        app.no_sandbox = no_sandbox;
        app.wayland_flags = wayland_flags;
        sync_bin_symlink(app, enable_bin_symlink)?;
        fs::write(&safe_desktop, render_desktop_entry(app))
            .map_err(|e| format!("Falha ao atualizar .desktop: {e}"))?;
    }
    let updated = reg.apps[idx].clone();
    save_registry(&reg)?;
    refresh_desktop_caches();
    Ok(updated)
}

pub(crate) fn set_install_dir(new_dir: &Path) -> Result<PathBuf, String> {
    ensure_not_root()?;
    let safe_dir = validate_install_dir(new_dir)?;
    fs::create_dir_all(&safe_dir)
        .map_err(|e| format!("Falha ao criar pasta '{}': {e}", safe_dir.display()))?;
    let mut reg = load_registry();
    reg.install_dir = safe_dir;
    save_registry(&reg)?;
    Ok(reg.install_dir)
}

pub(crate) fn launch_integrated_app(app: &AppImageEntry) -> Result<(), String> {
    let reg = load_registry();
    let safe_exec = validate_registered_exec_path(
        &app.exec_path,
        &reg.install_dir,
        app.managed_copy,
        true,
    )?;
    let _ = inspect_elf_appimage(&safe_exec)?;
    let mut cmd = Command::new(&safe_exec);
    if app.wayland_flags {
        cmd.env("ELECTRON_OZONE_PLATFORM_HINT", "auto");
        cmd.env("SDL_VIDEODRIVER", "wayland");
    }
    if app.no_sandbox {
        cmd.arg("--no-sandbox");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir '{}': {e}", app.name))?;
    Ok(())
}

/// Cleanly removes desktop entry, extracted icon, `~/.local/bin` symlink, `.prev` backup,
/// and optionally the `.AppImage` binary itself — strictly confining every path read from the registry.
pub(crate) fn uninstall_appimage(slug: &str, delete_binary: bool) -> Result<String, String> {
    ensure_not_root()?;
    let mut reg = load_registry();
    let idx = reg
        .apps
        .iter()
        .position(|a| a.slug == slug)
        .ok_or_else(|| format!("AppImage '{slug}' não encontrado no registro."))?;
    let install_dir = reg.install_dir.clone();
    let app = &reg.apps[idx];

    let safe_desktop = validate_registered_desktop_path(&app.desktop_path, &app.slug).ok();
    let safe_exec = validate_registered_exec_path(
        &app.exec_path,
        &install_dir,
        app.managed_copy,
        false,
    );
    if delete_binary && safe_exec.is_err() {
        return Err(safe_exec.unwrap_err());
    }
    let safe_sym = app
        .bin_symlink
        .as_deref()
        .and_then(|s| validate_registered_bin_symlink(s).ok());

    let app = reg.apps.remove(idx);

    if let Some(dp) = safe_desktop {
        if dp.is_file() {
            let _ = fs::remove_file(&dp);
        }
    }
    let icon_p = PathBuf::from(&app.icon_path);
    if let Ok(meta) = fs::symlink_metadata(&icon_p) {
        if !meta.file_type().is_symlink() && meta.is_file() {
            if let (Ok(ic), Ok(root_c)) = (
                fs::canonicalize(&icon_p),
                fs::canonicalize(hicolor_icons_root()),
            ) {
                if ic.starts_with(&root_c)
                    && ic
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with(ICON_PREFIX))
                        .unwrap_or(false)
                {
                    let _ = fs::remove_file(&ic);
                }
            }
        }
    }
    if let Some(sym) = safe_sym {
        let _ = fs::remove_file(sym);
    }
    if let Ok(exec_ok) = safe_exec {
        let prev = PathBuf::from(format!("{}.prev", exec_ok.display()));
        if let Ok(pm) = fs::symlink_metadata(&prev) {
            if !pm.file_type().is_symlink() && pm.is_file() {
                let _ = fs::remove_file(&prev);
            }
        }
        if delete_binary && exec_ok.is_file() {
            fs::remove_file(&exec_ok)
                .map_err(|e| format!("Falha ao remover binário '{}': {e}", exec_ok.display()))?;
        }
    }

    save_registry(&reg)?;
    refresh_desktop_caches();
    Ok(app.name)
}

/// Discovers unintegrated `.AppImage` files across common user directories (bounded depth <= 3).
pub(crate) fn scan_loose_appimages(reg: &AppImageRegistry) -> Vec<LooseAppImage> {
    let mut registered_canon: HashSet<PathBuf> = HashSet::new();
    for app in &reg.apps {
        registered_canon.insert(
            fs::canonicalize(&app.exec_path).unwrap_or_else(|_| app.exec_path.clone()),
        );
    }

    let home = home_dir();
    let mut roots: Vec<PathBuf> = vec![
        home.join("Downloads"),
        home.join("Applications"),
        home.join(".local/bin"),
        home.join("Games"),
        reg.install_dir.clone(),
    ];
    roots.sort();
    roots.dedup();

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<LooseAppImage> = Vec::new();
    for root in roots {
        if root.is_dir() {
            walk_loose_dir(&root, 0, &registered_canon, &mut seen, &mut found);
        }
    }
    found.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    found
}

fn walk_loose_dir(
    dir: &Path,
    depth: usize,
    registered: &HashSet<PathBuf>,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<LooseAppImage>,
) {
    if depth > 3 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() && !path.is_symlink() {
            walk_loose_dir(&path, depth + 1, registered, seen, out);
            continue;
        }
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("appimage"))
            .unwrap_or(false);
        if !ext_ok || !path.is_file() {
            continue;
        }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if registered.contains(&canon) || !seen.insert(canon) {
            continue;
        }
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let is_type2 = inspect_elf_appimage(&path)
            .map(|i| i.is_type2)
            .unwrap_or(false);
        out.push(LooseAppImage {
            path,
            file_name: name,
            size_bytes,
            is_type2,
        });
    }
}

/// Wildcard matcher supporting `*` and `?` (case-insensitive).
pub(crate) fn glob_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Numeric-aware version comparison (`"v3.2.23"` > `"3.2.22"`, `"3.2.10"` > `"3.2.9"`).
pub(crate) fn is_newer_version(current: &str, latest: &str) -> bool {
    let norm = |s: &str| {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .to_string()
    };
    let c = norm(current);
    let l = norm(latest);
    if l.is_empty() {
        return false;
    }
    if c.is_empty() {
        return true;
    }
    if c.eq_ignore_ascii_case(&l) {
        return false;
    }
    let parse_nums = |s: &str| -> Option<Vec<u64>> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.is_empty() {
            return None;
        }
        let mut nums = Vec::with_capacity(parts.len());
        for p in parts {
            nums.push(p.parse::<u64>().ok()?);
        }
        Some(nums)
    };
    if let (Some(cn), Some(ln)) = (parse_nums(&c), parse_nums(&l)) {
        let max_len = cn.len().max(ln.len());
        for i in 0..max_len {
            let cv = *cn.get(i).unwrap_or(&0);
            let lv = *ln.get(i).unwrap_or(&0);
            if lv != cv {
                return lv > cv;
            }
        }
        return false;
    }
    c != l
}

pub(crate) fn pick_release_asset<'a>(
    assets: &'a [ReleaseAsset],
    pattern: &str,
) -> Option<&'a ReleaseAsset> {
    let pat = pattern.trim();
    let appimages: Vec<&ReleaseAsset> = assets
        .iter()
        .filter(|a| {
            let low = a.name.to_ascii_lowercase();
            low.ends_with(".appimage") && !low.ends_with(".zsync")
        })
        .collect();

    if !pat.is_empty() {
        if let Some(found) = appimages.iter().copied().find(|a| glob_match_ci(pat, &a.name)) {
            return Some(found);
        }
    }

    // Prefer x86_64/amd64/x64, skip non-x86 architectures on x86_64 hosts
    let is_wrong_arch = |name: &str| {
        let low = name.to_ascii_lowercase();
        low.contains("arm64")
            || low.contains("aarch64")
            || low.contains("armv7")
            || low.contains("i386")
            || low.contains("i686")
            || low.contains("ppc64")
            || low.contains("riscv")
    };
    let is_x64 = |name: &str| {
        let low = name.to_ascii_lowercase();
        low.contains("x86_64") || low.contains("amd64") || low.contains("x64")
    };

    appimages
        .iter()
        .copied()
        .find(|a| is_x64(&a.name))
        .or_else(|| appimages.iter().copied().find(|a| !is_wrong_arch(&a.name)))
        .or_else(|| appimages.first().copied())
}

// --- Minimal dependency-free JSON parser for GitHub `/releases/latest` ---

struct JsonCur<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCur<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.expect(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return None;
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            if self.pos + 4 <= self.bytes.len() {
                                if let Ok(hex) = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]) {
                                    if let Ok(cp) = u32::from_str_radix(hex, 16) {
                                        if let Some(ch) = char::from_u32(cp) {
                                            out.push(ch);
                                        }
                                    }
                                }
                                self.pos += 4;
                            }
                        }
                        other => out.push(other as char),
                    }
                }
                _ => {
                    // Decode UTF-8 safely
                    let start = self.pos - 1;
                    let len = if b < 0x80 {
                        1
                    } else if b & 0xE0 == 0xC0 {
                        2
                    } else if b & 0xF0 == 0xE0 {
                        3
                    } else {
                        4
                    };
                    let end = (start + len).min(self.bytes.len());
                    if let Ok(seg) = std::str::from_utf8(&self.bytes[start..end]) {
                        out.push_str(seg);
                    }
                    self.pos = end;
                }
            }
        }
        None
    }

    fn parse_u64(&mut self) -> Option<u64> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse()
            .ok()
    }

    fn skip_value(&mut self) -> bool {
        match self.peek() {
            Some(b'"') => self.parse_string().is_some(),
            Some(b'{') => {
                self.pos += 1;
                if self.expect(b'}') {
                    return true;
                }
                loop {
                    if self.parse_string().is_none() || !self.expect(b':') || !self.skip_value() {
                        return false;
                    }
                    if self.expect(b',') {
                        continue;
                    }
                    return self.expect(b'}');
                }
            }
            Some(b'[') => {
                self.pos += 1;
                if self.expect(b']') {
                    return true;
                }
                loop {
                    if !self.skip_value() {
                        return false;
                    }
                    if self.expect(b',') {
                        continue;
                    }
                    return self.expect(b']');
                }
            }
            Some(_) => {
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    if matches!(b, b',' | b'}' | b']') || b.is_ascii_whitespace() {
                        break;
                    }
                    self.pos += 1;
                }
                true
            }
            None => false,
        }
    }
}

pub(crate) fn parse_github_release_json(raw: &str) -> Result<(String, Vec<ReleaseAsset>), String> {
    let mut c = JsonCur::new(raw);
    if !c.expect(b'{') {
        return Err("Resposta JSON inválida da API do GitHub.".to_string());
    }
    let mut tag_name = String::new();
    let mut assets = Vec::new();
    if c.expect(b'}') {
        return Ok((tag_name, assets));
    }
    loop {
        let Some(key) = c.parse_string() else {
            break;
        };
        if !c.expect(b':') {
            break;
        }
        match key.as_str() {
            "tag_name" => {
                if let Some(s) = c.parse_string() {
                    tag_name = s;
                } else {
                    c.skip_value();
                }
            }
            "assets" => {
                if c.expect(b'[') {
                    if !c.expect(b']') {
                        loop {
                            if c.expect(b'{') {
                                let mut name = String::new();
                                let mut url = String::new();
                                let mut size = 0u64;
                                let mut digest: Option<String> = None;
                                if !c.expect(b'}') {
                                    loop {
                                        let Some(ak) = c.parse_string() else { break };
                                        if !c.expect(b':') {
                                            break;
                                        }
                                        match ak.as_str() {
                                            "name" => {
                                                if let Some(v) = c.parse_string() {
                                                    name = v;
                                                } else {
                                                    c.skip_value();
                                                }
                                            }
                                            "browser_download_url" => {
                                                if let Some(v) = c.parse_string() {
                                                    url = v;
                                                } else {
                                                    c.skip_value();
                                                }
                                            }
                                            "size" => {
                                                if let Some(v) = c.parse_u64() {
                                                    size = v;
                                                } else {
                                                    c.skip_value();
                                                }
                                            }
                                            "digest" => {
                                                if let Some(v) = c.parse_string() {
                                                    if let Some(hex) = v.strip_prefix("sha256:") {
                                                        if hex.len() == 64
                                                            && hex
                                                                .chars()
                                                                .all(|ch| ch.is_ascii_hexdigit())
                                                        {
                                                            digest = Some(hex.to_ascii_lowercase());
                                                        }
                                                    }
                                                } else {
                                                    c.skip_value();
                                                }
                                            }
                                            _ => {
                                                c.skip_value();
                                            }
                                        }
                                        if !c.expect(b',') {
                                            let _ = c.expect(b'}');
                                            break;
                                        }
                                    }
                                }
                                if !name.is_empty() && url.starts_with("https://") {
                                    assets.push(ReleaseAsset {
                                        name,
                                        download_url: url,
                                        size,
                                        sha256_digest: digest,
                                    });
                                }
                            } else {
                                c.skip_value();
                            }
                            if !c.expect(b',') {
                                let _ = c.expect(b']');
                                break;
                            }
                        }
                    }
                } else {
                    c.skip_value();
                }
            }
            _ => {
                c.skip_value();
            }
        }
        if !c.expect(b',') {
            let _ = c.expect(b'}');
            break;
        }
    }
    if tag_name.is_empty() {
        return Err("Nenhuma release publicada encontrada neste repositório GitHub.".to_string());
    }
    Ok((tag_name, assets))
}

pub(crate) fn check_github_update(app: &AppImageEntry) -> Result<ReleaseUpdate, String> {
    let repo = validate_github_repo(&app.github_repo)?;
    if repo.is_empty() {
        return Err("Repositório GitHub não configurado.".to_string());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: Soberano-SysUp/1.0",
            &url,
        ])
        .output()
        .map_err(|e| format!("Falha ao executar curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "API do GitHub retornou erro para {repo} (verifique nome ou limite de requisições)."
        ));
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let (tag, assets) = parse_github_release_json(&body)?;
    let asset = pick_release_asset(&assets, &app.asset_pattern)
        .ok_or_else(|| format!("Release {tag} de {repo} não contém arquivo .AppImage compatível."))?;
    validate_github_download_url(&asset.download_url, &repo)?;
    let expected_sha256 = asset
        .sha256_digest
        .clone()
        .or_else(|| fetch_companion_sha256(&assets, &asset.name, &repo));
    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer_version(&app.version, &latest_clean);
    Ok(ReleaseUpdate {
        slug: app.slug.clone(),
        current_version: app.version.clone(),
        latest_version: latest_clean,
        update_available,
        asset_name: asset.name.clone(),
        download_url: asset.download_url.clone(),
        asset_size: asset.size,
        expected_sha256,
    })
}

/// Downloads a new release, enforces GitHub HTTPS origin + fail-closed SHA-256 + ELF validation,
/// confines all registry paths, and swaps atomically keeping `.prev`.
pub(crate) fn apply_github_update(upd: &ReleaseUpdate) -> Result<AppImageEntry, String> {
    ensure_not_root()?;
    let mut reg = load_registry();
    let idx = reg
        .apps
        .iter()
        .position(|a| a.slug == upd.slug)
        .ok_or_else(|| format!("AppImage '{}' não está registrado.", upd.slug))?;
    let expected_repo = reg.apps[idx].github_repo.clone();
    validate_github_download_url(&upd.download_url, &expected_repo)?;

    let expected_sha = upd
        .expected_sha256
        .as_deref()
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| {
            format!(
                "Release '{}' não fornece SHA-256 verificável (digest/SHA256SUMS ausente) — atualização bloqueada por segurança.",
                upd.asset_name
            )
        })?
        .to_ascii_lowercase();

    let exec_path = validate_registered_exec_path(
        &reg.apps[idx].exec_path,
        &reg.install_dir,
        reg.apps[idx].managed_copy,
        false,
    )?;
    let safe_desktop =
        validate_registered_desktop_path(&reg.apps[idx].desktop_path, &reg.apps[idx].slug)?;
    let prev_path = PathBuf::from(format!("{}.prev", exec_path.display()));
    if let Ok(pm) = fs::symlink_metadata(&prev_path) {
        if pm.file_type().is_symlink() {
            return Err(format!(
                "Recusando sobrescrever backup symlink: '{}'",
                prev_path.display()
            ));
        }
    }

    let (tmp_dl, tmp_f) = create_unique_temp_file(&exec_path, "download")?;
    drop(tmp_f);
    let _final_url = match download_github_release_checked(&upd.download_url, &expected_repo, &tmp_dl, 600) {
        Ok(u) => u,
        Err(err) => {
            let _ = fs::remove_file(&tmp_dl);
            return Err(format!("Download bloqueado/falhou para {}: {err}", upd.asset_name));
        }
    };

    // Fail-closed SHA-256 verification BEFORE ELF parsing or touching the live AppImage
    let actual_sha = match compute_sha256_checked(&tmp_dl) {
        Ok(h) => h,
        Err(err) => {
            let _ = fs::remove_file(&tmp_dl);
            return Err(format!(
                "Falha ao verificar SHA-256 de {}: {err}",
                upd.asset_name
            ));
        }
    };
    if actual_sha != expected_sha {
        let _ = fs::remove_file(&tmp_dl);
        return Err(format!(
            "SHA-256 divergente para {} (esperado {expected_sha}, obtido {actual_sha}).",
            upd.asset_name
        ));
    }

    // Validate ELF header before touching the live AppImage
    let elf = match inspect_elf_appimage(&tmp_dl) {
        Ok(e) => e,
        Err(err) => {
            let _ = fs::remove_file(&tmp_dl);
            return Err(format!("Arquivo baixado inválido: {err}"));
        }
    };
    fs::set_permissions(&tmp_dl, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Falha ao aplicar chmod +x: {e}"))?;

    // Atomic swap with `.prev` rollback backup
    if exec_path.is_file() {
        let _ = fs::remove_file(&prev_path);
        fs::rename(&exec_path, &prev_path)
            .map_err(|e| format!("Falha ao criar backup de rollback: {e}"))?;
    }
    if let Err(e) = fs::rename(&tmp_dl, &exec_path) {
        if prev_path.is_file() {
            let _ = fs::rename(&prev_path, &exec_path);
        }
        let _ = fs::remove_file(&tmp_dl);
        return Err(format!("Falha ao substituir AppImage: {e}"));
    }

    let meta = extract_metadata_safe(&exec_path, &elf);
    let slug = reg.apps[idx].slug.clone();
    {
        let app = &mut reg.apps[idx];
        app.exec_path = exec_path.clone();
        app.desktop_path = safe_desktop.clone();
        app.version = if !meta.version.is_empty() {
            meta.version
        } else {
            upd.latest_version.clone()
        };
        if let Some(bytes) = &meta.icon_bytes {
            if let Ok(ip) = write_icon_file(&slug, bytes, &meta.icon_ext) {
                app.icon_path = ip;
            }
        }
        app.sha256 = actual_sha;
        app.size_bytes = fs::metadata(&exec_path).map(|m| m.len()).unwrap_or(0);
        app.installed_at = now_unix_secs();
        fs::write(&safe_desktop, render_desktop_entry(app))
            .map_err(|e| format!("Falha ao atualizar .desktop: {e}"))?;
    }
    let updated = reg.apps[idx].clone();
    save_registry(&reg)?;
    refresh_desktop_caches();
    Ok(updated)
}

/// Restores `<exec_path>.prev` back to `<exec_path>` atomically after strict path validation.
pub(crate) fn rollback_appimage(slug: &str) -> Result<AppImageEntry, String> {
    ensure_not_root()?;
    let mut reg = load_registry();
    let idx = reg
        .apps
        .iter()
        .position(|a| a.slug == slug)
        .ok_or_else(|| format!("AppImage '{slug}' não encontrado no registro."))?;
    let exec_path = validate_registered_exec_path(
        &reg.apps[idx].exec_path,
        &reg.install_dir,
        reg.apps[idx].managed_copy,
        false,
    )?;
    let safe_desktop =
        validate_registered_desktop_path(&reg.apps[idx].desktop_path, &reg.apps[idx].slug)?;
    let prev_path = PathBuf::from(format!("{}.prev", exec_path.display()));
    let prev_meta = fs::symlink_metadata(&prev_path)
        .map_err(|_| "Nenhum backup anterior (.prev) disponível para rollback.".to_string())?;
    if prev_meta.file_type().is_symlink() || !prev_meta.is_file() {
        return Err("Backup .prev inválido ou symlink bloqueado por segurança.".to_string());
    }

    let (tmp_swap, swap_f) = create_unique_temp_file(&exec_path, "swap")?;
    drop(swap_f);
    let _ = fs::remove_file(&tmp_swap);
    if exec_path.is_file() {
        fs::rename(&exec_path, &tmp_swap)
            .map_err(|e| format!("Falha ao preparar rollback: {e}"))?;
    }
    if let Err(e) = fs::rename(&prev_path, &exec_path) {
        if tmp_swap.is_file() {
            let _ = fs::rename(&tmp_swap, &exec_path);
        }
        return Err(format!("Falha ao restaurar backup .prev: {e}"));
    }
    let _ = fs::remove_file(&tmp_swap);
    let _ = fs::set_permissions(&exec_path, fs::Permissions::from_mode(0o755));

    let elf = inspect_elf_appimage(&exec_path)?;
    let meta = extract_metadata_safe(&exec_path, &elf);
    {
        let app = &mut reg.apps[idx];
        app.exec_path = exec_path.clone();
        app.desktop_path = safe_desktop.clone();
        app.version = meta.version;
        app.sha256 = compute_sha256_checked(&exec_path).unwrap_or_default();
        app.size_bytes = fs::metadata(&exec_path).map(|m| m.len()).unwrap_or(0);
        fs::write(&safe_desktop, render_desktop_entry(app))
            .map_err(|e| format!("Falha ao atualizar .desktop após rollback: {e}"))?;
    }
    let restored = reg.apps[idx].clone();
    save_registry(&reg)?;
    refresh_desktop_caches();
    Ok(restored)
}

// --- CLI Helpers ---

pub(crate) fn cli_list() -> Result<(), String> {
    let reg = load_registry();
    println!("=== Soberano AppImages (pasta padrão: {}) ===", reg.install_dir.display());
    if reg.apps.is_empty() {
        println!("  (nenhum AppImage integrado ainda)");
    } else {
        for app in &reg.apps {
            let ver = if app.version.is_empty() {
                "-"
            } else {
                app.version.as_str()
            };
            let src = if app.github_repo.is_empty() {
                "sem GitHub".to_string()
            } else {
                format!("github:{}", app.github_repo)
            };
            let rb = if app.has_rollback() { " [rollback OK]" } else { "" };
            println!(
                "  {:<22} | {:<10} | {:>8} | {} | {}{}",
                app.slug,
                ver,
                human_size(app.size_bytes),
                src,
                app.exec_path.display(),
                rb
            );
        }
    }
    let loose = scan_loose_appimages(&reg);
    if !loose.is_empty() {
        println!("\nEncontrados soltos no disco ({}):", loose.len());
        for l in &loose {
            println!("  {:>8} | {}", human_size(l.size_bytes), l.path.display());
        }
    }
    Ok(())
}

pub(crate) fn cli_check() -> Result<(), String> {
    let reg = load_registry();
    let mut checked = 0usize;
    let mut updates = 0usize;
    for app in &reg.apps {
        if app.github_repo.is_empty() {
            continue;
        }
        checked += 1;
        match check_github_update(app) {
            Ok(upd) if upd.update_available => {
                updates += 1;
                println!(
                    "↑ {} ({}): {} -> {} [{}]",
                    app.name,
                    app.slug,
                    if upd.current_version.is_empty() {
                        "?"
                    } else {
                        &upd.current_version
                    },
                    upd.latest_version,
                    upd.asset_name
                );
            }
            Ok(upd) => {
                println!("✓ {} ({}): atualizado ({})", app.name, app.slug, upd.latest_version);
            }
            Err(e) => {
                eprintln!("! {} ({}): {e}", app.name, app.slug);
            }
        }
    }
    println!("Resumo: {checked} verificado(s), {updates} atualização(ões) disponível(is).");
    Ok(())
}

pub(crate) fn cli_update(target_slug: Option<&str>) -> Result<(), String> {
    ensure_not_root()?;
    let reg = load_registry();
    let targets: Vec<AppImageEntry> = reg
        .apps
        .into_iter()
        .filter(|a| !a.github_repo.is_empty() && target_slug.map(|s| s == a.slug).unwrap_or(true))
        .collect();
    if targets.is_empty() {
        println!("Nenhum AppImage com fonte GitHub configurado para atualizar.");
        return Ok(());
    }
    for app in targets {
        let upd = check_github_update(&app)?;
        if !upd.update_available {
            println!("✓ {} já está na última versão ({}).", app.name, upd.latest_version);
            continue;
        }
        println!(
            ":: Atualizando {} ({} -> {})...",
            app.name, upd.current_version, upd.latest_version
        );
        let done = apply_github_update(&upd)?;
        println!("✓ {} atualizado para {} (backup .prev mantido).", done.name, done.version);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_slug_and_filename_cleaning() {
        assert_eq!(sanitize_slug("r2modman Plus! 3.2"), "r2modman-plus-3-2");
        assert_eq!(sanitize_slug("///"), "appimage");
        assert_eq!(
            clean_name_from_filename(Path::new("/tmp/rustyfiles-linux-x86_64.AppImage")),
            "rustyfiles"
        );
        assert_eq!(
            clean_name_from_filename(Path::new("/tmp/r2modman-3.2.22.AppImage")),
            "r2modman"
        );
    }

    #[test]
    fn validate_github_repo_normalizes_and_rejects_traversal() {
        assert_eq!(
            validate_github_repo("https://github.com/ebkr/r2modmanPlus/").unwrap(),
            "ebkr/r2modmanPlus"
        );
        assert_eq!(
            validate_github_repo("github:foo/bar.git").unwrap(),
            "foo/bar"
        );
        assert_eq!(validate_github_repo("  ").unwrap(), "");
        assert!(validate_github_repo("../evil/repo").is_err());
        assert!(validate_github_repo("onlyowner").is_err());
    }

    #[test]
    fn parse_upd_info_extracts_github_and_strips_zsync() {
        let (repo, pat) =
            parse_upd_info("gh-releases-zsync|ebkr|r2modmanPlus|latest|r2modman-*x86_64.AppImage.zsync");
        assert_eq!(repo, "ebkr/r2modmanPlus");
        assert_eq!(pat, "r2modman-*x86_64.AppImage");
    }

    #[test]
    fn glob_and_semver_comparison_work() {
        assert!(glob_match_ci("*x86_64*.AppImage", "Foo-1.2-x86_64.AppImage"));
        assert!(!glob_match_ci("*x86_64*.AppImage", "Foo-1.2-arm64.AppImage"));
        assert!(is_newer_version("3.2.9", "3.2.10"));
        assert!(is_newer_version("v3.2.22", "v3.2.23"));
        assert!(!is_newer_version("3.2.22", "3.2.22"));
        assert!(!is_newer_version("3.2.23", "3.2.22"));
        assert!(!is_newer_version("1.0", "1.0.0"));
    }

    #[test]
    fn github_release_json_parser_handles_assets_and_sha256_digest() {
        let sample = r#"{
          "tag_name": "v3.2.23",
          "name": "Release 3.2.23",
          "assets": [
            {
              "name": "r2modman-3.2.23-arm64.AppImage",
              "size": 1000,
              "browser_download_url": "https://github.com/ebkr/r2modmanPlus/releases/download/v3.2.23/r2modman-3.2.23-arm64.AppImage"
            },
            {
              "name": "r2modman-3.2.23-x86_64.AppImage",
              "size": 200000000,
              "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
              "browser_download_url": "https://github.com/ebkr/r2modmanPlus/releases/download/v3.2.23/r2modman-3.2.23-x86_64.AppImage"
            }
          ]
        }"#;
        let (tag, assets) = parse_github_release_json(sample).unwrap();
        assert_eq!(tag, "v3.2.23");
        assert_eq!(assets.len(), 2);
        let picked = pick_release_asset(&assets, "").unwrap();
        assert_eq!(picked.name, "r2modman-3.2.23-x86_64.AppImage");
        assert_eq!(picked.size, 200_000_000);
        assert_eq!(
            picked.sha256_digest.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
    }

    #[test]
    fn registry_toml_roundtrip_preserves_all_fields() {
        let orig = AppImageRegistry {
            install_dir: PathBuf::from("/mnt/nvme-data/Launchers"),
            apps: vec![AppImageEntry {
                slug: "r2modman".to_string(),
                name: "r2modman".to_string(),
                version: "3.2.22".to_string(),
                comment: "Mod manager \"Thunderstore\"".to_string(),
                categories: "Game;".to_string(),
                wm_class: "r2modman".to_string(),
                mime_type: "x-scheme-handler/ror2mm;".to_string(),
                exec_path: PathBuf::from("/mnt/nvme-data/Launchers/r2modman.AppImage"),
                desktop_path: PathBuf::from("/tmp/soberano-appimage-r2modman.desktop"),
                icon_path: "/tmp/soberano-appimage-r2modman.png".to_string(),
                bin_symlink: Some(PathBuf::from("/tmp/r2modman")),
                no_sandbox: true,
                wayland_flags: true,
                extra_args: "%U".to_string(),
                terminal: false,
                github_repo: "ebkr/r2modmanPlus".to_string(),
                asset_pattern: "*AppImage".to_string(),
                sha256: "deadbeef".to_string(),
                size_bytes: 192_000_000,
                installed_at: 1_798_650_000,
                managed_copy: true,
            }],
        };
        let toml = render_registry_toml(&orig);
        let parsed = parse_registry_toml(&toml);
        assert_eq!(parsed, orig);
    }

    #[test]
    fn desktop_entry_renders_quoted_exec_and_flags() {
        let entry = AppImageEntry {
            slug: "my-app".to_string(),
            name: "My App".to_string(),
            version: "1.2.3".to_string(),
            comment: "Test app".to_string(),
            categories: "Utility;".to_string(),
            wm_class: "my-app".to_string(),
            mime_type: String::new(),
            exec_path: PathBuf::from("/home/player/My Apps/my-app.AppImage"),
            desktop_path: PathBuf::from("/tmp/soberano-appimage-my-app.desktop"),
            icon_path: "/tmp/icon.png".to_string(),
            bin_symlink: None,
            no_sandbox: true,
            wayland_flags: true,
            extra_args: "%U".to_string(),
            terminal: false,
            github_repo: String::new(),
            asset_pattern: String::new(),
            sha256: String::new(),
            size_bytes: 0,
            installed_at: 0,
            managed_copy: true,
        };
        let rendered = render_desktop_entry(&entry);
        assert!(rendered.contains(
            "Exec=env ELECTRON_OZONE_PLATFORM_HINT=auto SDL_VIDEODRIVER=wayland \"/home/player/My Apps/my-app.AppImage\" --no-sandbox %U\n"
        ));
        assert!(rendered.contains("X-Soberano-AppImage=true\n"));
        assert!(rendered.contains("X-AppImage-Version=1.2.3\n"));
    }

    #[test]
    fn elf_inspector_reads_elf64_end_and_upd_info_section() {
        // Construct a minimal valid ELF64 file with 2 sections (.shstrtab + .upd_info) followed by `hsqs`
        let tmp = make_private_temp_dir("elf-unit").unwrap();
        let file_path = tmp.0.join("fake.AppImage");
        let shstrtab = b"\0.shstrtab\0.upd_info\0";
        let upd_data = b"gh-releases-zsync|owner|repo|latest|App-*x86_64.AppImage.zsync\0";

        let strtab_off: u64 = 64;
        let upd_off: u64 = strtab_off + shstrtab.len() as u64;
        let shoff: u64 = upd_off + upd_data.len() as u64;
        let shentsize: u16 = 64;
        let shnum: u16 = 3; // null, .shstrtab, .upd_info

        let mut buf = vec![0u8; 64];
        buf[0..4].copy_from_slice(b"\x7fELF");
        buf[4] = 2; // ELF64
        buf[5] = 1; // Little-endian
        buf[8..11].copy_from_slice(b"AI\x02");
        buf[40..48].copy_from_slice(&shoff.to_le_bytes());
        buf[58..60].copy_from_slice(&shentsize.to_le_bytes());
        buf[60..62].copy_from_slice(&shnum.to_le_bytes());
        buf[62..64].copy_from_slice(&1u16.to_le_bytes()); // shstrndx = 1

        buf.extend_from_slice(shstrtab);
        buf.extend_from_slice(upd_data);

        // Section 0: SHT_NULL
        buf.extend_from_slice(&[0u8; 64]);
        // Section 1: .shstrtab (name offset = 1)
        let mut sh1 = [0u8; 64];
        sh1[0..4].copy_from_slice(&1u32.to_le_bytes());
        sh1[24..32].copy_from_slice(&strtab_off.to_le_bytes());
        sh1[32..40].copy_from_slice(&(shstrtab.len() as u64).to_le_bytes());
        buf.extend_from_slice(&sh1);
        // Section 2: .upd_info (name offset = 11)
        let mut sh2 = [0u8; 64];
        sh2[0..4].copy_from_slice(&11u32.to_le_bytes());
        sh2[24..32].copy_from_slice(&upd_off.to_le_bytes());
        sh2[32..40].copy_from_slice(&(upd_data.len() as u64).to_le_bytes());
        buf.extend_from_slice(&sh2);

        let expected_end = buf.len() as u64;
        buf.extend_from_slice(b"hsqsDUMMY");
        fs::write(&file_path, &buf).unwrap();

        let info = inspect_elf_appimage(&file_path).unwrap();
        assert!(info.is_type2);
        assert!(info.has_squashfs);
        assert_eq!(info.elf_end, expected_end);
        assert_eq!(info.inferred_github_repo, "owner/repo");
        assert_eq!(info.inferred_asset_pattern, "App-*x86_64.AppImage");
    }

    #[test]
    fn confined_icon_blocks_symlink_escape() {
        let tmp = make_private_temp_dir("sym-escape").unwrap();
        let root_canon = fs::canonicalize(&tmp.0).unwrap();
        let evil_link = tmp.0.join(".DirIcon");
        let _ = symlink("/etc/hosts", &evil_link);
        assert!(read_confined_icon(&root_canon, &evil_link).is_none());

        let good_png = tmp.0.join("ok.png");
        fs::write(&good_png, b"\x89PNG\r\n\x1a\nfake").unwrap();
        let good_link = tmp.0.join("good_link");
        let _ = symlink(&good_png, &good_link);
        let (_, ext) = read_confined_icon(&root_canon, &good_link).unwrap();
        assert_eq!(ext, "png");
    }

    #[test]
    fn github_download_url_and_checksum_validators_enforce_origin_and_hash() {
        assert!(validate_github_download_url(
            "https://github.com/ebkr/r2modmanPlus/releases/download/v3.2.23/r2modman.AppImage",
            "ebkr/r2modmanPlus"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo",
            "ebkr/r2modmanPlus"
        )
        .is_ok());
        // Wrong repo, wrong host, HTTP, userinfo spoof MUST fail
        assert!(validate_github_download_url(
            "https://github.com/evil/repo/releases/download/v1/x.AppImage",
            "ebkr/r2modmanPlus"
        )
        .is_err());
        assert!(validate_github_download_url(
            "https://github.com@evil.example/ebkr/r2modmanPlus/releases/download/v1/x.AppImage",
            "ebkr/r2modmanPlus"
        )
        .is_err());
        assert!(validate_github_download_url(
            "http://github.com/ebkr/r2modmanPlus/releases/download/v1/x.AppImage",
            "ebkr/r2modmanPlus"
        )
        .is_err());
        assert!(validate_github_download_url(
            "https://evil.example/r2modman.AppImage",
            "ebkr/r2modmanPlus"
        )
        .is_err());

        let sums = "\
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  other.tar.gz\n\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef *dist/r2modman-3.2.23-x86_64.AppImage\n";
        assert_eq!(
            extract_sha256_from_checksums(sums, "r2modman-3.2.23-x86_64.AppImage").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert!(extract_sha256_from_checksums(sums, "missing.AppImage").is_none());
    }

    #[test]
    fn registry_path_validators_block_tampered_paths_and_symlinks() {
        let tmp = make_private_temp_dir("reg-paths").unwrap();
        let install_dir = tmp.0.join("Applications");
        let outside_dir = tmp.0.join("Outside");
        fs::create_dir_all(&install_dir).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();

        let good_app = install_dir.join("cool.AppImage");
        fs::write(&good_app, b"dummy").unwrap();
        let outside_app = outside_dir.join("cool.AppImage");
        fs::write(&outside_app, b"dummy").unwrap();
        let sym_app = install_dir.join("evil.AppImage");
        let _ = symlink("/etc/hosts", &sym_app);

        assert!(validate_registered_exec_path(&good_app, &install_dir, true, true).is_ok());
        // Managed copy outside install_dir MUST fail
        assert!(validate_registered_exec_path(&outside_app, &install_dir, true, true).is_err());
        // Symlink MUST fail
        assert!(validate_registered_exec_path(&sym_app, &install_dir, true, true).is_err());
        // Non-.AppImage / system file / traversal MUST fail
        assert!(validate_registered_exec_path(Path::new("/usr/bin/bash"), &install_dir, false, false).is_err());
        assert!(validate_registered_exec_path(&home_dir().join(".bashrc"), &install_dir, false, false).is_err());
        assert!(validate_registered_exec_path(&install_dir.join("../Outside/cool.AppImage"), &install_dir, false, false).is_err());

        // Tampered .desktop outside applications_dir or missing prefix MUST fail
        assert!(validate_registered_desktop_path(&home_dir().join(".bashrc"), "cool").is_err());
        assert!(validate_registered_desktop_path(&applications_dir().join("firefox.desktop"), "cool").is_err());
        assert!(validate_registered_desktop_path(&applications_dir().join("soberano-appimage-cool.desktop"), "cool").is_ok());
    }

    #[test]
    fn redirect_parser_install_dir_guard_and_exclusive_temps_work() {
        // Redirect Location extraction + allowlist enforcement
        let raw_hdr = "HTTP/2 302 \r\nlocation: https://objects.githubusercontent.com/github-production-release-asset/123/app.AppImage\r\n";
        let loc = extract_redirect_location(raw_hdr).unwrap();
        assert!(validate_github_download_url(&loc, "owner/repo").is_ok());

        let evil_hdr = "HTTP/2 302 \r\nLocation: https://evil.example/fake.AppImage\r\n";
        let evil_loc = extract_redirect_location(evil_hdr).unwrap();
        assert!(validate_github_download_url(&evil_loc, "owner/repo").is_err());

        let http_hdr = "HTTP/1.1 301\r\nLocation: http://github.com/owner/repo/releases/download/v1/a.AppImage\r\n";
        let http_loc = extract_redirect_location(http_hdr).unwrap();
        assert!(validate_github_download_url(&http_loc, "owner/repo").is_err());

        // install_dir uniform validator
        assert!(validate_install_dir(Path::new("/etc/evil")).is_err());
        assert!(validate_install_dir(Path::new("relative/apps")).is_err());
        assert!(validate_install_dir(Path::new("/home/u/../etc")).is_err());

        // Exclusive temp file generator never collides across back-to-back calls
        let tmp = make_private_temp_dir("uniq-tmp").unwrap();
        let base = tmp.0.join("app.AppImage");
        let (p1, f1) = create_unique_temp_file(&base, "dl").unwrap();
        let (p2, f2) = create_unique_temp_file(&base, "dl").unwrap();
        drop(f1);
        drop(f2);
        assert_ne!(p1, p2);
        assert!(p1.is_file() && p2.is_file());
    }
}
