//! Off-thread thumbnail decoding (`gdk_pixbuf` -> `gdk::MemoryTexture`) with a
//! bounded 3-worker thread pool (prevents `glycin` / loader contention), persistent
//! disk cache (`~/.cache/soberano/files-thumbs/`), bounded in-memory LRU cache,
//! and Quick Look preview payload extraction (images, text/code, directories, archives).

use crate::config::cache_dir;
use crate::fs_model::{format_mtime, format_permissions, human_size, FileEntry, FileKind};
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::glib;
use gtk4::prelude::Cast;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Condvar, Mutex};

const MAX_THUMB_CACHE: usize = 384;
const MAX_TEXT_PREVIEW_BYTES: usize = 16 * 1024;
const MAX_PREVIEW_IMG_DIM: i32 = 360;
const THUMB_WORKERS: usize = 3;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct ThumbKey {
    pub path: PathBuf,
    pub mtime: i64,
    pub size: i32,
}

/// Pure `Send` decoded RGBA/RGB pixel buffer produced off the GTK main thread.
pub struct DecodedImage {
    pub bytes: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub rowstride: i32,
    pub has_alpha: bool,
}

impl DecodedImage {
    pub fn into_texture(self) -> gdk::Texture {
        let fmt = if self.has_alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        gdk::MemoryTexture::new(
            self.width,
            self.height,
            fmt,
            &glib::Bytes::from_owned(self.bytes),
            self.rowstride as usize,
        )
        .upcast()
    }
}

/// Bounded in-memory texture cache living on the GTK main thread.
pub struct ThumbCache {
    map: HashMap<ThumbKey, gdk::Texture>,
    order: VecDeque<ThumbKey>,
}

impl ThumbCache {
    pub fn new() -> Self {
        Self {
            map: HashMap::with_capacity(128),
            order: VecDeque::with_capacity(128),
        }
    }

    pub fn get(&self, key: &ThumbKey) -> Option<gdk::Texture> {
        self.map.get(key).cloned()
    }

    pub fn insert(&mut self, key: ThumbKey, tex: gdk::Texture) {
        if self.map.contains_key(&key) {
            self.map.insert(key, tex);
            return;
        }
        while self.order.len() >= MAX_THUMB_CACHE {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, tex);
    }
}

struct ThumbJob {
    key: ThumbKey,
    kind: FileKind,
    reply: mpsc::Sender<Option<DecodedImage>>,
}

struct SharedQueue {
    jobs: VecDeque<ThumbJob>,
}

/// Fixed-size worker pool (3 threads) for thumbnail decoding.
/// Keeps RAM flat and avoids flooding `glycin`/WebP loaders when opening huge image folders.
#[derive(Clone)]
pub struct ThumbPool {
    queue: Arc<(Mutex<SharedQueue>, Condvar)>,
}

impl ThumbPool {
    pub fn new() -> Self {
        let queue = Arc::new((
            Mutex::new(SharedQueue {
                jobs: VecDeque::with_capacity(64),
            }),
            Condvar::new(),
        ));
        for _ in 0..THUMB_WORKERS {
            let q = Arc::clone(&queue);
            std::thread::spawn(move || loop {
                let job = {
                    let (lock, cv) = &*q;
                    let mut guard = lock.lock().unwrap();
                    while guard.jobs.is_empty() {
                        guard = cv.wait(guard).unwrap();
                    }
                    guard.jobs.pop_front()
                };
                if let Some(job) = job {
                    let decoded = decode_cached_thumbnail(&job.key, job.kind);
                    let _ = job.reply.send(decoded);
                }
            });
        }
        Self { queue }
    }

    pub fn enqueue(&self, key: ThumbKey, kind: FileKind) -> mpsc::Receiver<Option<DecodedImage>> {
        let (tx, rx) = mpsc::channel();
        let (lock, cv) = &*self.queue;
        let mut guard = lock.lock().unwrap();
        // Keep queue bounded while never dropping the currently visible viewport
        if guard.jobs.len() >= 256 {
            guard.jobs.pop_back();
        }
        guard.jobs.push_back(ThumbJob {
            key,
            kind,
            reply: tx,
        });
        cv.notify_one();
        rx
    }
}

fn thumb_disk_path(key: &ThumbKey) -> PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in key.path.as_os_str().as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    for b in key.mtime.to_le_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    for b in key.size.to_le_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    cache_dir()
        .join("soberano/files-thumbs")
        .join(format!("{h:016x}.png"))
}

fn pixbuf_to_decoded(pb: &gdk_pixbuf::Pixbuf) -> DecodedImage {
    DecodedImage {
        bytes: pb.read_pixel_bytes().to_vec(),
        width: pb.width(),
        height: pb.height(),
        rowstride: pb.rowstride(),
        has_alpha: pb.has_alpha(),
    }
}

