//! Native Freedesktop XDG user directories, Trash path, complete Linux disk/volume
//! discovery (`lsblk` + `/proc/mounts` + GVFS/UDisks2 `gio::VolumeMonitor`),
//! on-demand mount/unmount, direct `.AppImage` / `.desktop` / executable launcher,
//! MIME application discovery, and terminal launch.

use crate::config::home_dir;
use crate::fs_model::{disk_space, human_size, DiskSpace};
use crate::fs_ops::{command_exists, set_executable};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::CStr;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct PlaceEntry {
    pub label: String,
    pub icon: &'static str,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct MountEntry {
    pub name: String,
    pub subtitle: String,
    pub icon: String,
    pub root: Option<PathBuf>,
    pub device: Option<String>,
    pub fstype: Option<String>,
    pub model: Option<String>,
    pub size_bytes: Option<u64>,
    pub space: Option<DiskSpace>,
    pub is_mounted: bool,
    pub is_removable: bool,
    pub can_unmount: bool,
    pub mount_obj: Option<gio::Mount>,
    pub volume_obj: Option<gio::Volume>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecKind {
    AppImage { executable: bool },
    DesktopFile,
    Script { executable: bool },
    ElfBinary { executable: bool },
    Regular,
}

pub fn trash_files_dir() -> PathBuf {
    let data = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".local/share"));
    data.join("Trash/files")
}

pub fn standard_places() -> Vec<PlaceEntry> {
    let home = home_dir();
    let xdg = parse_user_dirs(&home);
    let mut places = vec![PlaceEntry {
        label: "Início".to_string(),
        icon: "user-home",
        path: home.clone(),
    }];

    let defs = [
        ("XDG_DESKTOP_DIR", "Área de Trabalho", "user-desktop", "Desktop"),
        ("XDG_DOWNLOAD_DIR", "Downloads", "folder-download", "Downloads"),
        ("XDG_DOCUMENTS_DIR", "Documentos", "folder-documents", "Documents"),
        ("XDG_PICTURES_DIR", "Imagens", "folder-pictures", "Pictures"),
        ("XDG_MUSIC_DIR", "Música", "folder-music", "Music"),
        ("XDG_VIDEOS_DIR", "Vídeos", "folder-videos", "Videos"),
    ];
    let mut seen: HashSet<PathBuf> = HashSet::new();
    seen.insert(home.clone());

    for (key, label, icon, fallback) in defs {
        let p = xdg
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| home.join(fallback));
        if p.is_dir() && seen.insert(p.clone()) {
            places.push(PlaceEntry {
                label: label.to_string(),
                icon,
                path: p,
            });
        }
    }

    let trash = trash_files_dir();
    let _ = fs::create_dir_all(&trash);
    places.push(PlaceEntry {
        label: "Lixeira".to_string(),
        icon: "user-trash",
        path: trash,
    });

    places
}

fn parse_user_dirs(home: &Path) -> Vec<(String, PathBuf)> {
    let cfg = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".config"))
        .join("user-dirs.dirs");
    let Ok(raw) = fs::read_to_string(cfg) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('"');
        let resolved = if let Some(rest) = v.strip_prefix("$HOME/") {
            home.join(rest)
        } else if v == "$HOME" {
            home.to_path_buf()
        } else {
            PathBuf::from(v)
        };
        out.push((k.trim().to_string(), resolved));
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BlockInfo {
    pub name: String,
    pub path: String,
    pub dev_type: String,
    pub fstype: String,
    pub size_bytes: u64,
    pub label: String,
    pub partlabel: String,
    pub mountpoint: String,
    pub removable: bool,
    pub hotplug: bool,
    pub tran: String,
    pub model: String,
    pub parttype: String,
}

fn unescape_lsblk_val(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'x' {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 2..i + 4]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v as char);
                    i += 4;
                    continue;
                }
            }
        } else if bytes[i] == b'\\' && i + 1 < bytes.len() {
            out.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Parses `lsblk -P -b -o NAME,KNAME,PATH,TYPE,FSTYPE,SIZE,LABEL,PARTLABEL,MOUNTPOINT,RM,HOTPLUG,TRAN,MODEL,PARTTYPE`
/// and propagates parent disk metadata (`MODEL`, `TRAN`, `RM`, `HOTPLUG`) down to child partitions.
pub(crate) fn parse_lsblk_pairs(raw: &str) -> Vec<BlockInfo> {
    let mut rows = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut info = BlockInfo::default();
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let key_start = i;
            while i < bytes.len() && bytes[i] != b'=' {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let key = &trimmed[key_start..i];
            i += 1; // skip '='
            if i >= bytes.len() || bytes[i] != b'"' {
                break;
            }
            i += 1; // skip opening '"'
            let val_start = i;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    break;
                }
                i += 1;
            }
            let val = unescape_lsblk_val(&trimmed[val_start..i.min(bytes.len())]);
            if i < bytes.len() {
                i += 1; // skip closing '"'
            }
            match key {
                "NAME" => info.name = val,
                "PATH" => info.path = val,
                "TYPE" => info.dev_type = val,
                "FSTYPE" => info.fstype = val,
                "SIZE" => info.size_bytes = val.parse().unwrap_or(0),
                "LABEL" => info.label = val,
                "PARTLABEL" => info.partlabel = val,
                "MOUNTPOINT" => info.mountpoint = val,
                "RM" => info.removable = val == "1" || val.eq_ignore_ascii_case("true"),
                "HOTPLUG" => info.hotplug = val == "1" || val.eq_ignore_ascii_case("true"),
                "TRAN" => info.tran = val,
                "MODEL" => info.model = val.trim().to_string(),
                "PARTTYPE" => info.parttype = val,
                _ => {}
            }
        }
        if !info.name.is_empty() {
            rows.push(info);
        }
    }

    // Propagate parent disk MODEL / TRAN / RM / HOTPLUG to child partitions
    let mut disk_meta: HashMap<String, (String, String, bool, bool)> = HashMap::new();
    for r in &rows {
        if r.dev_type == "disk" {
            disk_meta.insert(
                r.name.clone(),
                (r.model.clone(), r.tran.clone(), r.removable, r.hotplug),
            );
        }
    }
    for r in &mut rows {
        if r.dev_type != "disk" {
            let parent = parent_disk_name(&r.name);
            if let Some((model, tran, rm, hp)) = disk_meta.get(&parent) {
                if r.model.is_empty() {
                    r.model = model.clone();
                }
                if r.tran.is_empty() {
                    r.tran = tran.clone();
                }
                r.removable = r.removable || *rm;
                r.hotplug = r.hotplug || *hp;
            }
        }
    }
    rows
}

