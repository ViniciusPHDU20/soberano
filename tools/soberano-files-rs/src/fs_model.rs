//! Pure, off-thread directory scanner, natural sorting, recursive search,
//! MIME classification, and POSIX disk-space telemetry (`statvfs`).

use crate::config::SortKey;
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomOrd};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileKind {
    Directory,
    Image,
    Video,
    Audio,
    Archive,
    Code,
    Document,
    Executable,
    Font,
    Other,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Directory => "Pasta",
            Self::Image => "Imagem",
            Self::Video => "Vídeo",
            Self::Audio => "Áudio",
            Self::Archive => "Compactado",
            Self::Code => "Código",
            Self::Document => "Documento",
            Self::Executable => "Executável",
            Self::Font => "Fonte",
            Self::Other => "Arquivo",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Directory => "folder",
            Self::Image => "image-x-generic",
            Self::Video => "video-x-generic",
            Self::Audio => "audio-x-generic",
            Self::Archive => "package-x-generic",
            Self::Code => "text-x-script",
            Self::Document => "x-office-document",
            Self::Executable => "application-x-executable",
            Self::Font => "font-x-generic",
            Self::Other => "text-x-generic",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub size: u64,
    pub modified_secs: i64,
    pub mode: u32,
    pub ext_lower: String,
    pub kind: FileKind,
    pub is_hidden: bool,
}

impl FileEntry {
    pub fn from_path(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let sym_meta = fs::symlink_metadata(&path).ok()?;
        let is_symlink = sym_meta.file_type().is_symlink();
        let (target_meta, symlink_target) = if is_symlink {
            let tgt = fs::read_link(&path)
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
            (fs::metadata(&path).ok(), tgt)
        } else {
            (None, None)
        };
        let eff = target_meta.as_ref().unwrap_or(&sym_meta);
        let is_dir = eff.is_dir();
        let size = if is_dir { 0 } else { eff.len() };
        let modified_secs = eff
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mode = eff.mode();
        let ext_lower = if is_dir {
            String::new()
        } else {
            path.extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default()
        };
        let kind = if is_symlink && target_meta.is_none() {
            FileKind::Other
        } else {
            classify_kind(is_dir, &ext_lower, &name, mode)
        };
        let is_hidden = name.starts_with('.');

        Some(Self {
            path,
            name,
            is_dir,
            is_symlink,
            symlink_target,
            size,
            modified_secs,
            mode,
            ext_lower,
            kind,
            is_hidden,
        })
    }

    pub fn is_archive(&self) -> bool {
        self.kind == FileKind::Archive
    }

    pub fn icon_name(&self) -> &'static str {
        if self.is_dir {
            match self.name.to_ascii_lowercase().as_str() {
                "downloads" => "folder-download",
                "documents" | "documentos" => "folder-documents",
                "pictures" | "imagens" => "folder-pictures",
                "music" | "música" | "musica" => "folder-music",
                "videos" | "vídeos" => "folder-videos",
                "desktop" | "área de trabalho" => "user-desktop",
                "public" | "público" => "folder-publicshare",
                "templates" | "modelos" => "folder-templates",
                ".git" => "folder-git",
                _ => "folder",
            }
        } else {
            self.kind.icon_name()
        }
    }

    /// Resolves a full-color Freedesktop/GIO `gio::Icon` respecting the active
    /// GTK icon theme (`Tela-*`, `Papirus-*`, `Colloid`, `Candy`, etc.) just like Nemo,
    /// with automatic fallback chains for every MIME type and folder role.
    pub fn gicon(&self) -> gtk4::gio::Icon {
        use gtk4::gio;
        use gtk4::prelude::Cast;

        if self.is_dir {
            let primary = self.icon_name();
            let mut names = vec![primary];
            if primary != "folder" {
                names.push("folder");
            }
            names.push("folder-symbolic");
            return gio::ThemedIcon::from_names(&names).upcast();
        }
        if self.ext_lower == "svault" {
            return gio::ThemedIcon::from_names(&[
                "changes-prevent",
                "security-high",
                "application-x-archive",
            ])
            .upcast();
        }
        let (ctype, _uncertain) = gio::content_type_guess(Some(&self.path), None);
        if !ctype.is_empty() && ctype != "application/octet-stream" {
            return gio::content_type_get_icon(&ctype);
        }
        let fallback = self.kind.icon_name();
        gio::ThemedIcon::from_names(&[fallback, "text-x-generic", "text-x-generic-symbolic"])
            .upcast()
    }
}

