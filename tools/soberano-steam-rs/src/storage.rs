//! Headless Steam Storage Manager backend (0 GTK, 100% Valve-compatible).
//!
//! Provides:
//! - Unified multi-drive storage breakdown (Steam games, reclaimable cache,
//!   other disk usage, free space, filesystem type & NTFS detection)
//! - Discovery of mounted candidate partitions (`/proc/mounts`) and unmounted
//!   block partitions (`lsblk`) with safe `udisksctl` mounting (zero formatting)
//! - Atomic, backup-protected `libraryfolders.vdf` registration & removal
//! - Crash/cancel-safe cross-drive game migration (`--storage-move`) with live
//!   NDJSON progress (`%`, `MB/s`, `bytes`) that never deletes source until the
//!   destination folder, `.acf` manifest, and `libraryfolders.vdf` are committed
//! - Safe cache cleanup (`downloading/`, `temp/`, `shadercache/`) that never
//!   touches `common/`, `compatdata/`, or save data.

use crate::headless::validate_uninstall_dir;
use crate::library::{self, DetectedPlatform, SoberanoSteamConfig};
use crate::vdf;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Safety margin required on destination filesystem before starting a cross-drive move.
const MOVE_FREE_MARGIN_BYTES: u64 = 512 * 1024 * 1024;
const COPY_BUF_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageGameJson {
    pub app_id: u32,
    pub name: String,
    pub size_on_disk: u64,
    pub platform: String,
    pub install_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageDriveJson {
    pub path: String,
    pub label: String,
    pub fstype: String,
    pub is_ntfs_or_fat: bool,
    pub is_primary: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub steam_games_bytes: u64,
    pub cache_bytes: u64,
    pub other_used_bytes: u64,
    pub games: Vec<StorageGameJson>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateMountJson {
    pub mount_point: String,
    pub device: String,
    pub fstype: String,
    pub is_ntfs_or_fat: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnmountedPartitionJson {
    pub device: String,
    pub label: String,
    pub fstype: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSnapshotJson {
    pub steam_root: Option<String>,
    pub drives: Vec<StorageDriveJson>,
    pub available_mounts: Vec<CandidateMountJson>,
    pub unmounted_partitions: Vec<UnmountedPartitionJson>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountEntry {
    pub device: String,
    pub mount_point: String,
    pub fstype: String,
    pub options: String,
}

fn emit_json<T: Serialize>(val: &T) {
    if let Ok(line) = serde_json::to_string(val) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn unescape_mount_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            if let Ok(oct) = std::str::from_utf8(&bytes[i + 1..i + 4]) {
                if let Ok(val) = u8::from_str_radix(oct, 8) {
                    out.push(val as char);
                    i += 4;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

pub fn parse_proc_mounts(raw: &str) -> Vec<MountEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        out.push(MountEntry {
            device: unescape_mount_field(parts[0]),
            mount_point: unescape_mount_field(parts[1]),
            fstype: parts[2].to_string(),
            options: parts[3].to_string(),
        });
    }
    out
}

fn read_system_mounts() -> Vec<MountEntry> {
    fs::read_to_string("/proc/mounts")
        .map(|raw| parse_proc_mounts(&raw))
        .unwrap_or_default()
}

pub fn is_ntfs_or_fat_fs(fstype: &str) -> bool {
    matches!(
        fstype.to_ascii_lowercase().as_str(),
        "ntfs" | "ntfs3" | "fuseblk" | "vfat" | "exfat" | "msdos" | "fat32"
    )
}

fn is_real_block_fs(fstype: &str) -> bool {
    matches!(
        fstype.to_ascii_lowercase().as_str(),
        "ext4"
            | "ext3"
            | "ext2"
            | "btrfs"
            | "xfs"
            | "f2fs"
            | "zfs"
            | "ntfs"
            | "ntfs3"
            | "fuseblk"
            | "exfat"
    )
}

/// Finds the longest-prefix mount entry containing `path`.
pub fn mount_for_path<'a>(mounts: &'a [MountEntry], path: &Path) -> Option<&'a MountEntry> {
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let target = canon.to_string_lossy();
    mounts
        .iter()
        .filter(|m| {
            let mp = m.mount_point.as_str();
            if mp == "/" {
                target.starts_with('/')
            } else {
                target == mp || target.starts_with(&format!("{mp}/"))
            }
        })
        .max_by_key(|m| m.mount_point.len())
}

fn stat_disk_space(path: &Path) -> (u64, u64) {
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(cpath.as_ptr(), &mut st) == 0 {
            let frsize = st.f_frsize as u64;
            let total = (st.f_blocks as u64).saturating_mul(frsize);
            let avail = (st.f_bavail as u64).saturating_mul(frsize);
            return (total, avail);
        }
    }
    (0, 0)
}

fn drive_short_label(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.contains("/.local/share/Steam") || s.contains("/.steam/") {
        return "Sistema (Home)".to_string();
    }
    let trimmed = s.trim_end_matches("/SteamLibrary").trim_end_matches('/');
    Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Disco Steam".to_string())
}

fn platform_slug(p: DetectedPlatform) -> String {
    match p {
        DetectedPlatform::LinuxNative => "native".to_string(),
        DetectedPlatform::WindowsProton => "proton".to_string(),
        DetectedPlatform::Unknown => "unknown".to_string(),
    }
}

/// Sums regular-file sizes inside a directory without ever following symlinks.
fn dir_size_no_symlinks(root: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(root) else {
        return 0;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_type().is_symlink() {
                continue;
            }
            if m.is_dir() {
                stack.push(p);
            } else if m.is_file() {
                total = total.saturating_add(m.len());
            }
        }
    }
    total
}

fn library_reclaimable_cache_bytes(lib_root: &Path) -> u64 {
    let sa = lib_root.join("steamapps");
    dir_size_no_symlinks(&sa.join("downloading"))
        .saturating_add(dir_size_no_symlinks(&sa.join("temp")))
        .saturating_add(dir_size_no_symlinks(&sa.join("shadercache")))
}

fn is_dir_writable(path: &Path) -> bool {
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    unsafe { libc::access(cpath.as_ptr(), libc::W_OK | libc::X_OK | libc::R_OK) == 0 }
}

/// Discovers mounted writable block filesystems under `/mnt/*`, `/run/media/*`, `/media/*`
/// that are not yet registered as Steam libraries.
fn discover_candidate_mounts(
    mounts: &[MountEntry],
    registered_roots: &[PathBuf],
) -> Vec<CandidateMountJson> {
    let mut registered_mount_pts: HashSet<String> = HashSet::new();
    for lib in registered_roots {
        if let Some(m) = mount_for_path(mounts, lib) {
            registered_mount_pts.insert(m.mount_point.clone());
        }
    }

    let mut out = Vec::new();
    let mut seen_mp = HashSet::new();
    for m in mounts {
        if !m.device.starts_with("/dev/") || !is_real_block_fs(&m.fstype) {
            continue;
        }
        let mp = m.mount_point.as_str();
        let in_user_mount_tree = mp.starts_with("/mnt/")
            || mp.starts_with("/run/media/")
            || mp.starts_with("/media/");
        if !in_user_mount_tree {
            continue;
        }
        // Skip read-only mounts
        if m.options.split(',').any(|o| o == "ro") {
            continue;
        }
        if registered_mount_pts.contains(mp) || !seen_mp.insert(mp.to_string()) {
            continue;
        }
        let p = Path::new(mp);
        if !p.is_dir() || !is_dir_writable(p) {
            continue;
        }
        let (total_bytes, free_bytes) = stat_disk_space(p);
        if total_bytes < 2 * 1024 * 1024 * 1024 {
            continue;
        }
        out.push(CandidateMountJson {
            mount_point: mp.to_string(),
            device: m.device.clone(),
            fstype: m.fstype.clone(),
            is_ntfs_or_fat: is_ntfs_or_fat_fs(&m.fstype),
            total_bytes,
            free_bytes,
        });
    }
    out.sort_by(|a, b| b.free_bytes.cmp(&a.free_bytes));
    out
}

#[derive(Debug, Deserialize)]
struct LsblkRoot {
    #[serde(default)]
    blockdevices: Vec<LsblkDev>,
}

#[derive(Debug, Deserialize)]
struct LsblkDev {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    fstype: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    mountpoint: Option<String>,
    #[serde(default, rename = "type")]
    dev_type: Option<String>,
    #[serde(default)]
    children: Vec<LsblkDev>,
}

fn collect_unmounted_parts(devs: &[LsblkDev], out: &mut Vec<UnmountedPartitionJson>) {
    for d in devs {
        if !d.children.is_empty() {
            collect_unmounted_parts(&d.children, out);
        }
        if d.dev_type.as_deref() != Some("part") {
            continue;
        }
        if d.mountpoint.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
            continue;
        }
        let Some(fs_type) = d.fstype.as_deref() else {
            continue;
        };
        if !is_real_block_fs(fs_type) {
            continue;
        }
        let size_bytes = d.size.unwrap_or(0);
        if size_bytes < 4 * 1024 * 1024 * 1024 {
            continue;
        }
        if let Some(dev_path) = d.path.as_deref().filter(|p| p.starts_with("/dev/")) {
            out.push(UnmountedPartitionJson {
                device: dev_path.to_string(),
                label: d
                    .label
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        Path::new(dev_path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| dev_path.to_string())
                    }),
                fstype: fs_type.to_string(),
                size_bytes,
            });
        }
    }
}