fn decode_cached_thumbnail(key: &ThumbKey, kind: FileKind) -> Option<DecodedImage> {
    let disk_p = thumb_disk_path(key);
    if disk_p.is_file() {
        if let Ok(pb) = gdk_pixbuf::Pixbuf::from_file(&disk_p) {
            return Some(pixbuf_to_decoded(&pb));
        }
    }

    if kind == FileKind::Video {
        if crate::fs_ops::command_exists("ffmpegthumbnailer") {
            if let Some(parent) = disk_p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let size_s = key.size.to_string();
            let ok = Command::new("timeout")
                .args(["4", "ffmpegthumbnailer", "-i"])
                .arg(&key.path)
                .arg("-o")
                .arg(&disk_p)
                .args(["-s", &size_s, "-t", "20%"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                if let Ok(pb) = gdk_pixbuf::Pixbuf::from_file(&disk_p) {
                    return Some(pixbuf_to_decoded(&pb));
                }
            }
        }
        return None;
    }

    let pb = decode_pixbuf_scaled(&key.path, key.size)?;
    if let Some(parent) = disk_p.parent() {
        let _ = fs::create_dir_all(parent);
        let tmp = disk_p.with_extension("png.tmp");
        if pb.savev(&tmp, "png", &[]).is_ok() {
            let _ = fs::rename(&tmp, &disk_p);
        }
    }
    Some(pixbuf_to_decoded(&pb))
}

fn decode_pixbuf_scaled(path: &Path, size: i32) -> Option<gdk_pixbuf::Pixbuf> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    gdk_pixbuf::Pixbuf::from_file_at_scale(path, size, size, true).ok()
}

/// Decodes a scaled image safely off the GTK main thread into a `Send` pixel buffer.
pub fn decode_thumbnail_off_thread(path: &Path, size: i32) -> Option<DecodedImage> {
    let pb = decode_pixbuf_scaled(path, size)?;
    Some(pixbuf_to_decoded(&pb))
}

pub enum PreviewBody {
    Image {
        image: DecodedImage,
        orig_w: i32,
        orig_h: i32,
    },
    Text(String),
    Directory {
        dirs: usize,
        files: usize,
        immediate_bytes: u64,
    },
    ArchiveList(Vec<String>),
    MetadataOnly,
}

pub struct PreviewPayload {
    pub title: String,
    pub kind_label: String,
    pub size_label: String,
    pub modified_label: String,
    pub perms_label: String,
    pub symlink_target: Option<String>,
    pub extra_meta: Vec<(String, String)>,
    pub body: PreviewBody,
}

/// Builds a rich preview payload cleanly on a worker thread.
pub fn build_preview_payload(entry: &FileEntry) -> PreviewPayload {
    let perms_label = format_permissions(entry.mode);
    let modified_label = format_mtime(entry.modified_secs);
    let size_label = if entry.is_dir {
        "—".to_string()
    } else {
        human_size(entry.size)
    };

    let body = if entry.is_dir {
        let mut dirs = 0usize;
        let mut files = 0usize;
        let mut immediate_bytes = 0u64;
        if let Ok(rd) = fs::read_dir(&entry.path) {
            for (count, dent) in rd.flatten().enumerate() {
                if count >= 4000 {
                    break;
                }
                if let Ok(m) = dent.metadata() {
                    if m.is_dir() {
                        dirs += 1;
                    } else {
                        files += 1;
                        immediate_bytes = immediate_bytes.saturating_add(m.len());
                    }
                }
            }
        }
        PreviewBody::Directory {
            dirs,
            files,
            immediate_bytes,
        }
    } else if entry.kind == FileKind::Image {
        if let Some((orig_w, orig_h)) =
            gdk_pixbuf::Pixbuf::file_info(&entry.path).map(|(_, w, h)| (w, h))
        {
            if let Some(image) = decode_thumbnail_off_thread(&entry.path, MAX_PREVIEW_IMG_DIM) {
                PreviewBody::Image {
                    image,
                    orig_w,
                    orig_h,
                }
            } else {
                PreviewBody::MetadataOnly
            }
        } else {
            PreviewBody::MetadataOnly
        }
    } else if entry.kind == FileKind::Archive {
        let entries = peek_archive_entries(&entry.path, 35);
        if entries.is_empty() {
            PreviewBody::MetadataOnly
        } else {
            PreviewBody::ArchiveList(entries)
        }
    } else if matches!(entry.kind, FileKind::Code | FileKind::Document | FileKind::Other)
        && entry.size <= 4 * 1024 * 1024
        && entry.ext_lower != "pdf"
        && entry.ext_lower != "docx"
        && entry.ext_lower != "xlsx"
    {
        match read_text_preview(&entry.path) {
            Some(txt) => PreviewBody::Text(txt),
            None => PreviewBody::MetadataOnly,
        }
    } else {
        PreviewBody::MetadataOnly
    };

    let mut extra_meta: Vec<(String, String)> = if entry.is_dir {
        Vec::new()
    } else if crate::vault::is_vault_file(&entry.path) {
        if let Ok(hdr) = crate::vault::inspect_vault_header(&entry.path) {
            vec![
                ("Cifra".to_string(), "XChaCha20-Poly1305 AEAD".to_string()),
                (
                    "Argon2id".to_string(),
                    format!("{} MiB · t={} · p={}", hdr.mem_kib / 1024, hdr.t_cost, hdr.p_cost),
                ),
                ("Formato".to_string(), format!("Soberano Vault v{}", hdr.version)),
            ]
        } else {
            Vec::new()
        }
    } else if matches!(
        entry.kind,
        FileKind::Video | FileKind::Audio | FileKind::Executable
    ) {
        crate::power_tools::probe_rich_metadata(&entry.path)
            .summary_lines
            .into_iter()
            .filter(|(k, _)| k != "Tamanho")
            .take(6)
            .collect()
    } else {
        Vec::new()
    };

    if crate::archive_trash::is_inside_trash(&entry.path) {
        if let Some(item) = crate::archive_trash::list_trash_items()
            .into_iter()
            .find(|t| t.file_path == entry.path)
        {
            extra_meta.push((
                "Local original".to_string(),
                item.original_path.display().to_string(),
            ));
            if !item.deletion_date.is_empty() {
                extra_meta.push(("Excluído em".to_string(), item.deletion_date));
            }
        }
    }

    PreviewPayload {
        title: entry.name.clone(),
        kind_label: if crate::vault::is_vault_file(&entry.path) {
            "Cofre Soberano (.svault)".to_string()
        } else if entry.ext_lower.is_empty() {
            entry.kind.label().to_string()
        } else {
            format!("{} (.{})", entry.kind.label(), entry.ext_lower)
        },
        size_label,
        modified_label,
        perms_label,
        symlink_target: entry.symlink_target.clone(),
        extra_meta,
        body,
    }
}