pub fn classify_kind(is_dir: bool, ext: &str, name: &str, mode: u32) -> FileKind {
    if is_dir {
        return FileKind::Directory;
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".tar.gz")
        || lower.ends_with(".tar.zst")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
    {
        return FileKind::Archive;
    }
    match ext {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" | "jxl"
        | "tiff" | "tif" | "heic" => FileKind::Image,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "flv" | "wmv" | "m4v" => FileKind::Video,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" | "wma" => FileKind::Audio,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "bz2" | "tgz" | "deb" | "rpm"
        | "iso" | "cab" => FileKind::Archive,
        "rs" | "c" | "h" | "cc" | "cpp" | "hpp" | "py" | "js" | "ts" | "tsx" | "jsx" | "lua"
        | "sh" | "bash" | "zsh" | "fish" | "toml" | "json" | "yaml" | "yml" | "xml" | "html"
        | "css" | "scss" | "glsl" | "frag" | "vert" | "wgsl" | "go" | "zig" | "java" | "kt"
        | "sql" | "ini" | "conf" | "cfg" | "cmake" | "nix" | "service" => FileKind::Code,
        "pdf" | "md" | "txt" | "rtf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "csv"
        | "ppt" | "pptx" | "epub" => FileKind::Document,
        "ttf" | "otf" | "woff" | "woff2" => FileKind::Font,
        "exe" | "appimage" | "so" | "dll" | "bin" | "elf" => FileKind::Executable,
        _ => {
            if (mode & 0o111) != 0 {
                FileKind::Executable
            } else {
                FileKind::Other
            }
        }
    }
}