fn parent_disk_name(name: &str) -> String {
    if let Some(pos) = name.rfind('p') {
        if pos > 0
            && (name.starts_with("nvme") || name.starts_with("mmcblk") || name.starts_with("nbd"))
            && name[pos + 1..].chars().all(|c| c.is_ascii_digit())
            && !name[pos + 1..].is_empty()
        {
            return name[..pos].to_string();
        }
    }
    name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

pub(crate) fn parse_proc_mounts(raw: &str) -> Vec<(String, PathBuf, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(dev) = parts.next() else { continue };
        let Some(mp) = parts.next() else { continue };
        let Some(fs) = parts.next() else { continue };
        if !dev.starts_with("/dev/") {
            continue;
        }
        let unescaped = mp
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\");
        out.push((dev.to_string(), PathBuf::from(unescaped), fs.to_string()));
    }
    out
}

fn read_lsblk_blocks() -> Vec<BlockInfo> {
    let Ok(out) = Command::new("lsblk")
        .args([
            "-P",
            "-b",
            "-o",
            "NAME,KNAME,PATH,TYPE,FSTYPE,SIZE,LABEL,PARTLABEL,MOUNTPOINT,RM,HOTPLUG,TRAN,MODEL,PARTTYPE",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_lsblk_pairs(&String::from_utf8_lossy(&out.stdout))
}

fn is_system_hidden_mountpoint(mp: &str) -> bool {
    matches!(
        mp,
        "/boot"
            | "/boot/efi"
            | "/efi"
            | "[SWAP]"
            | "/var/log"
            | "/var/cache"
            | "/var/tmp"
            | "/.snapshots"
            | "/nix/store"
    ) || mp.starts_with("/snap/")
        || mp.starts_with("/var/lib/docker")
        || mp.starts_with("/var/lib/containers")
}

fn is_ignored_block(b: &BlockInfo) -> bool {
    if b.name.starts_with("zram")
        || b.name.starts_with("loop")
        || b.name.starts_with("ram")
        || b.name.starts_with("sr")
    {
        return true;
    }
    if b.dev_type == "disk" && b.fstype.is_empty() {
        return true;
    }
    let fs = b.fstype.to_ascii_lowercase();
    if fs.is_empty()
        || matches!(
            fs.as_str(),
            "swap" | "linux_raid_member" | "lvm2_member" | "squashfs"
        )
    {
        return true;
    }
    if !b.mountpoint.is_empty() && is_system_hidden_mountpoint(&b.mountpoint) {
        return true;
    }
    // Skip EFI System Partitions & tiny Ventoy EFI helper slices (keeps sidebar focused on real user storage)
    let pt = b.parttype.to_ascii_lowercase();
    let lbl = b.label.to_ascii_uppercase();
    if pt == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b"
        || pt == "0xef"
        || ((lbl == "VTOYEFI" || lbl == "EFI" || lbl == "ESP")
            && fs == "vfat"
            && b.size_bytes <= 512 * 1024 * 1024)
    {
        return true;
    }
    false
}

fn pick_block_label(b: &BlockInfo) -> String {
    if !b.label.trim().is_empty() {
        return b.label.trim().to_string();
    }
    let pl = b.partlabel.trim();
    if !pl.is_empty()
        && !matches!(
            pl.to_ascii_lowercase().as_str(),
            "primary" | "root" | "basic data partition" | "microsoft basic data" | "linux filesystem"
        )
    {
        return pl.to_string();
    }
    if !b.mountpoint.is_empty() && b.mountpoint != "/" {
        if let Some(base) = Path::new(&b.mountpoint).file_name().and_then(|s| s.to_str()) {
            if !base.is_empty() {
                return base.to_string();
            }
        }
    }
    if !b.model.is_empty() {
        return if b.size_bytes > 0 {
            format!("{} ({})", b.model, human_size(b.size_bytes))
        } else {
            b.model.clone()
        };
    }
    b.name.clone()
}

fn pick_block_icon(b: &BlockInfo) -> String {
    let tran = b.tran.to_ascii_lowercase();
    let model = b.model.to_ascii_lowercase();
    if b.removable || b.hotplug || tran == "usb" {
        "drive-removable-media-usb".to_string()
    } else if tran == "nvme" || model.contains("ssd") || model.contains("nvme") {
        "drive-harddisk-solidstate".to_string()
    } else {
        "drive-harddisk".to_string()
    }
}

fn format_mount_subtitle(
    fstype: Option<&str>,
    mountpoint: Option<&Path>,
    space: Option<DiskSpace>,
    size_bytes: Option<u64>,
    is_mounted: bool,
) -> String {
    let fs = fstype.filter(|s| !s.is_empty()).unwrap_or("disco");
    if is_mounted {
        if let Some(sp) = space {
            format!("{} • {} livre", fs, human_size(sp.free_bytes))
        } else if let Some(mp) = mountpoint {
            format!("{} • {}", fs, mp.display())
        } else {
            fs.to_string()
        }
    } else if let Some(sz) = size_bytes.filter(|&s| s > 0) {
        format!("{} • {} • montar", fs, human_size(sz))
    } else {
        format!("{} • montar", fs)
    }
}

/// Enumerates ALL user-relevant disks and volumes:
/// 1. Root filesystem `/` (enriched with `lsblk` device/fstype/model)
/// 2. All mounted real partitions from `lsblk` + `/proc/mounts` (including static `/mnt/*`!)
/// 3. All GVFS / UDisks2 mounts (MTP phones, SMB, SFTP, removable media)
/// 4. All unmounted block partitions & removable USB volumes (clickable to mount on demand!)
pub fn list_mounts() -> Vec<MountEntry> {
    let blocks = read_lsblk_blocks();
    let proc_raw = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let proc_mounts = parse_proc_mounts(&proc_raw);

    // Build lookup maps from GIO VolumeMonitor so we attach real gio::Mount & gio::Volume handles
    let mon = gio::VolumeMonitor::get();
    let gio_mounts = mon.mounts();
    let gio_volumes = mon.volumes();

    let mut gio_mount_by_root: HashMap<PathBuf, gio::Mount> = HashMap::new();
    for m in &gio_mounts {
        if m.is_shadowed() {
            continue;
        }
        if let Some(p) = m.root().path() {
            gio_mount_by_root.insert(p, m.clone());
        }
    }

    let mut gio_vol_by_dev: HashMap<String, gio::Volume> = HashMap::new();
    for v in &gio_volumes {
        if let Some(dev) = v.identifier("unix-device") {
            gio_vol_by_dev.insert(dev.to_string(), v.clone());
        }
    }

    let mut proc_by_dev: HashMap<String, (PathBuf, String)> = HashMap::new();
    for (dev, mp, fs) in &proc_mounts {
        proc_by_dev
            .entry(dev.clone())
            .or_insert_with(|| (mp.clone(), fs.clone()));
    }

    let mut seen_roots: HashSet<PathBuf> = HashSet::new();
    let mut seen_devs: HashSet<String> = HashSet::new();

    // 1. Root filesystem `/` always first
    let root_path = PathBuf::from("/");
    seen_roots.insert(root_path.clone());
    let root_block = blocks.iter().find(|b| b.mountpoint == "/");
    let root_dev = root_block
        .map(|b| b.path.clone())
        .or_else(|| {
            proc_mounts
                .iter()
                .find(|(_, mp, _)| mp == Path::new("/"))
                .map(|(d, _, _)| d.clone())
        });
    if let Some(ref d) = root_dev {
        seen_devs.insert(d.clone());
    }
    let root_fs = root_block
        .map(|b| b.fstype.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            proc_mounts
                .iter()
                .find(|(_, mp, _)| mp == Path::new("/"))
                .map(|(_, _, fs)| fs.clone())
        });
    let root_space = disk_space(&root_path);
    let root_icon = root_block
        .map(pick_block_icon)
        .unwrap_or_else(|| "drive-harddisk".to_string());
    let root_model = root_block
        .map(|b| b.model.clone())
        .filter(|s| !s.is_empty());
    let root_size = root_block
        .map(|b| b.size_bytes)
        .filter(|&s| s > 0)
        .or_else(|| root_space.map(|sp| sp.total_bytes));

    let mut mounted_entries = vec![MountEntry {
        name: "Sistema (/)".to_string(),
        subtitle: format_mount_subtitle(
            root_fs.as_deref(),
            Some(&root_path),
            root_space,
            root_size,
            true,
        ),
        icon: root_icon,
        root: Some(root_path),
        device: root_dev,
        fstype: root_fs,
        model: root_model,
        size_bytes: root_size,
        space: root_space,
        is_mounted: true,
        is_removable: false,
        can_unmount: false,
        mount_obj: None,
        volume_obj: None,
    }];

    let mut unmounted_entries: Vec<MountEntry> = Vec::new();

    // 2. All real block devices from `lsblk` (mounted static `/mnt/*`, removable, and unmounted!)
    for b in &blocks {
        if is_ignored_block(b) {
            continue;
        }
        if !b.path.is_empty() && seen_devs.contains(&b.path) {
            continue;
        }

        // Resolve mountpoint from lsblk or /proc/mounts
        let mp_opt = if !b.mountpoint.is_empty() {
            Some(PathBuf::from(&b.mountpoint))
        } else {
            proc_by_dev.get(&b.path).map(|(mp, _)| mp.clone())
        };

        if let Some(mp) = mp_opt {
            if mp == Path::new("/") || is_system_hidden_mountpoint(&mp.to_string_lossy()) {
                continue;
            }
            if !mp.exists() || !seen_roots.insert(mp.clone()) {
                continue;
            }
            if !b.path.is_empty() {
                seen_devs.insert(b.path.clone());
            }
            let mobj = gio_mount_by_root.get(&mp).cloned();
            let vobj = gio_vol_by_dev.get(&b.path).cloned();
            let space = disk_space(&mp);
            let fstype = if !b.fstype.is_empty() {
                Some(b.fstype.clone())
            } else {
                proc_by_dev.get(&b.path).map(|(_, fs)| fs.clone())
            };
            let is_removable = b.removable || b.hotplug || b.tran.eq_ignore_ascii_case("usb");
            let can_unmount = mobj
                .as_ref()
                .map(|m| m.can_unmount() || m.can_eject())
                .unwrap_or(is_removable);
            let name = pick_block_label(b);
            let subtitle = format_mount_subtitle(
                fstype.as_deref(),
                Some(&mp),
                space,
                Some(b.size_bytes),
                true,
            );
            mounted_entries.push(MountEntry {
                name,
                subtitle,
                icon: pick_block_icon(b),
                root: Some(mp),
                device: if b.path.is_empty() { None } else { Some(b.path.clone()) },
                fstype,
                model: if b.model.is_empty() { None } else { Some(b.model.clone()) },
                size_bytes: if b.size_bytes > 0 { Some(b.size_bytes) } else { space.map(|s| s.total_bytes) },
                space,
                is_mounted: true,
                is_removable,
                can_unmount,
                mount_obj: mobj,
                volume_obj: vobj,
            });
        } else {
            // Unmounted real partition (e.g. plugged-in USB stick like Ventoy or unmounted internal drive)
            if !b.path.is_empty() {
                seen_devs.insert(b.path.clone());
            }
            let vobj = gio_vol_by_dev.get(&b.path).cloned();
            let fstype = if !b.fstype.is_empty() {
                Some(b.fstype.clone())
            } else {
                None
            };
            let is_removable = b.removable || b.hotplug || b.tran.eq_ignore_ascii_case("usb");
            let name = pick_block_label(b);
            let subtitle = format_mount_subtitle(
                fstype.as_deref(),
                None,
                None,
                Some(b.size_bytes),
                false,
            );
            unmounted_entries.push(MountEntry {
                name,
                subtitle,
                icon: pick_block_icon(b),
                root: None,
                device: if b.path.is_empty() { None } else { Some(b.path.clone()) },
                fstype,
                model: if b.model.is_empty() { None } else { Some(b.model.clone()) },
                size_bytes: if b.size_bytes > 0 { Some(b.size_bytes) } else { None },
                space: None,
                is_mounted: false,
                is_removable,
                can_unmount: false,
                mount_obj: None,
                volume_obj: vobj,
            });
        }
    }

    // 3. Fallback `/proc/mounts` entries not present in lsblk (e.g. if lsblk was missing)
    for (dev, mp, fs) in &proc_mounts {
        if is_system_hidden_mountpoint(&mp.to_string_lossy())
            || seen_roots.contains(mp)
            || seen_devs.contains(dev)
            || !mp.exists()
        {
            continue;
        }
        seen_roots.insert(mp.clone());
        seen_devs.insert(dev.clone());
        let space = disk_space(mp);
        let mobj = gio_mount_by_root.get(mp).cloned();
        let name = mp
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(dev.as_str())
            .to_string();
        mounted_entries.push(MountEntry {
            name,
            subtitle: format_mount_subtitle(Some(fs), Some(mp), space, None, true),
            icon: "drive-harddisk".to_string(),
            root: Some(mp.clone()),
            device: Some(dev.clone()),
            fstype: Some(fs.clone()),
            model: None,
            size_bytes: space.map(|s| s.total_bytes),
            space,
            is_mounted: true,
            is_removable: mp.starts_with("/run/media") || mp.starts_with("/media"),
            can_unmount: mobj
                .as_ref()
                .map(|m| m.can_unmount() || m.can_eject())
                .unwrap_or(false),
            mount_obj: mobj,
            volume_obj: None,
        });
    }

    // 4. GVFS virtual/remote/MTP mounts not backed by `/dev/*`
    for m in gio_mounts {
        if m.is_shadowed() {
            continue;
        }
        let Some(p) = m.root().path() else {
            continue;
        };
        if !p.exists() || !seen_roots.insert(p.clone()) {
            continue;
        }
        let name = m.name().to_string();
        let is_remote = p.to_string_lossy().contains("gvfs");
        let icon = if m.can_eject() {
            "drive-removable-media-usb".to_string()
        } else if is_remote {
            "folder-remote".to_string()
        } else {
            "drive-harddisk".to_string()
        };
        let space = disk_space(&p);
        mounted_entries.push(MountEntry {
            name,
            subtitle: format_mount_subtitle(
                if is_remote { Some("gvfs") } else { None },
                Some(&p),
                space,
                None,
                true,
            ),
            icon,
            root: Some(p),
            device: None,
            fstype: if is_remote { Some("gvfs".to_string()) } else { None },
            model: None,
            size_bytes: space.map(|s| s.total_bytes),
            space,
            is_mounted: true,
            is_removable: m.can_eject(),
            can_unmount: m.can_unmount() || m.can_eject(),
            mount_obj: Some(m),
            volume_obj: None,
        });
    }

    // 5. Any unmounted GIO volumes missed by lsblk (e.g. encrypted/removable GVFS volumes)
    for v in gio_volumes {
        if v.get_mount().is_some() || !v.can_mount() {
            continue;
        }
        let dev = v.identifier("unix-device").map(|s| s.to_string());
        if let Some(ref d) = dev {
            if seen_devs.contains(d) {
                continue;
            }
            seen_devs.insert(d.clone());
        }
        let name = v.name().to_string();
        unmounted_entries.push(MountEntry {
            name,
            subtitle: "volume • desmontado".to_string(),
            icon: "drive-removable-media-usb".to_string(),
            root: None,
            device: dev,
            fstype: None,
            model: None,
            size_bytes: None,
            space: None,
            is_mounted: false,
            is_removable: v.can_eject(),
            can_unmount: false,
            mount_obj: None,
            volume_obj: Some(v),
        });
    }

    mounted_entries.extend(unmounted_entries);
    mounted_entries
}

/// Mounts an unmounted volume (preferring native GIO/UDisks2 async mount, falling back
/// to `udisksctl mount -b` off-thread) and invokes `on_done` with the resulting path.
pub fn mount_entry(entry: &MountEntry, on_done: impl FnOnce(Result<PathBuf, String>) + 'static) {
    if let Some(root) = &entry.root {
        on_done(Ok(root.clone()));
        return;
    }

    let cb = std::rc::Rc::new(std::cell::RefCell::new(Some(on_done)));
    if let Some(vol) = &entry.volume_obj {
        let vol_clone = vol.clone();
        let dev_fallback = entry.device.clone();
        let cb_gio = std::rc::Rc::clone(&cb);
        vol.mount(
            gio::MountMountFlags::NONE,
            gio::MountOperation::NONE,
            gio::Cancellable::NONE,
            move |res| {
                if let Some(done) = cb_gio.borrow_mut().take() {
                    match res {
                        Ok(()) => {
                            if let Some(p) = vol_clone.get_mount().and_then(|m| m.root().path()) {
                                done(Ok(p));
                            } else if let Some(dev) = dev_fallback {
                                if let Some(mp) = find_mountpoint_for_device(&dev) {
                                    done(Ok(mp));
                                } else {
                                    done(Err("Volume montado, mas ponto de montagem não localizado.".to_string()));
                                }
                            } else {
                                done(Err("Volume montado sem caminho local.".to_string()));
                            }
                        }
                        Err(e) => done(Err(format!("Falha ao montar: {e}"))),
                    }
                }
            },
        );
        return;
    }

    let Some(dev) = entry.device.clone() else {
        if let Some(done) = cb.borrow_mut().take() {
            done(Err("Dispositivo sem caminho de bloco para montagem.".to_string()));
        }
        return;
    };
    if !command_exists("udisksctl") {
        if let Some(done) = cb.borrow_mut().take() {
            done(Err("Utilitário udisksctl não encontrado para montar o volume.".to_string()));
        }
        return;
    }

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let out = Command::new("udisksctl")
            .args(["mount", "-b", &dev, "--no-user-interaction"])
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        let res = match out {
            Ok(o) if o.status.success() => {
                find_mountpoint_for_device(&dev).ok_or_else(|| {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    parse_udisks_mount_stdout(&stdout)
                        .unwrap_or_else(|| PathBuf::from("/run/media"))
                }).or_else(|p| if p.is_dir() { Ok(p) } else { Err("Montado, mas diretório não localizado.".to_string()) })
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                Err(if err.is_empty() {
                    format!("Falha ao montar {dev}.")
                } else {
                    err
                })
            }
            Err(e) => Err(format!("Falha ao chamar udisksctl: {e}")),
        };
        let _ = tx.send(res);
    });

    glib::timeout_add_local(Duration::from_millis(30), move || match rx.try_recv() {
        Ok(res) => {
            if let Some(done) = cb.borrow_mut().take() {
                done(res);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn find_mountpoint_for_device(dev: &str) -> Option<PathBuf> {
    let raw = fs::read_to_string("/proc/mounts").ok()?;
    parse_proc_mounts(&raw)
        .into_iter()
        .find(|(d, _, _)| d == dev)
        .map(|(_, mp, _)| mp)
}

fn parse_udisks_mount_stdout(stdout: &str) -> Option<PathBuf> {
    // Example: "Mounted /dev/sdc1 at /run/media/user/Ventoy."
    let idx = stdout.find(" at ")?;
    let tail = stdout[idx + 4..].trim().trim_end_matches('.');
    if tail.starts_with('/') {
        Some(PathBuf::from(tail))
    } else {
        None
    }
}

pub fn unmount_entry(entry: &MountEntry, on_done: impl FnOnce(Result<(), String>) + 'static) {
    if let Some(mount) = &entry.mount_obj {
        unmount_drive(mount, on_done);
        return;
    }
    let Some(dev) = entry.device.clone() else {
        on_done(Err("Este volume não pode ser desmontado diretamente.".to_string()));
        return;
    };
    if !command_exists("udisksctl") {
        on_done(Err("Utilitário udisksctl não encontrado.".to_string()));
        return;
    }
    let cb = std::rc::Rc::new(std::cell::RefCell::new(Some(on_done)));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let out = Command::new("udisksctl")
            .args(["unmount", "-b", &dev, "--no-user-interaction"])
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        let res = match out {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(format!("Falha ao chamar udisksctl: {e}")),
        };
        let _ = tx.send(res);
    });
    glib::timeout_add_local(Duration::from_millis(30), move || match rx.try_recv() {
        Ok(res) => {
            if let Some(done) = cb.borrow_mut().take() {
                done(res);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

pub fn unmount_drive(mount: &gio::Mount, on_done: impl FnOnce(Result<(), String>) + 'static) {
    let op = gio::MountOperation::NONE;
    if mount.can_eject() {
        mount.eject_with_operation(
            gio::MountUnmountFlags::NONE,
            op,
            gio::Cancellable::NONE,
            move |res| on_done(res.map_err(|e| e.to_string())),
        );
    } else {
        mount.unmount_with_operation(
            gio::MountUnmountFlags::NONE,
            op,
            gio::Cancellable::NONE,
            move |res| on_done(res.map_err(|e| e.to_string())),
        );
    }
}

fn clean_launch_context() -> gio::AppLaunchContext {
    let ctx = gio::AppLaunchContext::new();
    for var in ["GSK_RENDERER", "GDK_DISABLE", "GTK_A11Y", "RAYON_NUM_THREADS"] {
        ctx.unsetenv(var);
    }
    ctx
}

fn clean_command_env(cmd: &mut Command) {
    for var in ["GSK_RENDERER", "GDK_DISABLE", "GTK_A11Y", "RAYON_NUM_THREADS"] {
        cmd.env_remove(var);
    }
}

/// Classifies a regular file as `.AppImage`, `.desktop`, executable shell script,
/// native ELF executable, or regular document/media file.
pub fn classify_exec(path: &Path) -> ExecKind {
    let Ok(meta) = fs::metadata(path) else {
        return ExecKind::Regular;
    };
    if !meta.is_file() {
        return ExecKind::Regular;
    }
    let executable = (meta.permissions().mode() & 0o111) != 0;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "appimage" {
        return ExecKind::AppImage { executable };
    }
    if ext == "desktop" {
        return ExecKind::DesktopFile;
    }

    let mut head = [0u8; 4];
    let n = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);

    if n >= 2 && head[0] == b'#' && head[1] == b'!' {
        return ExecKind::Script { executable };
    }
    if n >= 4 && head == [0x7f, b'E', b'L', b'F'] {
        // Shared libraries (.so / .so.X) should not be treated as runnable binaries
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.ends_with(".so") || name.contains(".so.") {
            return ExecKind::Regular;
        }
        return ExecKind::ElfBinary { executable };
    }
    ExecKind::Regular
}

/// Launches an `.AppImage` directly in a detached session with clean GPU/Wayland env.
/// If `chmod_if_needed` is true and execute bits are missing, sets `+x` first.
pub fn launch_appimage(path: &Path, chmod_if_needed: bool) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("AppImage inacessível: {e}"))?;
    let is_exec = (meta.permissions().mode() & 0o111) != 0;
    if !is_exec {
        if chmod_if_needed {
            set_executable(path, true)?;
        } else {
            return Err("Este AppImage ainda não tem permissão de execução (+x).".to_string());
        }
    }
    launch_detached_binary(path)
}

pub fn launch_detached_binary(path: &Path) -> Result<(), String> {
    let work_dir = path.parent().unwrap_or_else(|| Path::new("/"));
    let mut cmd = if command_exists("setsid") {
        let mut c = Command::new("setsid");
        c.arg("-f").arg(path);
        c
    } else {
        Command::new(path)
    };
    clean_command_env(&mut cmd);
    cmd.current_dir(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao executar '{}': {e}", path.display()))
}

pub fn launch_executable_in_terminal(path: &Path, preferred_term: &str) -> Result<(), String> {
    let term = detect_terminal(preferred_term);
    let work_dir = path.parent().unwrap_or_else(|| Path::new("/"));
    let escaped = shell_single_quote(&path.to_string_lossy());
    let shell_cmd = format!(
        "{escaped}; rc=$?; printf '\\n[Processo encerrado com código %d — pressione Enter para fechar]\\n' \"$rc\"; read -r _"
    );
    let mut cmd = Command::new(&term);
    clean_command_env(&mut cmd);
    cmd.current_dir(work_dir);
    match term.as_str() {
        "kitty" => {
            cmd.args(["--directory", &work_dir.to_string_lossy(), "sh", "-c", &shell_cmd]);
        }
        "ghostty" => {
            cmd.arg(format!("--working-directory={}", work_dir.display()))
                .args(["-e", "sh", "-c", &shell_cmd]);
        }
        "alacritty" | "foot" => {
            cmd.args(["--working-directory", &work_dir.to_string_lossy(), "-e", "sh", "-c", &shell_cmd]);
        }
        _ => {
            cmd.args(["-e", "sh", "-c", &shell_cmd]);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao executar no terminal '{term}': {e}"))
}

fn shell_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

pub fn launch_desktop_file(path: &Path) -> Result<(), String> {
    if command_exists("gio") {
        let mut cmd = Command::new("gio");
        clean_command_env(&mut cmd);
        cmd.arg("launch")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }
    if let Ok(raw) = fs::read_to_string(path) {
        if let Some(exec_cmd) = parse_desktop_exec(&raw) {
            return open_with_custom_command_no_arg(&exec_cmd);
        }
    }
    open_with_default(path)
}

fn parse_desktop_exec(raw: &str) -> Option<String> {
    let mut in_entry = false;
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_entry = t == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(val) = t.strip_prefix("Exec=") {
            let cleaned: Vec<&str> = val
                .split_whitespace()
                .filter(|tok| !matches!(*tok, "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k" | "%d" | "%D" | "%n" | "%N"))
                .collect();
            if !cleaned.is_empty() {
                return Some(cleaned.join(" "));
            }
        }
    }
    None
}

fn open_with_custom_command_no_arg(raw_cmd: &str) -> Result<(), String> {
    let mut parts = raw_cmd.split_whitespace();
    let Some(bin) = parts.next() else {
        return Err("Comando .desktop vazio.".to_string());
    };
    let mut cmd = if command_exists("setsid") {
        let mut c = Command::new("setsid");
        c.arg("-f").arg(bin);
        c
    } else {
        Command::new(bin)
    };
    clean_command_env(&mut cmd);
    for arg in parts {
        cmd.arg(arg.trim_matches('"'));
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao iniciar '{bin}': {e}"))
}

pub fn open_with_default(path: &Path) -> Result<(), String> {
    let uri = gio::File::for_path(path).uri();
    let ctx = clean_launch_context();
    if gio::AppInfo::launch_default_for_uri(&uri, Some(&ctx)).is_ok() {
        return Ok(());
    }
    let mut cmd = Command::new("xdg-open");
    clean_command_env(&mut cmd);
    cmd.arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao abrir '{}': {e}", path.display()))
}

pub fn content_type_for_path(path: &Path) -> String {
    let (ctype, _uncertain) = gio::content_type_guess(Some(path), None);
    ctype.to_string()
}

pub fn default_app_for_path(path: &Path) -> Option<gio::AppInfo> {
    let ctype = content_type_for_path(path);
    gio::AppInfo::default_for_type(&ctype, false)
}

pub fn apps_for_path(path: &Path) -> Vec<gio::AppInfo> {
    let ctype = content_type_for_path(path);
    let mut apps = gio::AppInfo::all_for_type(&ctype);
    apps.truncate(24);
    apps
}

pub fn all_installed_apps() -> Vec<gio::AppInfo> {
    let mut seen = HashSet::new();
    let mut out: Vec<gio::AppInfo> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .filter(|a| {
            let key = a
                .id()
                .map(|s| s.to_string())
                .unwrap_or_else(|| a.name().to_string());
            seen.insert(key)
        })
        .collect();
    out.sort_by_key(|a| a.name().to_string().to_ascii_lowercase());
    out
}

pub fn set_default_app_for_path(path: &Path, app: &gio::AppInfo) -> Result<(), String> {
    let ctype = content_type_for_path(path);
    app.set_as_default_for_type(&ctype)
        .map_err(|e| format!("Falha ao definir padrão para '{ctype}': {e}"))
}

pub fn open_with_app(path: &Path, app: &gio::AppInfo) -> Result<(), String> {
    let gfile = gio::File::for_path(path);
    let ctx = clean_launch_context();
    app.launch(&[gfile], Some(&ctx))
        .map_err(|e| format!("Falha ao iniciar {}: {e}", app.name()))
}

pub fn open_with_custom_command(path: &Path, raw_cmd: &str) -> Result<(), String> {
    let trimmed = raw_cmd.trim();
    if trimmed.is_empty() {
        return Err("Informe um comando para abrir o arquivo.".to_string());
    }
    let mut parts = trimmed.split_whitespace();
    let Some(bin) = parts.next() else {
        return Err("Comando inválido.".to_string());
    };
    let mut cmd = Command::new(bin);
    clean_command_env(&mut cmd);
    for arg in parts {
        cmd.arg(arg);
    }
    cmd.arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao iniciar '{bin}': {e}"))
}

/// Resolves POSIX owner user & group names for a path (via `getpwuid` / `getgrgid`).
pub fn owner_group_names(path: &Path) -> (String, String) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return ("—".to_string(), "—".to_string());
    };
    let uid = meta.uid();
    let gid = meta.gid();
    let user = unsafe {
        let pw = libc::getpwuid(uid);
        if !pw.is_null() && !(*pw).pw_name.is_null() {
            CStr::from_ptr((*pw).pw_name)
                .to_string_lossy()
                .into_owned()
        } else {
            uid.to_string()
        }
    };
    let group = unsafe {
        let gr = libc::getgrgid(gid);
        if !gr.is_null() && !(*gr).gr_name.is_null() {
            CStr::from_ptr((*gr).gr_name)
                .to_string_lossy()
                .into_owned()
        } else {
            gid.to_string()
        }
    };
    (user, group)
}

pub fn detect_terminal(preferred: &str) -> String {
    if !preferred.trim().is_empty() && command_exists(preferred.trim()) {
        return preferred.trim().to_string();
    }
    if let Ok(env_term) = env::var("TERMINAL") {
        let t = env_term.trim();
        if !t.is_empty() && command_exists(t) {
            return t.to_string();
        }
    }
    for cand in ["kitty", "ghostty", "alacritty", "foot", "wezterm", "konsole", "xterm"] {
        if command_exists(cand) {
            return cand.to_string();
        }
    }
    "kitty".to_string()
}

pub fn open_terminal_in(dir: &Path, preferred: &str) -> Result<(), String> {
    let term = detect_terminal(preferred);
    let mut cmd = Command::new(&term);
    clean_command_env(&mut cmd);
    match term.as_str() {
        "kitty" => {
            cmd.arg("--directory").arg(dir);
        }
        "ghostty" => {
            cmd.arg(format!("--working-directory={}", dir.display()));
        }
        "alacritty" | "foot" => {
            cmd.arg("--working-directory").arg(dir);
        }
        _ => {
            cmd.current_dir(dir);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao abrir terminal '{term}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_lsblk_pairs_and_filters_system_slices() {
        let sample = r#"
NAME="sda" KNAME="sda" PATH="/dev/sda" TYPE="disk" FSTYPE="" SIZE="120034123776" LABEL="" PARTLABEL="" MOUNTPOINT="" RM="0" HOTPLUG="0" TRAN="sata" MODEL="KODAK SSD X100 120GB" PARTTYPE=""
NAME="sda1" KNAME="sda1" PATH="/dev/sda1" TYPE="part" FSTYPE="ext4" SIZE="120032591872" LABEL="SSD_LINUX" PARTLABEL="primary" MOUNTPOINT="/mnt/ssd" RM="0" HOTPLUG="0" TRAN="" MODEL="" PARTTYPE="0fc63daf-8483-4772-8e79-3d69d8477de4"
NAME="sdb" KNAME="sdb" PATH="/dev/sdb" TYPE="disk" FSTYPE="" SIZE="750156374016" LABEL="" PARTLABEL="" MOUNTPOINT="" RM="0" HOTPLUG="0" TRAN="sata" MODEL="ST9750420AS" PARTTYPE=""
NAME="sdb1" KNAME="sdb1" PATH="/dev/sdb1" TYPE="part" FSTYPE="ntfs" SIZE="750155308544" LABEL="GAMES" PARTLABEL="GAMES" MOUNTPOINT="/mnt/games" RM="0" HOTPLUG="0" TRAN="" MODEL="" PARTTYPE="ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"
NAME="sdc" KNAME="sdc" PATH="/dev/sdc" TYPE="disk" FSTYPE="" SIZE="30752000000" LABEL="" PARTLABEL="" MOUNTPOINT="" RM="1" HOTPLUG="1" TRAN="usb" MODEL="Ultra" PARTTYPE=""
NAME="sdc1" KNAME="sdc1" PATH="/dev/sdc1" TYPE="part" FSTYPE="exfat" SIZE="30717394944" LABEL="Ventoy" PARTLABEL="" MOUNTPOINT="" RM="1" HOTPLUG="1" TRAN="" MODEL="" PARTTYPE="0x7"
NAME="sdc2" KNAME="sdc2" PATH="/dev/sdc2" TYPE="part" FSTYPE="vfat" SIZE="33554432" LABEL="VTOYEFI" PARTLABEL="" MOUNTPOINT="" RM="1" HOTPLUG="1" TRAN="" MODEL="" PARTTYPE="0xef"
NAME="zram0" KNAME="zram0" PATH="/dev/zram0" TYPE="disk" FSTYPE="swap" SIZE="16304308224" LABEL="zram0" PARTLABEL="" MOUNTPOINT="[SWAP]" RM="0" HOTPLUG="0" TRAN="" MODEL="" PARTTYPE=""
NAME="nvme0n1" KNAME="nvme0n1" PATH="/dev/nvme0n1" TYPE="disk" FSTYPE="" SIZE="1024209543168" LABEL="" PARTLABEL="" MOUNTPOINT="" RM="0" HOTPLUG="0" TRAN="nvme" MODEL="X16 SSD 1TB" PARTTYPE=""
NAME="nvme0n1p1" KNAME="nvme0n1p1" PATH="/dev/nvme0n1p1" TYPE="part" FSTYPE="vfat" SIZE="4294967296" LABEL="" PARTLABEL="" MOUNTPOINT="/boot" RM="0" HOTPLUG="0" TRAN="nvme" MODEL="" PARTTYPE="c12a7328-f81f-11d2-ba4b-00a0c93ec93b"
NAME="nvme0n1p2" KNAME="nvme0n1p2" PATH="/dev/nvme0n1p2" TYPE="part" FSTYPE="ext4" SIZE="1019912208384" LABEL="" PARTLABEL="root" MOUNTPOINT="/" RM="0" HOTPLUG="0" TRAN="nvme" MODEL="" PARTTYPE="0fc63daf-8483-4772-8e79-3d69d8477de4"
"#;
        let blocks = parse_lsblk_pairs(sample);
        let kept: Vec<&BlockInfo> = blocks.iter().filter(|b| !is_ignored_block(b)).collect();
        let names: Vec<&str> = kept.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, vec!["sda1", "sdb1", "sdc1", "nvme0n1p2"]);

        assert_eq!(pick_block_label(kept[0]), "SSD_LINUX");
        assert_eq!(kept[0].model, "KODAK SSD X100 120GB");
        assert_eq!(pick_block_icon(kept[0]), "drive-harddisk-solidstate");

        assert_eq!(pick_block_label(kept[1]), "GAMES");
        assert_eq!(kept[1].model, "ST9750420AS");

        assert_eq!(pick_block_label(kept[2]), "Ventoy");
        assert!(kept[2].removable);
        assert_eq!(pick_block_icon(kept[2]), "drive-removable-media-usb");
    }

    #[test]
    fn classifies_appimage_desktop_script_and_elf() {
        let dir = env::temp_dir().join(format!("soberano-files-exec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let appimg = dir.join("Demo.AppImage");
        fs::write(&appimg, b"\x7fELFdummy").unwrap();
        assert_eq!(classify_exec(&appimg), ExecKind::AppImage { executable: false });
        set_executable(&appimg, true).unwrap();
        assert_eq!(classify_exec(&appimg), ExecKind::AppImage { executable: true });

        let sh = dir.join("run.sh");
        fs::write(&sh, b"#!/bin/sh\necho ok\n").unwrap();
        assert_eq!(classify_exec(&sh), ExecKind::Script { executable: false });
        set_executable(&sh, true).unwrap();
        assert_eq!(classify_exec(&sh), ExecKind::Script { executable: true });

        let elf = dir.join("tool");
        fs::write(&elf, b"\x7fELF\x02\x01\x01\x00").unwrap();
        set_executable(&elf, true).unwrap();
        assert_eq!(classify_exec(&elf), ExecKind::ElfBinary { executable: true });

        let so = dir.join("libfoo.so.1");
        fs::write(&so, b"\x7fELF\x02\x01\x01\x00").unwrap();
        assert_eq!(classify_exec(&so), ExecKind::Regular);

        let desk = dir.join("app.desktop");
        fs::write(&desk, b"[Desktop Entry]\nName=Demo\n").unwrap();
        assert_eq!(classify_exec(&desk), ExecKind::DesktopFile);

        let txt = dir.join("notes.txt");
        fs::write(&txt, b"plain text").unwrap();
        assert_eq!(classify_exec(&txt), ExecKind::Regular);

        let _ = fs::remove_dir_all(&dir);
    }
}