pub fn parse_lsblk_unmounted(raw: &str) -> Vec<UnmountedPartitionJson> {
    let Ok(parsed) = serde_json::from_str::<LsblkRoot>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_unmounted_parts(&parsed.blockdevices, &mut out);
    out.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    out
}

fn discover_unmounted_partitions() -> Vec<UnmountedPartitionJson> {
    let Ok(out) = Command::new("lsblk")
        .args(["-J", "-b", "-o", "PATH,LABEL,FSTYPE,SIZE,MOUNTPOINT,TYPE"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_lsblk_unmounted(&String::from_utf8_lossy(&out.stdout))
}

// ── Atomic Valve `libraryfolders.vdf` Model ─────────────────────────────────

#[derive(Debug, Clone)]
pub struct VdfLibraryEntry {
    pub path: String,
    pub label: String,
    pub contentid: String,
    pub totalsize: String,
    pub update_clean_bytes_tally: String,
    pub time_last_update_verified: String,
    pub apps: BTreeMap<u32, u64>,
}

pub fn parse_libraryfolders_vdf(raw: &str) -> Vec<VdfLibraryEntry> {
    let Ok(root) = vdf::parse(raw) else {
        return Vec::new();
    };
    let section = root
        .get_obj("libraryfolders")
        .or_else(|| root.get_obj("LibraryFolders"))
        .unwrap_or(&root);

    let mut indexed: Vec<(usize, VdfLibraryEntry)> = Vec::new();
    for (k, val) in &section.entries {
        let Ok(slot) = k.parse::<usize>() else {
            continue;
        };
        let Some(obj) = val.as_obj() else {
            continue;
        };
        let Some(path) = obj.get_str("path").filter(|s| !s.is_empty()) else {
            continue;
        };
        let mut apps = BTreeMap::new();
        if let Some(apps_obj) = obj.get_obj("apps") {
            for (ak, av) in &apps_obj.entries {
                if let (Ok(aid), Some(sz_str)) = (ak.parse::<u32>(), av.as_str()) {
                    apps.insert(aid, sz_str.parse::<u64>().unwrap_or(0));
                }
            }
        }
        indexed.push((
            slot,
            VdfLibraryEntry {
                path: path.to_string(),
                label: obj.get_str("label").unwrap_or("").to_string(),
                contentid: obj.get_str("contentid").unwrap_or("0").to_string(),
                totalsize: obj.get_str("totalsize").unwrap_or("0").to_string(),
                update_clean_bytes_tally: obj
                    .get_str("update_clean_bytes_tally")
                    .unwrap_or("0")
                    .to_string(),
                time_last_update_verified: obj
                    .get_str("time_last_update_verified")
                    .unwrap_or("0")
                    .to_string(),
                apps,
            },
        ));
    }
    indexed.sort_by_key(|(slot, _)| *slot);
    indexed.into_iter().map(|(_, e)| e).collect()
}

fn escape_vdf(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn serialize_libraryfolders_vdf(entries: &[VdfLibraryEntry]) -> String {
    let mut out = String::from("\"libraryfolders\"\n{\n");
    for (idx, e) in entries.iter().enumerate() {
        out.push_str(&format!("\t\"{idx}\"\n\t{{\n"));
        out.push_str(&format!("\t\t\"path\"\t\t\"{}\"\n", escape_vdf(&e.path)));
        out.push_str(&format!("\t\t\"label\"\t\t\"{}\"\n", escape_vdf(&e.label)));
        out.push_str(&format!("\t\t\"contentid\"\t\t\"{}\"\n", escape_vdf(&e.contentid)));
        out.push_str(&format!("\t\t\"totalsize\"\t\t\"{}\"\n", escape_vdf(&e.totalsize)));
        out.push_str(&format!(
            "\t\t\"update_clean_bytes_tally\"\t\t\"{}\"\n",
            escape_vdf(&e.update_clean_bytes_tally)
        ));
        out.push_str(&format!(
            "\t\t\"time_last_update_verified\"\t\t\"{}\"\n",
            escape_vdf(&e.time_last_update_verified)
        ));
        out.push_str("\t\t\"apps\"\n\t\t{\n");
        for (aid, sz) in &e.apps {
            out.push_str(&format!("\t\t\t\"{aid}\"\t\t\"{sz}\"\n"));
        }
        out.push_str("\t\t}\n\t}\n");
    }
    out.push_str("}\n");
    out
}

fn write_atomic_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Caminho inválido sem diretório pai.".into());
    };
    fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar diretório: {e}"))?;
    let tmp = parent.join(format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("soberano"),
        std::process::id()
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&tmp)
        .map_err(|e| format!("Falha ao abrir arquivo temporário: {e}"))?;
    f.write_all(content)
        .and_then(|()| f.sync_all())
        .map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Falha ao gravar arquivo temporário: {e}")
        })?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Falha ao substituir {}: {e}", path.display())
    })
}

