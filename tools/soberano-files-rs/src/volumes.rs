//! Native Freedesktop XDG user directories, Trash path, GVFS/UDisks2
//! `gio::VolumeMonitor` drives, MIME application discovery, and terminal launch.

use crate::config::home_dir;
use crate::fs_model::{disk_space, DiskSpace};
use gtk4::gio;
use gtk4::prelude::*;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct PlaceEntry {
    pub label: String,
    pub icon: &'static str,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct MountEntry {
    pub name: String,
    pub icon: String,
    pub root: PathBuf,
    pub space: Option<DiskSpace>,
    pub can_unmount: bool,
    pub mount_obj: Option<gio::Mount>,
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

/// Enumerates root filesystem + GVFS/UDisks2 mounted drives cleanly.
pub fn list_mounts() -> Vec<MountEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // Always expose root filesystem cleanly
    let root = PathBuf::from("/");
    seen.insert(root.clone());
    out.push(MountEntry {
        name: "Sistema (/)".to_string(),
        icon: "drive-harddisk".to_string(),
        space: disk_space(&root),
        root,
        can_unmount: false,
        mount_obj: None,
    });

    let mon = gio::VolumeMonitor::get();
    for m in mon.mounts() {
        if m.is_shadowed() {
            continue;
        }
        let Some(p) = m.root().path() else {
            continue;
        };
        if !p.exists() || !seen.insert(p.clone()) {
            continue;
        }
        let name = m.name().to_string();
        let icon = if m.can_eject() {
            "media-removable".to_string()
        } else if p.to_string_lossy().contains("gvfs") {
            "folder-remote".to_string()
        } else {
            "drive-harddisk".to_string()
        };
        out.push(MountEntry {
            name,
            icon,
            space: disk_space(&p),
            root: p,
            can_unmount: m.can_unmount() || m.can_eject(),
            mount_obj: Some(m),
        });
    }
    out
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

pub fn apps_for_path(path: &Path) -> Vec<gio::AppInfo> {
    let (ctype, _uncertain) = gio::content_type_guess(Some(path), None);
    let mut apps = gio::AppInfo::all_for_type(&ctype);
    apps.truncate(12);
    apps
}

pub fn open_with_app(path: &Path, app: &gio::AppInfo) -> Result<(), String> {
    let gfile = gio::File::for_path(path);
    let ctx = clean_launch_context();
    app.launch(&[gfile], Some(&ctx))
        .map_err(|e| format!("Falha ao iniciar {}: {e}", app.name()))
}

pub fn detect_terminal(preferred: &str) -> String {
    if !preferred.trim().is_empty() && crate::fs_ops::command_exists(preferred.trim()) {
        return preferred.trim().to_string();
    }
    if let Ok(env_term) = env::var("TERMINAL") {
        let t = env_term.trim();
        if !t.is_empty() && crate::fs_ops::command_exists(t) {
            return t.to_string();
        }
    }
    for cand in ["kitty", "ghostty", "alacritty", "foot", "wezterm", "konsole", "xterm"] {
        if crate::fs_ops::command_exists(cand) {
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