pub fn read_text_preview(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; MAX_TEXT_PREVIEW_BYTES];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.iter().take(2048).any(|&b| b == 0) {
        return None;
    }
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if n == MAX_TEXT_PREVIEW_BYTES {
        text.push_str("\n\n… [truncado nos primeiros 16 KB]");
    }
    Some(text)
}

fn peek_archive_entries(path: &Path, limit: usize) -> Vec<String> {
    if !crate::fs_ops::command_exists("bsdtar") {
        return Vec::new();
    }
    let Ok(out) = Command::new("timeout")
        .args(["2", "bsdtar", "-tf"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .take(limit)
        .map(ToString::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_preview_accepts_utf8_and_rejects_binary_nul() {
        let dir = std::env::temp_dir().join(format!("soberano-files-prev-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let txt = dir.join("code.rs");
        let bin = dir.join("blob.bin");
        fs::write(&txt, "fn main() {\n    println!(\"ok\");\n}\n").unwrap();
        fs::write(&bin, b"\x7fELF\x02\x01\x01\x00\x00\x00").unwrap();

        assert!(read_text_preview(&txt).unwrap().contains("println!"));
        assert!(read_text_preview(&bin).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_handles_corrupt_image_invalid_utf8_large_text_empty_file_and_archive() {
        let dir = std::env::temp_dir().join(format!("soberano-files-prev-edge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Corrupt PNG header must degrade gracefully to MetadataOnly (never panic!)
        let fake_png = dir.join("broken.png");
        fs::write(&fake_png, b"\x89PNG\r\n\x1a\nGARBAGE_TRUNCATED").unwrap();
        let e_png = FileEntry::from_path(fake_png).unwrap();
        let p_png = build_preview_payload(&e_png);
        assert!(matches!(p_png.body, PreviewBody::MetadataOnly));

        // 2. 0-byte empty text file
        let empty = dir.join("empty.txt");
        fs::write(&empty, b"").unwrap();
        assert_eq!(read_text_preview(&empty).unwrap(), "");

        // 3. Invalid UTF-8 bytes without NUL must lossy-decode safely (no panic)
        let bad_utf8 = dir.join("latin1.txt");
        fs::write(&bad_utf8, b"ol\xe1 mundo \xff\xfe").unwrap();
        assert!(read_text_preview(&bad_utf8).unwrap().contains("mundo"));

        // 4. Oversized 100KB text file must truncate cleanly at 16KB
        let big_txt = dir.join("huge.log");
        fs::write(&big_txt, "A".repeat(100 * 1024)).unwrap();
        let prev = read_text_preview(&big_txt).unwrap();
        assert!(prev.contains("truncado nos primeiros 16 KB"));
        assert!(prev.len() < 18 * 1024);

        // 5. Real archive peek via bsdtar
        if crate::fs_ops::command_exists("bsdtar") {
            let sample = dir.join("hello.rs");
            fs::write(&sample, "fn hi() {}").unwrap();
            let arc = crate::fs_ops::compress_paths(&[sample], &dir, "peek_test.zip").unwrap();
            let e_arc = FileEntry::from_path(arc).unwrap();
            let p_arc = build_preview_payload(&e_arc);
            match p_arc.body {
                PreviewBody::ArchiveList(items) => {
                    assert!(items.iter().any(|s| s.contains("hello.rs")));
                }
                _ => panic!("expected ArchiveList for valid zip"),
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