fn save_libraryfolders_vdf(steam_root: &Path, entries: &[VdfLibraryEntry]) -> Result<(), String> {
    let vdf_path = steam_root.join("steamapps/libraryfolders.vdf");
    if vdf_path.is_file() {
        let bak = steam_root.join("steamapps/libraryfolders.vdf.bak");
        let _ = fs::copy(&vdf_path, &bak);
    }
    let text = serialize_libraryfolders_vdf(entries);
    write_atomic_file(&vdf_path, text.as_bytes())
}

fn generate_content_id(path: &Path) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    let mut h: u64 = 1469598103934665603 ^ now;
    for b in path.as_os_str().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    // Keep strictly positive signed 64-bit integer like Valve's contentid
    let signed_pos = (h & 0x7FFF_FFFF_FFFF_FFFF).max(100_000);
    signed_pos.to_string()
}

fn load_or_init_library_entries(steam_root: &Path) -> Vec<VdfLibraryEntry> {
    let vdf_path = steam_root.join("steamapps/libraryfolders.vdf");
    let mut entries = fs::read_to_string(&vdf_path)
        .ok()
        .map(|raw| parse_libraryfolders_vdf(&raw))
        .unwrap_or_default();
    if entries.is_empty() {
        entries.push(VdfLibraryEntry {
            path: steam_root.to_string_lossy().to_string(),
            label: String::new(),
            contentid: generate_content_id(steam_root),
            totalsize: "0".into(),
            update_clean_bytes_tally: "0".into(),
            time_last_update_verified: "0".into(),
            apps: BTreeMap::new(),
        });
    }
    entries
}

fn is_forbidden_library_target(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let trimmed = s.trim_end_matches('/');
    trimmed.is_empty()
        || matches!(
            trimmed,
            "/" | "/boot" | "/boot/efi" | "/dev" | "/etc" | "/proc" | "/sys" | "/usr" | "/var" | "/root"
        )
        || trimmed.starts_with("/proc/")
        || trimmed.starts_with("/sys/")
        || trimmed.starts_with("/dev/")
        || trimmed.starts_with("/boot/")
        || trimmed.starts_with("/etc/")
        || trimmed.starts_with("/usr/")
}

pub fn add_steam_library_to_root(steam_root: &Path, raw_target: &Path) -> Result<PathBuf, String> {
    if !raw_target.is_dir() {
        return Err(format!(
            "Diretório '{}' não existe ou não está montado.",
            raw_target.display()
        ));
    }
    let target_canon = fs::canonicalize(raw_target)
        .map_err(|e| format!("Falha ao resolver caminho '{}': {e}", raw_target.display()))?;
    if is_forbidden_library_target(&target_canon) {
        return Err(format!(
            "Recusando criar biblioteca Steam em diretório de sistema '{}'.",
            target_canon.display()
        ));
    }
    if !is_dir_writable(&target_canon) {
        return Err(format!(
            "Sem permissão de escrita em '{}'. Verifique a montagem/permissões do disco.",
            target_canon.display()
        ));
    }

    let lib_root = if target_canon.join("steamapps").is_dir()
        || target_canon
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("SteamLibrary"))
            .unwrap_or(false)
    {
        target_canon.clone()
    } else {
        target_canon.join("SteamLibrary")
    };

    for sub in [
        "steamapps/common",
        "steamapps/downloading",
        "steamapps/temp",
        "steamapps/shadercache",
    ] {
        fs::create_dir_all(lib_root.join(sub))
            .map_err(|e| format!("Falha ao criar '{}': {e}", lib_root.join(sub).display()))?;
    }

    let content_id = generate_content_id(&lib_root);
    let lib_marker = lib_root.join("libraryfolder.vdf");
    if !lib_marker.exists() {
        let marker_txt = format!(
            "\"libraryfolder\"\n{{\n\t\"contentid\"\t\t\"{content_id}\"\n\t\"label\"\t\t\"\"\n}}\n"
        );
        let _ = write_atomic_file(&lib_marker, marker_txt.as_bytes());
    }

    let lib_canon = fs::canonicalize(&lib_root).unwrap_or(lib_root.clone());
    let mut entries = load_or_init_library_entries(steam_root);
    let already = entries.iter().any(|e| {
        let ec = fs::canonicalize(&e.path).unwrap_or_else(|_| PathBuf::from(&e.path));
        ec == lib_canon
    });
    if !already {
        let (total_bytes, _) = stat_disk_space(&lib_canon);
        entries.push(VdfLibraryEntry {
            path: lib_canon.to_string_lossy().to_string(),
            label: String::new(),
            contentid: content_id,
            totalsize: total_bytes.to_string(),
            update_clean_bytes_tally: "0".into(),
            time_last_update_verified: "0".into(),
            apps: BTreeMap::new(),
        });
        save_libraryfolders_vdf(steam_root, &entries)?;
    }

    Ok(lib_canon)
}

pub fn remove_steam_library_from_root(steam_root: &Path, target_lib: &Path) -> Result<(), String> {
    let steam_canon = fs::canonicalize(steam_root).unwrap_or_else(|_| steam_root.to_path_buf());
    let target_canon = fs::canonicalize(target_lib).unwrap_or_else(|_| target_lib.to_path_buf());
    if target_canon == steam_canon {
        return Err("A biblioteca principal do sistema (~/.local/share/Steam) não pode ser removida.".into());
    }

    // Refuse removing if any real game manifest still lives in this library
    let steamapps = target_canon.join("steamapps");
    if let Ok(rd) = fs::read_dir(&steamapps) {
        for ent in rd.flatten() {
            let fname = ent.file_name().to_string_lossy().to_string();
            if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                if let Ok(raw) = fs::read_to_string(ent.path()) {
                    let name = vdf::parse(&raw)
                        .ok()
                        .and_then(|o| o.get_obj("AppState").cloned())
                        .and_then(|o| o.get_str("name").map(String::from))
                        .unwrap_or_default();
                    let aid = fname
                        .trim_start_matches("appmanifest_")
                        .trim_end_matches(".acf")
                        .parse::<u32>()
                        .unwrap_or(0);
                    if !library::is_tool_or_runtime_app(aid, &name, "game") {
                        return Err(format!(
                            "Não é possível remover: o jogo '{}' ainda está instalado nesta biblioteca. Mova ou desinstale primeiro.",
                            if name.is_empty() { format!("App {aid}") } else { name }
                        ));
                    }
                }
            }
        }
    }

    let mut entries = load_or_init_library_entries(steam_root);
    let before = entries.len();
    entries.retain(|e| {
        let ec = fs::canonicalize(&e.path).unwrap_or_else(|_| PathBuf::from(&e.path));
        ec != target_canon
    });
    if entries.len() == before {
        return Err("Biblioteca não encontrada em libraryfolders.vdf.".into());
    }
    save_libraryfolders_vdf(steam_root, &entries)
}