/// Natural case-insensitive alphanumeric comparison (`file2` < `file10`).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (mut i, mut j) = (0usize, 0usize);

    while i < ab.len() && j < bb.len() {
        let ca = ab[i];
        let cb = bb[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let mut ai = i;
            while ai < ab.len() && ab[ai] == b'0' {
                ai += 1;
            }
            let mut a_end = ai;
            while a_end < ab.len() && ab[a_end].is_ascii_digit() {
                a_end += 1;
            }

            let mut bi = j;
            while bi < bb.len() && bb[bi] == b'0' {
                bi += 1;
            }
            let mut b_end = bi;
            while b_end < bb.len() && bb[b_end].is_ascii_digit() {
                b_end += 1;
            }

            let a_digits = &ab[ai..a_end];
            let b_digits = &bb[bi..b_end];
            let ord = a_digits.len().cmp(&b_digits.len()).then_with(|| a_digits.cmp(b_digits));
            if ord != Ordering::Equal {
                return ord;
            }
            // Tie-break equal numeric values by leading zeros (fewer zeros first)
            let zero_ord = (ai - i).cmp(&(bi - j));
            if zero_ord != Ordering::Equal {
                return zero_ord;
            }
            i = a_end;
            j = b_end;
        } else {
            let la = ca.to_ascii_lowercase();
            let lb = cb.to_ascii_lowercase();
            if la != lb {
                return la.cmp(&lb);
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().cmp(&bb.len()).then_with(|| a.cmp(b))
}

pub fn sort_entries(entries: &mut [FileEntry], key: SortKey, asc: bool, dirs_first: bool) {
    entries.sort_by(|a, b| {
        if dirs_first && a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let ord = match key {
            SortKey::Name => natural_cmp(&a.name, &b.name),
            SortKey::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Modified => a
                .modified_secs
                .cmp(&b.modified_secs)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Kind => a
                .kind
                .cmp(&b.kind)
                .then_with(|| a.ext_lower.cmp(&b.ext_lower))
                .then_with(|| natural_cmp(&a.name, &b.name)),
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

pub fn scan_directory(
    dir: &Path,
    show_hidden: bool,
    sort_key: SortKey,
    sort_asc: bool,
    dirs_first: bool,
) -> std::io::Result<Vec<FileEntry>> {
    let mut entries = Vec::with_capacity(128);
    for dent in fs::read_dir(dir)? {
        let Ok(dent) = dent else { continue };
        let path = dent.path();
        if let Some(entry) = FileEntry::from_path(path) {
            if !show_hidden && entry.is_hidden {
                continue;
            }
            entries.push(entry);
        }
    }
    sort_entries(&mut entries, sort_key, sort_asc, dirs_first);
    Ok(entries)
}

/// Fast cancellable breadth-first recursive search that skips virtual Linux pseudo-FSes.
pub fn search_recursive(
    root: &Path,
    query: &str,
    show_hidden: bool,
    max_results: usize,
    cancel: &AtomicBool,
) -> Vec<FileEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut queue = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0u8));

    while let Some((dir, depth)) = queue.pop_front() {
        if cancel.load(AtomOrd::Relaxed) || out.len() >= max_results {
            break;
        }
        if depth > 12 {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for dent in rd {
            if cancel.load(AtomOrd::Relaxed) || out.len() >= max_results {
                break;
            }
            let Ok(dent) = dent else { continue };
            let path = dent.path();
            let Some(name_os) = path.file_name() else { continue };
            let name = name_os.to_string_lossy();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if name.to_ascii_lowercase().contains(&q) {
                if let Some(entry) = FileEntry::from_path(path.clone()) {
                    out.push(entry);
                }
            }
            if meta.is_dir() && !meta.file_type().is_symlink() {
                if matches!(path.to_str(), Some("/proc" | "/sys" | "/dev" | "/run")) {
                    continue;
                }
                queue.push_back((path, depth + 1));
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct DiskSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl DiskSpace {
    pub fn used_fraction(self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        let used = self.total_bytes.saturating_sub(self.free_bytes);
        (used as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
    }
}

pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let frsize = st.f_frsize as u64;
    let total = (st.f_blocks as u64).saturating_mul(frsize);
    let free = (st.f_bavail as u64).saturating_mul(frsize);
    Some(DiskSpace {
        total_bytes: total,
        free_bytes: free,
    })
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if val >= 100.0 {
        format!("{val:.0} {}", UNITS[idx])
    } else if val >= 10.0 {
        format!("{val:.1} {}", UNITS[idx])
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

pub fn format_mtime(secs: i64) -> String {
    if secs <= 0 {
        return "—".to_string();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let t = secs as libc::time_t;
    unsafe {
        libc::localtime_r(&t, &mut tm);
    }
    let mut now_tm: libc::tm = unsafe { std::mem::zeroed() };
    let nt = now as libc::time_t;
    unsafe {
        libc::localtime_r(&nt, &mut now_tm);
    }
    if tm.tm_year == now_tm.tm_year && tm.tm_yday == now_tm.tm_yday {
        format!("Hoje {:02}:{:02}", tm.tm_hour, tm.tm_min)
    } else if tm.tm_year == now_tm.tm_year {
        format!(
            "{:02}/{:02} {:02}:{:02}",
            tm.tm_mday,
            tm.tm_mon + 1,
            tm.tm_hour,
            tm.tm_min
        )
    } else {
        format!(
            "{:02}/{:02}/{:04}",
            tm.tm_mday,
            tm.tm_mon + 1,
            tm.tm_year + 1900
        )
    }
}

pub fn format_permissions(mode: u32) -> String {
    let mut s = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    format!("{s} ({:04o})", mode & 0o7777)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_numeric_suffixes_intuitively() {
        let mut names = vec!["img10.png", "img2.png", "img1.png", "Img20.png", "img02.png"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            vec!["img1.png", "img2.png", "img02.png", "img10.png", "Img20.png"]
        );
    }

    #[test]
    fn human_size_and_permissions_format_cleanly() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.50 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.00 MB");
        assert_eq!(format_permissions(0o100755), "rwxr-xr-x (0755)");
    }

    #[test]
    fn disk_space_reads_root_partition() {
        let sp = disk_space(Path::new("/")).expect("statvfs /");
        assert!(sp.total_bytes > 0);
        assert!(sp.used_fraction() >= 0.0 && sp.used_fraction() <= 1.0);
    }

    #[test]
    fn scan_and_recursive_search_skip_hidden_when_disabled() {
        let dir = std::env::temp_dir().join(format!("soberano-files-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join(".secret"), "x").unwrap();
        fs::write(dir.join("alpha2.txt"), "aa").unwrap();
        fs::write(dir.join("alpha10.txt"), "bb").unwrap();
        fs::write(dir.join("sub/needle_file.rs"), "fn main() {}").unwrap();

        let visible = scan_directory(&dir, false, SortKey::Name, true, true).unwrap();
        let names: Vec<&str> = visible.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["sub", "alpha2.txt", "alpha10.txt"]);

        let cancel = AtomicBool::new(false);
        let hits = search_recursive(&dir, "needle", false, 50, &cancel);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "needle_file.rs");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stress_25k_entries_sort_and_pathological_names_and_symlink_cycle() {
        use std::os::unix::fs::symlink;
        use std::time::Instant;

        let dir = std::env::temp_dir().join(format!("soberano-files-25k-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Create 25,000 real files (tests scalability & natural sort speed)
        for i in 0..25_000usize {
            let p = dir.join(format!("item_{i}.dat"));
            fs::File::create(&p).unwrap();
        }
        // 2. Add pathological names + dangling symlink + self-referential symlink cycle
        for weird in [
            "-rf --no-preserve-root",
            "café_日本語_🚀 [test] (1) 'quote' \"dbl\".txt",
            "a.b.c.tar.zst",
            "   spaces   ",
        ] {
            fs::write(dir.join(weird), "ok").unwrap();
        }
        symlink(dir.join("does_not_exist_target"), dir.join("broken_link")).unwrap();
        symlink(&dir, dir.join("cycle_to_self")).unwrap();

        let t0 = Instant::now();
        let entries = scan_directory(&dir, true, SortKey::Name, true, true).unwrap();
        let elapsed = t0.elapsed();
        assert_eq!(entries.len(), 25_006);
        assert!(
            elapsed.as_secs_f64() < 3.0,
            "scanning & sorting 25k entries took too long: {elapsed:?}"
        );

        // Verify broken symlink and symlink cycle were parsed without error (broken symlink must NOT classify as Executable!)
        assert!(entries.iter().any(|e| e.name == "broken_link" && e.is_symlink && !e.is_dir && e.kind == FileKind::Other));
        assert!(entries.iter().any(|e| e.name == "cycle_to_self" && e.is_symlink && e.is_dir));

        // Verify natural sort order on 25k items: item_2.dat before item_10.dat before item_1000.dat
        let pos2 = entries.iter().position(|e| e.name == "item_2.dat").unwrap();
        let pos10 = entries.iter().position(|e| e.name == "item_10.dat").unwrap();
        let pos1000 = entries.iter().position(|e| e.name == "item_1000.dat").unwrap();
        assert!(pos2 < pos10 && pos10 < pos1000);

        // Verify recursive search NEVER infinite-loops on `cycle_to_self` and respects max_results
        let cancel = AtomicBool::new(false);
        let hits = search_recursive(&dir, "item_99", false, 15, &cancel);
        assert_eq!(hits.len(), 15);

        // Verify instant cancellation returns 0 results
        let cancelled = AtomicBool::new(true);
        let hits_c = search_recursive(&dir, "item_", false, 50, &cancelled);
        assert!(hits_c.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