fn update_vdf_after_move(
    steam_root: &Path,
    src_lib: &Path,
    dst_lib: &Path,
    app_id: u32,
    size_bytes: u64,
) -> Result<(), String> {
    let src_canon = fs::canonicalize(src_lib).unwrap_or_else(|_| src_lib.to_path_buf());
    let dst_canon = fs::canonicalize(dst_lib).unwrap_or_else(|_| dst_lib.to_path_buf());
    let mut entries = load_or_init_library_entries(steam_root);
    let mut found_dst = false;
    for e in &mut entries {
        let ec = fs::canonicalize(&e.path).unwrap_or_else(|_| PathBuf::from(&e.path));
        if ec == src_canon {
            e.apps.remove(&app_id);
        }
        if ec == dst_canon {
            e.apps.insert(app_id, size_bytes);
            found_dst = true;
        }
    }
    if !found_dst {
        let (total_bytes, _) = stat_disk_space(&dst_canon);
        let mut apps = BTreeMap::new();
        apps.insert(app_id, size_bytes);
        entries.push(VdfLibraryEntry {
            path: dst_canon.to_string_lossy().to_string(),
            label: String::new(),
            contentid: generate_content_id(&dst_canon),
            totalsize: total_bytes.to_string(),
            update_clean_bytes_tally: "0".into(),
            time_last_update_verified: "0".into(),
            apps,
        });
    }
    save_libraryfolders_vdf(steam_root, &entries)
}

// ── Public Headless CLI Commands ────────────────────────────────────────────

/// `--storage-json`
pub fn cmd_storage_json() -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let mounts = read_system_mounts();
    let steam_canon = env
        .steam_root
        .as_ref()
        .map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone()));

    let mut drives = Vec::new();
    let mut registered_roots = Vec::new();

    for lib in &env.libraries {
        let lib_canon = fs::canonicalize(&lib.root).unwrap_or_else(|_| lib.root.clone());
        registered_roots.push(lib_canon.clone());

        let m = mount_for_path(&mounts, &lib_canon);
        let fstype = m
            .map(|x| x.fstype.clone())
            .unwrap_or_else(|| "desconhecido".into());
        let is_ntfs = is_ntfs_or_fat_fs(&fstype);
        let is_primary = steam_canon.as_ref() == Some(&lib_canon);

        let mut games: Vec<StorageGameJson> = env
            .games
            .iter()
            .filter(|g| {
                if !g.installed
                    || g.is_runtime_tool
                    || library::is_tool_or_runtime_app(g.app_id, &g.name, "game")
                    || g.app_id == 431960
                {
                    return false;
                }
                let g_root = g
                    .library_root
                    .as_ref()
                    .map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone()));
                g_root.as_ref() == Some(&lib_canon)
            })
            .map(|g| StorageGameJson {
                app_id: g.app_id,
                name: g.name.clone(),
                size_on_disk: g.size_on_disk,
                platform: platform_slug(g.platform),
                install_dir: g
                    .install_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
            })
            .collect();
        games.sort_by(|a, b| {
            b.size_on_disk
                .cmp(&a.size_on_disk)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let steam_games_bytes: u64 = games.iter().map(|g| g.size_on_disk).sum();
        let cache_bytes = library_reclaimable_cache_bytes(&lib_canon);
        let used_total = lib.total_bytes.saturating_sub(lib.free_bytes);
        let other_used_bytes = used_total
            .saturating_sub(steam_games_bytes)
            .saturating_sub(cache_bytes);

        drives.push(StorageDriveJson {
            path: lib.root.to_string_lossy().to_string(),
            label: drive_short_label(&lib.root),
            fstype,
            is_ntfs_or_fat: is_ntfs,
            is_primary,
            total_bytes: lib.total_bytes,
            free_bytes: lib.free_bytes,
            steam_games_bytes,
            cache_bytes,
            other_used_bytes,
            games,
        });
    }

    let available_mounts = discover_candidate_mounts(&mounts, &registered_roots);
    let unmounted_partitions = discover_unmounted_partitions();

    emit_json(&StorageSnapshotJson {
        steam_root: env.steam_root.map(|p| p.to_string_lossy().to_string()),
        drives,
        available_mounts,
        unmounted_partitions,
    });
    0
}

/// `--storage-add-library <path> [--json]`
pub fn cmd_storage_add_library(raw_path: &Path) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let steam_root = env.steam_root.unwrap_or_else(|| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join(".local/share/Steam")
    });
    let _ = fs::create_dir_all(steam_root.join("steamapps/common"));
    match add_steam_library_to_root(&steam_root, raw_path) {
        Ok(created) => {
            emit_json(&serde_json::json!({
                "ok": true,
                "library_root": created.to_string_lossy(),
                "message": format!("Biblioteca Steam adicionada em {}", created.display()),
            }));
            0
        }
        Err(e) => {
            emit_json(&serde_json::json!({"ok": false, "message": e}));
            1
        }
    }
}

/// `--storage-remove-library <path> [--json]`
pub fn cmd_storage_remove_library(raw_path: &Path) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(steam_root) = env.steam_root else {
        emit_json(&serde_json::json!({
            "ok": false,
            "message": "Pasta raiz da Steam não encontrada."
        }));
        return 1;
    };
    match remove_steam_library_from_root(&steam_root, raw_path) {
        Ok(()) => {
            emit_json(&serde_json::json!({
                "ok": true,
                "library_root": raw_path.to_string_lossy(),
                "message": "Biblioteca removida do registro da Steam (nenhum arquivo pessoal foi apagado).",
            }));
            0
        }
        Err(e) => {
            emit_json(&serde_json::json!({"ok": false, "message": e}));
            1
        }
    }
}

/// `--storage-mount <device> [--json]` — safely mounts a partition via `udisksctl` (zero formatting).
pub fn cmd_storage_mount(device: &str) -> i32 {
    if !device.starts_with("/dev/")
        || device.contains("..")
        || !device
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b'-' || b == b'_')
    {
        emit_json(&serde_json::json!({
            "ok": false,
            "message": "Dispositivo inválido para montagem."
        }));
        return 1;
    }
    let out = match Command::new("udisksctl")
        .args(["mount", "-b", device])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            emit_json(&serde_json::json!({
                "ok": false,
                "message": format!("udisksctl indisponível: {e}")
            }));
            return 1;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let mount_point = stdout
            .split(" at ")
            .nth(1)
            .map(|s| s.trim().trim_end_matches('.').to_string())
            .unwrap_or_default();
        emit_json(&serde_json::json!({
            "ok": true,
            "device": device,
            "mount_point": mount_point,
            "message": if mount_point.is_empty() {
                format!("Disco {device} montado com sucesso.")
            } else {
                format!("Disco {device} montado em {mount_point}.")
            }
        }));
        0
    } else {
        emit_json(&serde_json::json!({
            "ok": false,
            "device": device,
            "message": if stderr.is_empty() { stdout } else { stderr }
        }));
        1
    }
}

/// Removes contents inside a single safe cache subdirectory (`downloading`, `temp`, `shadercache`)
/// without following symlinks and without removing the parent directory itself.
fn clean_safe_cache_subdir(dir: &Path) -> Result<u64, String> {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return Ok(0);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(0);
    }
    let before = dir_size_no_symlinks(dir);
    let rd = fs::read_dir(dir).map_err(|e| format!("Falha ao ler {}: {e}", dir.display()))?;
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if m.file_type().is_symlink() || m.is_file() {
            let _ = fs::remove_file(&p);
        } else if m.is_dir() {
            let _ = fs::remove_dir_all(&p);
        }
    }
    Ok(before)
}

pub fn clean_library_caches(lib_root: &Path) -> Result<u64, String> {
    let sa = lib_root.join("steamapps");
    if !sa.is_dir() {
        return Err("Pasta steamapps não encontrada nesta biblioteca.".into());
    }
    let mut freed = 0u64;
    for sub in ["downloading", "temp", "shadercache"] {
        freed = freed.saturating_add(clean_safe_cache_subdir(&sa.join(sub))?);
    }
    Ok(freed)
}

/// `--storage-clean-cache <library_path> [--json]`
pub fn cmd_storage_clean_cache(raw_lib: &Path) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let target_canon = match fs::canonicalize(raw_lib) {
        Ok(c) => c,
        Err(e) => {
            emit_json(&serde_json::json!({"ok": false, "message": format!("Caminho inválido: {e}")}));
            return 1;
        }
    };
    let is_registered = env.libraries.iter().any(|l| {
        let lc = fs::canonicalize(&l.root).unwrap_or_else(|_| l.root.clone());
        lc == target_canon
    });
    if !is_registered {
        emit_json(&serde_json::json!({
            "ok": false,
            "message": "Recusando limpar: diretório não é uma biblioteca Steam registrada."
        }));
        return 1;
    }
    match clean_library_caches(&target_canon) {
        Ok(freed) => {
            emit_json(&serde_json::json!({
                "ok": true,
                "library_root": target_canon.to_string_lossy(),
                "freed_bytes": freed,
            }));
            0
        }
        Err(e) => {
            emit_json(&serde_json::json!({"ok": false, "message": e}));
            1
        }
    }
}

#[derive(Debug)]
enum CopyItem {
    Dir(PathBuf),
    File { rel: PathBuf, size: u64, mode: u32 },
    Symlink { rel: PathBuf, target: PathBuf },
}

fn collect_copy_plan(src_root: &Path) -> Result<(Vec<CopyItem>, u64), String> {
    let mut items = Vec::new();
    let mut total_bytes = 0u64;
    let mut stack = vec![PathBuf::new()];
    while let Some(rel_dir) = stack.pop() {
        let abs_dir = if rel_dir.as_os_str().is_empty() {
            src_root.to_path_buf()
        } else {
            src_root.join(&rel_dir)
        };
        let rd = fs::read_dir(&abs_dir)
            .map_err(|e| format!("Falha ao ler '{}': {e}", abs_dir.display()))?;
        for ent in rd.flatten() {
            let rel = rel_dir.join(ent.file_name());
            let abs = src_root.join(&rel);
            let meta = fs::symlink_metadata(&abs)
                .map_err(|e| format!("Falha ao inspecionar '{}': {e}", abs.display()))?;
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&abs)
                    .map_err(|e| format!("Falha ao ler symlink '{}': {e}", abs.display()))?;
                items.push(CopyItem::Symlink { rel, target });
            } else if meta.is_dir() {
                items.push(CopyItem::Dir(rel.clone()));
                stack.push(rel);
            } else if meta.is_file() {
                total_bytes = total_bytes.saturating_add(meta.len());
                items.push(CopyItem::File {
                    rel,
                    size: meta.len(),
                    mode: meta.permissions().mode() & 0o777,
                });
            }
        }
    }
    Ok((items, total_bytes))
}

/// Validates a game move destination BEFORE creating any directories or copying data:
/// - Rejects nonexistent / non-directory / unapproved libraries when `approved_libs` is supplied
/// - Rejects moving onto the same library
/// - Rejects destinations nested inside the source game folder, containing the source game folder,
///   or nested inside the source library's `steamapps/common` tree.
pub fn validate_move_destination(
    src_lib: &Path,
    safe_src: &Path,
    dst_lib: &Path,
    approved_libs: Option<&[PathBuf]>,
) -> Result<(PathBuf, PathBuf), String> {
    let src_canon = fs::canonicalize(src_lib)
        .map_err(|e| format!("Biblioteca de origem inacessível: {e}"))?;
    let dst_canon = fs::canonicalize(dst_lib)
        .map_err(|e| format!("Biblioteca de destino inacessível '{}': {e}", dst_lib.display()))?;
    if !dst_canon.is_dir() {
        return Err(format!(
            "Destino '{}' não é um diretório válido.",
            dst_canon.display()
        ));
    }
    if let Some(libs) = approved_libs {
        let approved = libs.iter().any(|l| {
            let lc = fs::canonicalize(l).unwrap_or_else(|_| l.clone());
            lc == dst_canon
        });
        if !approved {
            return Err(format!(
                "Recusando mover: '{}' não é uma biblioteca Steam registrada/aprovada.",
                dst_canon.display()
            ));
        }
    }
    if src_canon == dst_canon {
        return Err("O jogo já está instalado neste disco.".into());
    }
    if dst_canon.starts_with(safe_src) || safe_src.starts_with(&dst_canon) {
        return Err(
            "Destino inválido: não pode estar dentro da pasta do jogo nem conter a pasta de origem."
                .into(),
        );
    }
    let src_common = src_canon.join("steamapps/common");
    if dst_canon.starts_with(&src_common) {
        return Err(
            "Destino inválido: a biblioteca de destino não pode ficar dentro de steamapps/common da origem."
                .into(),
        );
    }
    Ok((src_canon, dst_canon))
}

/// Core crash/cancel-safe cross-drive move engine (testable independently of Steam root).
pub fn move_game_between_libraries<F>(
    steam_root: &Path,
    src_lib: &Path,
    dst_lib: &Path,
    app_id: u32,
    game_name: &str,
    src_install_dir: &Path,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64, f64, &str),
{
    let safe_src = validate_uninstall_dir(src_lib, src_install_dir)?;
    // Enforce registered/approved library check directly inside the core Rust API too
    // (not only in the CLI wrapper).
    let approved_roots: Vec<PathBuf> = {
        let mut roots = vec![steam_root.to_path_buf()];
        let vdf_path = steam_root.join("steamapps/libraryfolders.vdf");
        if let Ok(raw) = fs::read_to_string(&vdf_path) {
            for e in parse_libraryfolders_vdf(&raw) {
                roots.push(PathBuf::from(e.path));
            }
        }
        roots
    };
    let enforce_approved = steam_root.join("steamapps/libraryfolders.vdf").is_file();
    let (src_canon, dst_canon) = validate_move_destination(
        src_lib,
        &safe_src,
        dst_lib,
        enforce_approved.then_some(approved_roots.as_slice()),
    )?;
    let dst_common = dst_canon.join("steamapps/common");
    fs::create_dir_all(&dst_common)
        .map_err(|e| format!("Falha ao preparar destino '{}': {e}", dst_common.display()))?;

    let folder_name = safe_src
        .file_name()
        .ok_or_else(|| "Nome da pasta do jogo inválido.".to_string())?
        .to_os_string();
    let final_dst = dst_canon.join("steamapps/common").join(&folder_name);
    if final_dst.starts_with(&safe_src) || safe_src.starts_with(&final_dst) {
        return Err("Destino final sobrepõe a pasta de origem do jogo.".into());
    }
    if final_dst.exists() {
        return Err(format!(
            "A pasta '{}' já existe no disco de destino. Remova ou verifique manualmente para evitar sobrescrever.",
            final_dst.display()
        ));
    }

    let src_acf = src_canon
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    let acf_bytes = fs::read(&src_acf)
        .map_err(|e| format!("Manifesto '{}' não encontrado: {e}", src_acf.display()))?;

    on_progress(0, 0, 0.0, "Calculando tamanho exato dos arquivos do jogo...");
    let (plan, total_bytes) = collect_copy_plan(&safe_src)?;

    let (_, dst_free) = stat_disk_space(&dst_canon);
    let required = total_bytes.saturating_add(MOVE_FREE_MARGIN_BYTES);
    if dst_free > 0 && dst_free < required {
        let need_gib = required as f64 / (1024.0 * 1024.0 * 1024.0);
        let free_gib = dst_free as f64 / (1024.0 * 1024.0 * 1024.0);
        return Err(format!(
            "Espaço insuficiente no destino: precisa {:.1} GiB (com margem), mas só há {:.1} GiB livres.",
            need_gib, free_gib
        ));
    }

    let staging_dst = dst_canon
        .join("steamapps/common")
        .join(format!(".soberano-move-{app_id}-{}", std::process::id()));
    if staging_dst.exists() {
        let _ = fs::remove_dir_all(&staging_dst);
    }
    fs::create_dir_all(&staging_dst)
        .map_err(|e| format!("Falha ao criar pasta temporária de movimentação: {e}"))?;

    let mounts = read_system_mounts();
    let dst_is_ntfs = mount_for_path(&mounts, &dst_canon)
        .map(|m| is_ntfs_or_fat_fs(&m.fstype))
        .unwrap_or(false);

    let copy_result: Result<u64, String> = (|| {
        let mut buf = vec![0u8; COPY_BUF_BYTES];
        let mut copied_bytes = 0u64;
        let started = Instant::now();
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);

        for item in &plan {
            if cancel.load(Ordering::Relaxed) {
                return Err("Movimentação cancelada pelo usuário (origem intacta).".into());
            }
            match item {
                CopyItem::Dir(rel) => {
                    fs::create_dir_all(staging_dst.join(rel))
                        .map_err(|e| format!("Erro ao criar subpasta {}: {e}", rel.display()))?;
                }
                CopyItem::Symlink { rel, target } => {
                    let dst_p = staging_dst.join(rel);
                    if let Some(par) = dst_p.parent() {
                        let _ = fs::create_dir_all(par);
                    }
                    if dst_is_ntfs {
                        // NTFS mounts often reject Linux symlinks; skip gracefully without failing whole move
                        let _ = std::os::unix::fs::symlink(target, &dst_p);
                    } else {
                        std::os::unix::fs::symlink(target, &dst_p).map_err(|e| {
                            format!("Erro ao recriar symlink {}: {e}", rel.display())
                        })?;
                    }
                }
                CopyItem::File { rel, size, mode } => {
                    let src_p = safe_src.join(rel);
                    let dst_p = staging_dst.join(rel);
                    if let Some(par) = dst_p.parent() {
                        fs::create_dir_all(par)
                            .map_err(|e| format!("Erro ao criar pasta pai: {e}"))?;
                    }
                    let mut fin = File::open(&src_p)
                        .map_err(|e| format!("Erro ao ler '{}': {e}", rel.display()))?;
                    let mut fout = File::create(&dst_p)
                        .map_err(|e| format!("Erro ao criar '{}': {e}", rel.display()))?;
                    let mut file_copied = 0u64;
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(
                                "Movimentação cancelada pelo usuário (origem intacta).".into(),
                            );
                        }
                        let n = fin
                            .read(&mut buf)
                            .map_err(|e| format!("Erro de leitura em '{}': {e}", rel.display()))?;
                        if n == 0 {
                            break;
                        }
                        fout.write_all(&buf[..n])
                            .map_err(|e| format!("Erro de escrita em '{}': {e}", rel.display()))?;
                        copied_bytes = copied_bytes.saturating_add(n as u64);
                        file_copied = file_copied.saturating_add(n as u64);

                        if last_emit.elapsed() >= Duration::from_millis(125) {
                            let elapsed = started.elapsed().as_secs_f64().max(0.05);
                            let speed = copied_bytes as f64 / elapsed;
                            let status = format!(
                                "Copiando {}...",
                                rel.file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(game_name)
                            );
                            on_progress(copied_bytes, total_bytes, speed, &status);
                            last_emit = Instant::now();
                        }
                    }
                    if file_copied != *size {
                        return Err(format!(
                            "Tamanho divergente ao copiar '{}' (esperado {}, copiado {}).",
                            rel.display(),
                            size,
                            file_copied
                        ));
                    }
                    if !dst_is_ntfs {
                        let _ = fs::set_permissions(&dst_p, fs::Permissions::from_mode(*mode));
                    }
                }
            }
        }
        Ok(copied_bytes)
    })();

    let copied_bytes = match copy_result {
        Ok(b) => b,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dst);
            return Err(e);
        }
    };

    on_progress(
        total_bytes,
        total_bytes,
        0.0,
        "Registrando jogo no novo disco e atualizando libraryfolders.vdf...",
    );

    // Atomic commit phase: move staging -> final destination, write dst .acf, update libraryfolders.vdf
    if let Err(e) = fs::rename(&staging_dst, &final_dst) {
        let _ = fs::remove_dir_all(&staging_dst);
        return Err(format!("Falha ao finalizar pasta no destino: {e}"));
    }

    let dst_acf = dst_canon
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    if let Err(e) = write_atomic_file(&dst_acf, &acf_bytes) {
        let _ = fs::remove_dir_all(&final_dst);
        return Err(format!("Falha ao gravar manifesto no destino: {e}"));
    }

    if let Err(e) = update_vdf_after_move(steam_root, &src_canon, &dst_canon, app_id, copied_bytes)
    {
        let _ = fs::remove_file(&dst_acf);
        let _ = fs::remove_dir_all(&final_dst);
        return Err(format!("Falha ao atualizar libraryfolders.vdf: {e}"));
    }

    // Destination is 100% committed and valid — now safely clean source manifest & folder!
    on_progress(
        total_bytes,
        total_bytes,
        0.0,
        "Limpando arquivos antigos no disco de origem...",
    );
    let _ = fs::remove_file(&src_acf);
    if let Err(e) = fs::remove_dir_all(&safe_src) {
        return Err(format!(
            "Jogo movido com sucesso para {}, mas houve erro ao remover pasta antiga: {e}",
            dst_canon.display()
        ));
    }

    Ok(copied_bytes)
}

/// `--storage-move <appid> --to <library_path> [--progress-json] [--cancel-on-stdin]`
pub fn cmd_storage_move_json(app_id: u32, dest_lib: &Path, cancel_on_stdin: bool) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(steam_root) = env.steam_root.clone() else {
        emit_json(&serde_json::json!({
            "event": "error",
            "app_id": app_id,
            "message": "Pasta raiz da Steam não encontrada."
        }));
        return 1;
    };
    let Some(game) = env.games.iter().find(|g| g.app_id == app_id && g.installed) else {
        emit_json(&serde_json::json!({
            "event": "error",
            "app_id": app_id,
            "message": format!("AppID {app_id} não está instalado localmente.")
        }));
        return 1;
    };
    let (Some(src_lib), Some(src_install_dir)) =
        (game.library_root.as_deref(), game.install_dir.as_deref())
    else {
        emit_json(&serde_json::json!({
            "event": "error",
            "app_id": app_id,
            "message": "Metadados de instalação ausentes."
        }));
        return 1;
    };

    let approved_roots: Vec<PathBuf> = env.libraries.iter().map(|l| l.root.clone()).collect();
    let safe_src = match validate_uninstall_dir(src_lib, src_install_dir) {
        Ok(p) => p,
        Err(e) => {
            emit_json(&serde_json::json!({
                "event": "error",
                "app_id": app_id,
                "message": e,
            }));
            return 1;
        }
    };
    if let Err(e) = validate_move_destination(src_lib, &safe_src, dest_lib, Some(&approved_roots)) {
        emit_json(&serde_json::json!({
            "event": "error",
            "app_id": app_id,
            "message": e,
        }));
        return 1;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    if cancel_on_stdin {
        let cancel_sig = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let mut buf = [0u8; 16];
            let mut stdin = io::stdin();
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        cancel_sig.store(true, Ordering::Relaxed);
                        break;
                    }
                    Ok(n) => {
                        if String::from_utf8_lossy(&buf[..n]).contains("cancel") {
                            cancel_sig.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
            }
        });
    }

    let gname = game.name.clone();
    let dst_label = drive_short_label(dest_lib);
    let res = move_game_between_libraries(
        &steam_root,
        src_lib,
        dest_lib,
        app_id,
        &gname,
        src_install_dir,
        cancel,
        |done, total, speed, status| {
            let pct = if total > 0 {
                ((done as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            emit_json(&serde_json::json!({
                "event": "progress",
                "app_id": app_id,
                "game_name": gname,
                "dest_label": dst_label,
                "bytes_done": done,
                "bytes_total": total,
                "speed_bps": speed,
                "percent": pct,
                "status": status,
            }));
        },
    );

    match res {
        Ok(bytes) => {
            emit_json(&serde_json::json!({
                "event": "finished",
                "app_id": app_id,
                "game_name": game.name,
                "from": src_lib.to_string_lossy(),
                "to": dest_lib.to_string_lossy(),
                "bytes": bytes,
            }));
            0
        }
        Err(e) => {
            emit_json(&serde_json::json!({
                "event": "error",
                "app_id": app_id,
                "message": e,
            }));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_mounts_and_detects_ntfs_and_escapes() {
        let raw = "/dev/nvme1n1p2 / ext4 rw,noatime 0 0\n\
/dev/sda1 /mnt/My\\040Games ntfs3 rw,uid=1000 0 0\n\
/dev/nvme2n1p1 /mnt/nvme-data ext4 rw,noatime 0 0\n";
        let ms = parse_proc_mounts(raw);
        assert_eq!(ms.len(), 3);
        assert_eq!(ms[1].mount_point, "/mnt/My Games");
        assert!(is_ntfs_or_fat_fs(&ms[1].fstype));
        assert!(!is_ntfs_or_fat_fs(&ms[2].fstype));
    }

    #[test]
    fn parses_lsblk_unmounted_partitions_safely() {
        let raw = r#"{
          "blockdevices": [
            {
              "path": "/dev/nvme0n1", "type": "disk", "size": 1000000000000,
              "children": [
                {"path": "/dev/nvme0n1p1", "type": "part", "fstype": "vfat", "size": 536870912, "mountpoint": "/boot"},
                {"path": "/dev/nvme0n1p2", "type": "part", "label": "JogosExtra", "fstype": "ext4", "size": 500000000000, "mountpoint": null},
                {"path": "/dev/nvme0n1p3", "type": "part", "label": "Swap", "fstype": "swap", "size": 16000000000, "mountpoint": null}
              ]
            }
          ]
        }"#;
        let parts = parse_lsblk_unmounted(raw);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].device, "/dev/nvme0n1p2");
        assert_eq!(parts[0].label, "JogosExtra");
        assert_eq!(parts[0].fstype, "ext4");
    }

    #[test]
    fn roundtrips_libraryfolders_vdf_and_adds_removes_libraries() {
        let base = std::env::temp_dir().join(format!("soberano-stor-vdf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let steam_root = base.join("Steam");
        let extra_disk = base.join("disk2");
        fs::create_dir_all(steam_root.join("steamapps/common")).unwrap();
        fs::create_dir_all(&extra_disk).unwrap();

        let created = add_steam_library_to_root(&steam_root, &extra_disk).unwrap();
        assert!(created.ends_with("SteamLibrary"));
        assert!(created.join("steamapps/common").is_dir());
        assert!(created.join("libraryfolder.vdf").is_file());

        let raw = fs::read_to_string(steam_root.join("steamapps/libraryfolders.vdf")).unwrap();
        let parsed = parse_libraryfolders_vdf(&raw);
        assert_eq!(parsed.len(), 2);

        // Removing primary root must fail
        assert!(remove_steam_library_from_root(&steam_root, &steam_root).is_err());

        // Removing empty extra library succeeds
        remove_steam_library_from_root(&steam_root, &created).unwrap();
        let raw2 = fs::read_to_string(steam_root.join("steamapps/libraryfolders.vdf")).unwrap();
        assert_eq!(parse_libraryfolders_vdf(&raw2).len(), 1);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn moves_game_atomically_between_libraries_and_rolls_back_on_cancel() {
        let base = std::env::temp_dir().join(format!("soberano-stor-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let steam_root = base.join("Steam");
        let dst_lib = base.join("NVMe/SteamLibrary");
        let game_dir = steam_root.join("steamapps/common/TestGame");
        fs::create_dir_all(game_dir.join("bin")).unwrap();
        fs::create_dir_all(dst_lib.join("steamapps/common")).unwrap();
        fs::write(game_dir.join("bin/game.bin"), vec![0xABu8; 65536]).unwrap();
        fs::write(
            steam_root.join("steamapps/appmanifest_777001.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"777001\"\n\t\"name\"\t\"TestGame\"\n\t\"installdir\"\t\"TestGame\"\n}\n",
        )
        .unwrap();

        // 1) Cancelled move MUST leave source 100% untouched and leave no junk at destination
        let pre_cancel = Arc::new(AtomicBool::new(true));
        let err = move_game_between_libraries(
            &steam_root,
            &steam_root,
            &dst_lib,
            777001,
            "TestGame",
            &game_dir,
            pre_cancel,
            |_, _, _, _| {},
        );
        assert!(err.is_err());
        assert!(game_dir.join("bin/game.bin").is_file());
        assert!(!dst_lib.join("steamapps/common/TestGame").exists());

        // 1b) If libraryfolders.vdf exists, core API itself rejects unapproved dst_lib!
        let vdf_seed = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            steam_root.display()
        );
        fs::write(steam_root.join("steamapps/libraryfolders.vdf"), vdf_seed).unwrap();
        let unapproved_err = move_game_between_libraries(
            &steam_root,
            &steam_root,
            &dst_lib,
            777001,
            "TestGame",
            &game_dir,
            Arc::new(AtomicBool::new(false)),
            |_, _, _, _| {},
        );
        assert!(unapproved_err.is_err());
        assert!(game_dir.join("bin/game.bin").is_file());
        assert!(!dst_lib.join("steamapps/common/TestGame").exists());

        // Register dst_lib properly via libraryfolders.vdf before running full move
        add_steam_library_to_root(&steam_root, dst_lib.parent().unwrap()).unwrap();

        // 2) Full move commits dst folder, dst .acf, libraryfolders.vdf, then cleans source
        let ok_flag = Arc::new(AtomicBool::new(false));
        let moved = move_game_between_libraries(
            &steam_root,
            &steam_root,
            &dst_lib,
            777001,
            "TestGame",
            &game_dir,
            ok_flag,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(moved, 65536);
        assert!(!game_dir.exists());
        assert!(!steam_root.join("steamapps/appmanifest_777001.acf").exists());
        assert!(dst_lib.join("steamapps/common/TestGame/bin/game.bin").is_file());
        assert!(dst_lib.join("steamapps/appmanifest_777001.acf").is_file());

        let vdf_raw = fs::read_to_string(steam_root.join("steamapps/libraryfolders.vdf")).unwrap();
        let entries = parse_libraryfolders_vdf(&vdf_raw);
        assert!(entries.iter().any(|e| e.apps.get(&777001) == Some(&65536)));

        // 3) Clean cache never touches common/ or compatdata/
        fs::create_dir_all(dst_lib.join("steamapps/downloading/123")).unwrap();
        fs::write(dst_lib.join("steamapps/downloading/123/part.bin"), vec![1u8; 4096]).unwrap();
        fs::create_dir_all(dst_lib.join("steamapps/compatdata/777001")).unwrap();
        fs::write(dst_lib.join("steamapps/compatdata/777001/save.dat"), b"keep").unwrap();
        let freed = clean_library_caches(&dst_lib).unwrap();
        assert_eq!(freed, 4096);
        assert!(dst_lib.join("steamapps/common/TestGame/bin/game.bin").is_file());
        assert!(dst_lib.join("steamapps/compatdata/777001/save.dat").is_file());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn move_rejects_destination_inside_source_and_unapproved_libraries() {
        let base = std::env::temp_dir().join(format!(
            "soberano-stor-guard-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let src_lib = base.join("SteamA");
        let approved_dst = base.join("SteamB");
        let rogue_dst = base.join("RandomDir");
        let game_dir = src_lib.join("steamapps/common/MyGame");
        let inside_game = game_dir.join("nested_lib");
        let inside_common = src_lib.join("steamapps/common/OtherLib");
        fs::create_dir_all(&inside_game).unwrap();
        fs::create_dir_all(&inside_common).unwrap();
        fs::create_dir_all(&approved_dst).unwrap();
        fs::create_dir_all(&rogue_dst).unwrap();

        let safe_src = validate_uninstall_dir(&src_lib, &game_dir).unwrap();
        let approved = vec![src_lib.clone(), approved_dst.clone()];

        // Destination inside source game folder MUST fail
        assert!(validate_move_destination(&src_lib, &safe_src, &inside_game, None).is_err());
        // Destination inside source steamapps/common MUST fail
        assert!(validate_move_destination(&src_lib, &safe_src, &inside_common, None).is_err());
        // Unapproved random folder MUST fail when approved_libs is enforced
        assert!(
            validate_move_destination(&src_lib, &safe_src, &rogue_dst, Some(&approved)).is_err()
        );
        // Approved separate library succeeds
        assert!(
            validate_move_destination(&src_lib, &safe_src, &approved_dst, Some(&approved)).is_ok()
        );

        let _ = fs::remove_dir_all(&base);
    }
}
