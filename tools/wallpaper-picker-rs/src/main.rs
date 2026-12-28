mod actions;
mod workshop;
mod workshop_ui;

use actions::{
    atomic_write_string, canonical_or_self, dirs_or_home_cache, find_workshop_dirs,
    detect_primary_refresh_rate, format_rgb_string, format_slider_value, inspect_workshop_item,
    is_live_engine_installed, is_live_engine_running, is_wallpaper_animator_installed,
    live_playlist_contains, load_live_config,
    load_wallpaper_prop_overrides, load_wallpaper_scene_meta, map_perceptual_volume,
    parse_rgb_string, reset_wallpaper_prop_overrides, save_live_config,
    save_wallpaper_prop_override, sync_playlist_rotator, wallpaper_prop_id, LiveAppRule,
    LiveCapabilities, LiveSubtype, WallpaperPropertyKind,
};
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf::Pixbuf, glib, Application, ApplicationWindow, Box as GtkBox, Button,
    ColorDialog, ColorDialogButton, ContentFit, Entry, EventControllerKey, FlowBox, FlowBoxChild,
    GestureClick, Label, Orientation, Picture, Scale, ScrolledWindow, SearchEntry, Switch,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use walkdir::WalkDir;

static OPEN_WORKSHOP_TAB: AtomicBool = AtomicBool::new(false);

const APP_ID: &str = "org.soberano.wallpaperpicker";
pub(crate) const THUMB_W: i32 = 246;
pub(crate) const THUMB_H: i32 = 138;
const HERO_W: i32 = 440;
const HERO_H: i32 = 248;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum WallpaperKind {
    Static,
    Live {
        engine_type: String,
        subtype: LiveSubtype,
        #[serde(default)]
        caps: LiveCapabilities,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WallpaperItem {
    path: PathBuf,
    name: String,
    category: String,
    thumbnail_path: PathBuf,
    preview_path: PathBuf,
    kind: WallpaperKind,
}

#[derive(Deserialize, Default)]
#[allow(dead_code)]
struct WaMetaJson {
    title: Option<String>,
    description: Option<String>,
    origin: Option<String>,
    created_at: Option<String>,
}

struct SystemColors {
    accent: String,
    window_bg: String,
    card_bg: String,
    window_fg: String,
}

fn hex_to_rgba(hex: &str, alpha: f32) -> String {
    let clean = hex.trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(255);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(96);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(90);
        format!("rgba({}, {}, {}, {})", r, g, b, alpha)
    } else {
        format!("rgba(255, 96, 90, {})", alpha)
    }
}

fn load_system_colors() -> SystemColors {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let colors_file = PathBuf::from(&home).join(".config/gtk-4.0/colors.css");

    let mut accent = "#ff605a".to_string();
    let mut window_bg = "#12131a".to_string();
    let mut card_bg = "#1c1d26".to_string();
    let mut window_fg = "#f0f0f5".to_string();

    if let Ok(content) = fs::read_to_string(&colors_file) {
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with("@define-color accent_color") {
                if let Some(col) = line.split_whitespace().nth(2) {
                    accent = col.trim_matches(';').to_string();
                }
            } else if line.starts_with("@define-color window_bg_color") {
                if let Some(col) = line.split_whitespace().nth(2) {
                    window_bg = col.trim_matches(';').to_string();
                }
            } else if line.starts_with("@define-color card_bg_color") {
                if let Some(col) = line.split_whitespace().nth(2) {
                    card_bg = col.trim_matches(';').to_string();
                }
            } else if line.starts_with("@define-color window_fg_color") {
                if let Some(col) = line.split_whitespace().nth(2) {
                    window_fg = col.trim_matches(';').to_string();
                }
            }
        }
    }

    SystemColors {
        accent,
        window_bg,
        card_bg,
        window_fg,
    }
}

fn spawn_self_cli(args: &[&str]) {
    let exe = std::env::current_exe().unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join("dotfiles/scripts/wallpaper-picker-rs")
    });
    let _ = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn reload_live_wallpaper() {
    spawn_self_cli(&["--live-reload"]);
}

fn set_live_volume_realtime(vol: u32) {
    std::thread::spawn(move || {
        actions::apply_runtime_volume(vol);
    });
}

fn set_live_mute_realtime(mute: bool) {
    std::thread::spawn(move || {
        actions::set_runtime_mute(mute);
    });
}

fn get_cache_dir() -> PathBuf {
    let mut dir = dirs_or_home_cache();
    dir.push("soberano_thumbnails");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn launch_wallpaper_animator_studio() {
    spawn_self_cli(&["--launch-wa-studio"]);
}

fn current_active_wallpaper() -> (Option<PathBuf>, bool) {
    let cache_dir = dirs_or_home_cache();
    if is_live_engine_running() {
        let state = cache_dir.join("soberano_livewallpaper.state");
        if let Ok(content) = fs::read_to_string(state) {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                return (Some(canonical_or_self(Path::new(trimmed))), true);
            }
        }
    }

    let state = cache_dir.join("soberano_wallpaper.txt");
    if let Ok(content) = fs::read_to_string(state) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            let mut pb = PathBuf::from(trimmed);
            if !pb.exists() {
                let webp = pb.with_extension("webp");
                if webp.exists() {
                    pb = webp;
                }
            }
            return (Some(pb), false);
        }
    }

    (None, false)
}

fn detect_category(name_lower: &str) -> &'static str {
    if name_lower.contains("dynamic") {
        "Dynamic"
    } else if name_lower.contains("anime") || name_lower.contains("girl") || name_lower.contains("chan") || name_lower.contains("manga") {
        "Anime"
    } else if name_lower.contains("lofi") || name_lower.contains("chill") || name_lower.contains("room") || name_lower.contains("coffee") || name_lower.contains("cafe") || name_lower.contains("study") {
        "Lofi"
    } else if name_lower.contains("space") || name_lower.contains("moon") || name_lower.contains("star") || name_lower.contains("galaxy") || name_lower.contains("aurora") || name_lower.contains("northern") || name_lower.contains("eclipse") {
        "Space"
    } else if name_lower.contains("city") || name_lower.contains("street") || name_lower.contains("building") || name_lower.contains("road") {
        "City"
    } else if name_lower.contains("nature") || name_lower.contains("forest") || name_lower.contains("mountain") || name_lower.contains("lake") || name_lower.contains("river") || name_lower.contains("beach") || name_lower.contains("sunset") || name_lower.contains("sunrise") {
        "Natureza"
    } else {
        "Outros"
    }
}

fn get_thumbnail_path(orig: &Path, cache_dir: &Path) -> PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    orig.hash(&mut hasher);
    let hash_val = hasher.finish();
    let fname = format!("{:016x}.jpg", hash_val);
    cache_dir.join(fname)
}

fn thumbnail_is_fresh(orig: &Path, thumb: &Path) -> bool {
    let Ok(tm) = fs::metadata(thumb) else {
        return false;
    };
    if tm.len() <= 1000 {
        return false;
    }
    match (tm.modified(), fs::metadata(orig).and_then(|m| m.modified())) {
        (Ok(t_mod), Ok(o_mod)) => t_mod >= o_mod,
        _ => true,
    }
}

fn ensure_thumbnail(orig: &Path, thumb: &Path) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    if thumbnail_is_fresh(orig, thumb) {
        return true;
    }
    // Atomic write with unique per-call temp path so UI and background threads never collide
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = thumb.with_extension(format!("jpg.tmp.{}.{seq}", std::process::id()));
    if let Ok(pixbuf) = Pixbuf::from_file_at_scale(orig, 500, 281, true) {
        if pixbuf.savev(&tmp, "jpeg", &[("quality", "90")]).is_ok() {
            if fs::rename(&tmp, thumb).is_ok() {
                return true;
            }
            let _ = fs::remove_file(&tmp);
        }
    }
    false
}

fn ensure_workshop_thumbnail(item_dir: &Path, thumb: &Path) -> PathBuf {
    let item_id = item_dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let cache_dir = get_cache_dir();
    let hires = cache_dir.join(format!("hires_{}.jpg", item_id));
    if hires.exists() && fs::metadata(&hires).map(|m| m.len() > 1000).unwrap_or(false) {
        return hires;
    }

    if thumb.exists() && fs::metadata(thumb).map(|m| m.len() > 1000).unwrap_or(false) {
        return thumb.to_path_buf();
    }

    // 1. If it has an .mp4 or .webm, extract 640x360 crisp frame via ffmpegthumbnailer
    if let Ok(entries) = fs::read_dir(item_dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let p = entry.path();
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                let ext_l = ext.to_lowercase();
                if ext_l == "mp4" || ext_l == "webm" {
                    let res = Command::new("ffmpegthumbnailer")
                        .args([
                            "-i", p.to_string_lossy().as_ref(),
                            "-o", thumb.to_string_lossy().as_ref(),
                            "-s", "640",
                            "-q", "9",
                            "-t", "25%",
                        ])
                        .output();
                    if let Ok(o) = res {
                        if o.status.success() && thumb.exists() && fs::metadata(thumb).map(|m| m.len() > 1000).unwrap_or(false) {
                            return thumb.to_path_buf();
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback to preview.* image
    for cand in ["preview.jpg", "preview.png", "preview.gif", "preview.webp"] {
        let prev_p = item_dir.join(cand);
        if prev_p.is_file() {
            if let Ok(pixbuf) = Pixbuf::from_file_at_scale(&prev_p, 500, 281, true) {
                let _ = pixbuf.savev(thumb, "jpeg", &[("quality", "90")]);
                return thumb.to_path_buf();
            }
            return prev_p;
        }
    }

    thumb.to_path_buf()
}

fn mtime_nanos(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|md| md.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn dir_fingerprint(dir: &Path, max_depth: usize) -> (usize, u128) {
    if !dir.is_dir() {
        return (0, 0);
    }
    let mut count = 0usize;
    let mut newest = mtime_nanos(dir);
    for entry in WalkDir::new(dir).max_depth(max_depth).into_iter().filter_map(|e| e.ok()) {
        if entry.depth() == 0 {
            continue;
        }
        count += 1;
        newest = newest.max(mtime_nanos(entry.path()));
    }
    (count, newest)
}

fn compute_wallpaper_signature(
    wall_dir: &Path,
    workshop_dirs: &[PathBuf],
    vdf_files: &[PathBuf],
    wa_dir: &Path,
    live_engine_installed: bool,
    wa_installed: bool,
) -> String {
    use std::fmt::Write as _;

    let mut sig = String::with_capacity(256);
    let (sc, st) = dir_fingerprint(wall_dir, 2);
    let _ = write!(
        sig,
        "v3|live={}|wa={}|static={sc}:{st}",
        u8::from(live_engine_installed),
        u8::from(wa_installed)
    );

    for vdf in vdf_files {
        let _ = write!(sig, "|vdf={}", mtime_nanos(vdf));
    }

    let mut sorted_ws: Vec<&PathBuf> = workshop_dirs.iter().collect();
    sorted_ws.sort();
    for ws in sorted_ws {
        let (wc, wt) = dir_fingerprint(ws, 2);
        let _ = write!(sig, "|ws={}#{wc}:{wt}", ws.display());
    }

    if wa_installed {
        let (ac, at) = dir_fingerprint(wa_dir, 2);
        let _ = write!(sig, "|wadir={ac}:{at}");
    }

    sig
}

fn scan_wallpapers() -> Vec<WallpaperItem> {
    scan_wallpapers_with_options(false)
}

pub(crate) fn scan_wallpapers_with_options(force_refresh: bool) -> Vec<WallpaperItem> {
    let cache_root = dirs_or_home_cache();
    let manifest_file = cache_root.join("soberano_wallpapers_manifest.json");
    let sig_file = cache_root.join("soberano_wallpapers_manifest.sig");

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let wall_dir = PathBuf::from(&home).join("dotfiles/wallpapers");
    let live_installed = is_live_engine_installed();
    let wa_installed = is_wallpaper_animator_installed();
    let workshop_dirs = if live_installed {
        find_workshop_dirs()
    } else {
        Vec::new()
    };
    let vdf_files = [
        PathBuf::from(&home).join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        PathBuf::from(&home).join(".steam/steam/steamapps/libraryfolders.vdf"),
    ];
    let wa_dir = PathBuf::from(&home).join(".wallpaper-animator/wallpapers");

    let current_sig = compute_wallpaper_signature(
        &wall_dir,
        &workshop_dirs,
        &vdf_files,
        &wa_dir,
        live_installed,
        wa_installed,
    );

    // Fast-path: Instant load in ~1ms from cached manifest ONLY when the source
    // signature (static dirs, Steam Workshop dirs, libraryfolders.vdf, WA dir,
    // and installed engines) still matches and every listed path exists.
    if !force_refresh && manifest_file.exists() && sig_file.exists() {
        if let (Ok(saved_sig), Ok(content)) = (
            fs::read_to_string(&sig_file),
            fs::read_to_string(&manifest_file),
        ) {
            if saved_sig.trim() == current_sig {
                if let Ok(cached) = serde_json::from_str::<Vec<WallpaperItem>>(&content) {
                    if !cached.is_empty() && cached.iter().all(|item| item.path.exists()) {
                        return cached;
                    }
                }
            }
        }
    }

    let cache_dir = get_cache_dir();

    let mut items = Vec::new();

    // 1. Scan Static Wallpapers (Our Curated Dotfiles Collection)
    if wall_dir.is_dir() {
        for entry in WalkDir::new(&wall_dir).max_depth(2).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                    let ext_lower = ext.to_lowercase();
                    if ["png", "jpg", "jpeg", "webp"].contains(&ext_lower.as_str()) {
                        let thumb = get_thumbnail_path(p, &cache_dir);

                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Wallpaper");
                        let category = detect_category(&stem.to_lowercase()).to_string();
                        items.push(WallpaperItem {
                            path: p.to_path_buf(),
                            name: stem.to_string(),
                            category,
                            thumbnail_path: thumb,
                            preview_path: p.to_path_buf(),
                            kind: WallpaperKind::Static,
                        });
                    }
                }
            }
        }
    }

    // 2. Scan Steam Workshop & Live Wallpapers (Only if Wallpaper Engine is installed)
    if live_installed {
        let mut seen_live_paths: HashSet<PathBuf> = HashSet::new();
        for ws_dir in &workshop_dirs {
            if let Ok(entries) = fs::read_dir(ws_dir) {
                for entry in entries.filter_map(|e| e.ok()) {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let canon = canonical_or_self(&p);
                    if !seen_live_paths.insert(canon.clone()) {
                        continue;
                    }

                    let info = inspect_workshop_item(&canon, detect_category);
                    let thumb = get_thumbnail_path(&canon, &cache_dir);
                    let crisp_preview = ensure_workshop_thumbnail(&canon, &thumb);

                    items.push(WallpaperItem {
                        path: canon,
                        name: info.title,
                        category: info.category,
                        thumbnail_path: crisp_preview.clone(),
                        preview_path: crisp_preview,
                        kind: WallpaperKind::Live {
                            engine_type: info.engine_type,
                            subtype: info.subtype,
                            caps: info.caps,
                        },
                    });
                }
            }
        }
    }

    // 3. Scan Wallpaper Animator AI-generated wallpapers (if installed)
    if wa_installed && wa_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&wa_dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }

                    let image_file = p.join("image.png");
                    let thumb_file = p.join("thumb.jpg");
                    let video_file = p.join("video.mp4");
                    let meta_file = p.join("meta.json");

                    // Must have at least image.png to be valid
                    if !image_file.exists() {
                        continue;
                    }

                    // Parse title from meta.json
                    let mut title = p.file_name().and_then(|s| s.to_str()).unwrap_or("IA Wallpaper").to_string();
                    if meta_file.is_file() {
                        if let Ok(content) = fs::read_to_string(&meta_file) {
                            if let Ok(meta) = serde_json::from_str::<WaMetaJson>(&content) {
                                if let Some(t) = meta.title {
                                    if !t.trim().is_empty() {
                                        title = t.trim().to_string();
                                    }
                                }
                            }
                        }
                    }

                    // thumb.jpg exists for all items (87/87), use it directly as thumbnail
                    // For the cache key, use thumb.jpg path so it doesn't re-encode unnecessarily
                    let thumbnail_path = if thumb_file.exists() {
                        thumb_file.clone()
                    } else {
                        // fallback: generate from image.png
                        let cache_thumb = get_thumbnail_path(&image_file, &cache_dir);
                        ensure_thumbnail(&image_file, &cache_thumb);
                        cache_thumb
                    };

                    let preview_path = image_file.clone();

                    if video_file.exists() {
                        // Animated: video.mp4 present — apply via mpvpaper through soberano-livewallpaper.sh
                        items.push(WallpaperItem {
                            path: p.clone(),
                            name: title,
                            category: "Wallpaper Animator".to_string(),
                            thumbnail_path,
                            preview_path,
                            kind: WallpaperKind::Live {
                                engine_type: "WA-Video".to_string(),
                                subtype: LiveSubtype::Video,
                                caps: LiveCapabilities::default(),
                            },
                        });
                    } else {
                        // Static: only image.png — apply via WallpaperSelect.sh (matugen + awww)
                        items.push(WallpaperItem {
                            path: image_file.clone(),
                            name: title,
                            category: "Wallpaper Animator".to_string(),
                            thumbnail_path,
                            preview_path,
                            kind: WallpaperKind::Static,
                        });
                    }
                }
            }
    }

    items.sort_by_key(|a| a.name.to_lowercase());

    if let Ok(json) = serde_json::to_string(&items) {
        atomic_write_string(&manifest_file, &json);
        atomic_write_string(&sig_file, &format!("{current_sig}\n"));
    }

    items
}

fn apply_wallpaper(item: &WallpaperItem) {
    let exe = std::env::current_exe().unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join("dotfiles/scripts/wallpaper-picker-rs")
    });
    match &item.kind {
        WallpaperKind::Live { engine_type, .. } => {
            let _ = Command::new(&exe)
                .args(["--live", item.path.to_string_lossy().as_ref()])
                .env("WA_ENGINE_TYPE", engine_type.as_str())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        WallpaperKind::Static => {
            let _ = Command::new(&exe)
                .args(["--apply", item.path.to_string_lossy().as_ref()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

fn apply_live_dir(dir: &Path) {
    let exe = std::env::current_exe().unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join("dotfiles/scripts/wallpaper-picker-rs")
    });
    let _ = Command::new(&exe)
        .args(["--live", dir.to_string_lossy().as_ref()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn stop_live_wallpaper() {
    spawn_self_cli(&["--live-stop"]);
}

fn load_css() -> gtk4::CssProvider {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
    let provider = gtk4::CssProvider::new();
    let colors = load_system_colors();

    let accent = &colors.accent;
    let window_bg = &colors.window_bg;
    let card_bg = &colors.card_bg;
    let window_fg = &colors.window_fg;

    let (st, texture) = soberano_theme_style::ThemeUiStyle::resolve_for_app_with_tokens(
        "wallpaper",
        ".studio-deck",
        ".vault-card, .hero-stage, .settings-card",
        accent,
        window_fg,
    );
    let deck_bg = hex_to_rgba(window_bg, st.shell_bg_alpha);
    let deck_border = st.shell_border_css(accent, window_fg);
    let deck_glow = hex_to_rgba(accent, 0.55);
    let shell_bw = st.shell_bw;
    let shell_radius = st.shell_radius;
    let card_radius = st.card_radius;
    let control_radius = st.control_radius;
    let pill_radius = st.pill_radius;
    let thumb_radius = st.thumb_radius;
    let badge_radius = st.pill_radius.min(6);
    let font_family = st.font_family;
    let title_transform = st.title_transform;
    let letter_spacing = st.letter_spacing;

    let hero_bg = hex_to_rgba(card_bg, 0.70);
    let hero_border = hex_to_rgba(accent, 0.25);
    let hero_frame_border = hex_to_rgba(accent, 0.50);
    let hero_frame_glow = hex_to_rgba(accent, 0.32);

    let accent_badge_bg = hex_to_rgba(accent, 0.16);
    let accent_badge_border = hex_to_rgba(accent, 0.38);
    let accent_on_fg = {
        let hex = accent.trim().trim_start_matches('#');
        let is_light = if hex.len() >= 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(120) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(120) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(120) as f32 / 255.0;
            (0.299 * r + 0.587 * g + 0.114 * b) > 0.56
        } else {
            false
        };
        if is_light { "#121216" } else { "#ffffff" }
    };

    let btn_apply_shadow = hex_to_rgba(accent, 0.45);
    let btn_apply_hover_shadow = hex_to_rgba(accent, 0.65);

    let search_focus_border = accent;
    let search_focus_shadow = hex_to_rgba(accent, 0.25);

    let card_bg_rgba = hex_to_rgba(card_bg, 0.78);
    let card_hover_bg = hex_to_rgba(card_bg, 0.98);
    let card_hover_border = accent;
    let card_hover_glow = hex_to_rgba(accent, 0.38);
    let card_selected_glow = hex_to_rgba(accent, 0.55);

    let scroll_slider_bg = hex_to_rgba(accent, 0.40);
    let text_secondary = hex_to_rgba(window_fg, 0.70);
    let text_muted = hex_to_rgba(window_fg, 0.45);

    let ui_css = format!(
        r#"
        window.wallpaper-overlay {{
            background-color: rgba(3, 4, 7, 0.75);
        }}

        /* The Cinema Studio Floating Deck */
        .studio-deck {{
            background-color: {deck_bg};
            border: {shell_bw}px solid {deck_border};
            border-radius: {shell_radius}px;
            box-shadow: 0 35px 90px rgba(0, 0, 0, 0.9), 0 0 2px {deck_glow};
            padding: 24px;
            font-family: {font_family};
        }}

        /* Left Hero Stage (Curator Showcase) */
        .hero-stage {{
            background-color: {hero_bg};
            border: 1px solid {hero_border};
            border-radius: {card_radius}px;
            padding: 22px;
            min-width: 480px;
        }}

        .hero-stage.banner-mode {{
            min-width: 0px;
            padding: 12px 16px;
        }}

        .hero-stage.cinema-mode {{
            min-width: 640px;
            padding: 24px;
        }}

        .hero-image-frame {{
            border-radius: {thumb_radius}px;
            border: 2px solid {hero_frame_border};
            box-shadow: 0 18px 40px rgba(0, 0, 0, 0.70), 0 0 30px {hero_frame_glow};
            min-width: 440px;
            min-height: 248px;
        }}

        .hero-stage.cinema-mode .hero-image-frame {{
            min-width: 600px;
            min-height: 338px;
        }}

        .hero-stage.banner-mode .hero-image-frame {{
            min-width: 280px;
            min-height: 158px;
        }}

        .hero-title {{
            font-size: 20px;
            font-weight: 800;
            color: #ffffff;
            letter-spacing: {letter_spacing};
            text-transform: {title_transform};
            margin-top: 12px;
        }}

        .hero-category-badge {{
            font-size: 11px;
            font-weight: 700;
            color: {accent};
            background-color: {accent_badge_bg};
            border: 1px solid {accent_badge_border};
            border-radius: {pill_radius}px;
            padding: 4px 12px;
            letter-spacing: 0.5px;
        }}

        .hero-status-pill {{
            font-size: 11px;
            font-weight: 700;
            border-radius: {pill_radius}px;
            padding: 4px 12px;
        }}

        .hero-status-pill.active {{
            color: {accent_on_fg};
            background-color: {accent};
            box-shadow: 0 0 14px {card_hover_glow};
        }}

        .hero-status-pill.idle {{
            color: rgba(255, 255, 255, 0.65);
            background-color: rgba(255, 255, 255, 0.08);
        }}

        .hero-btn-apply {{
            background-image: none;
            background-color: {accent};
            border: none;
            border-radius: {control_radius}px;
            color: {accent_on_fg};
            font-size: 14px;
            font-weight: 800;
            letter-spacing: 0.6px;
            padding: 13px 20px;
            box-shadow: 0 6px 22px {btn_apply_shadow};
            transition: all 200ms cubic-bezier(0.16, 1, 0.3, 1);
        }}

        .hero-btn-apply:hover {{
            background-image: none;
            background-color: {accent};
            box-shadow: 0 8px 30px {btn_apply_hover_shadow};
            transform: translateY(-2px);
        }}

        .hero-btn-random {{
            background-image: none;
            background-color: {accent_badge_bg};
            border: 1px solid {accent_badge_border};
            border-radius: {control_radius}px;
            color: {accent};
            font-size: 13px;
            font-weight: 700;
            padding: 10px 18px;
            transition: all 200ms cubic-bezier(0.16, 1, 0.3, 1);
        }}

        .hero-btn-random:hover {{
            background-image: none;
            background-color: {accent};
            color: #ffffff;
            box-shadow: 0 4px 16px {card_hover_glow};
        }}

        .hero-btn-stop {{
            background-image: none;
            background-color: rgba(255, 84, 80, 0.16);
            border: 1px solid rgba(255, 84, 80, 0.45);
            border-radius: {control_radius}px;
            color: #ff5450;
            font-size: 13px;
            font-weight: 700;
            padding: 10px 18px;
            transition: all 200ms cubic-bezier(0.16, 1, 0.3, 1);
        }}

        .hero-btn-stop:hover {{
            background-image: none;
            background-color: #ff5450;
            color: #ffffff;
            box-shadow: 0 4px 16px rgba(255, 84, 80, 0.4);
        }}

        .hero-hint {{
            font-size: 11px;
            color: {text_muted};
            letter-spacing: 0.3px;
            padding-top: 6px;
        }}

        /* Right Vault Stage */
        .vault-stage {{
            padding-left: 12px;
        }}

        entry.search-field, .search-field {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.06);
            border: 1px solid rgba(255, 255, 255, 0.12);
            border-radius: {card_radius}px;
            color: #ffffff;
            caret-color: {search_focus_border};
            font-size: 13px;
            padding: 10px 18px;
            min-width: 170px;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
            transition: all 220ms ease;
        }}

        entry.search-field:focus, entry.search-field:focus-within,
        .search-field:focus, .search-field:focus-within {{
            background-color: rgba(255, 255, 255, 0.09);
            border-color: {search_focus_border};
            box-shadow: 0 0 0 2px {search_focus_shadow};
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}

        /* Top Navigation Tabs */
        .tab-btn {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.05);
            border: 1px solid rgba(255, 255, 255, 0.10);
            border-radius: {control_radius}px;
            color: {text_secondary};
            font-size: 12px;
            font-weight: 700;
            padding: 9px 12px;
            transition: all 180ms ease;
        }}

        .tab-btn:hover {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.12);
            color: #ffffff;
        }}

        .tab-btn.active {{
            background-image: none;
            background-color: {accent};
            border-color: {accent};
            color: #ffffff;
            box-shadow: 0 4px 14px {card_hover_glow};
        }}

        /* Category Filter Chips */
        .category-chip {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.05);
            border: 1px solid rgba(255, 255, 255, 0.10);
            border-radius: {pill_radius}px;
            color: {text_secondary};
            font-size: 12px;
            font-weight: 600;
            padding: 6px 14px;
            transition: all 180ms ease;
        }}

        .category-chip:hover {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.12);
            color: #ffffff;
            border-color: rgba(255, 255, 255, 0.25);
        }}

        .category-chip.active {{
            background-image: none;
            background-color: {accent};
            border-color: {accent};
            color: #ffffff;
            box-shadow: 0 4px 14px {card_hover_glow};
        }}

        .category-chip.compact-chip {{
            font-size: 11px;
            padding: 5px 10px;
        }}

        .vault-close-btn {{
            background-image: none;
            background-color: rgba(255, 255, 255, 0.06);
            border: 1px solid rgba(255, 255, 255, 0.10);
            border-radius: {control_radius}px;
            color: {text_secondary};
            font-size: 13px;
            font-weight: bold;
            padding: 8px 14px;
            transition: all 160ms ease;
        }}

        .vault-close-btn:hover {{
            background-image: none;
            background-color: #ff5450;
            border-color: #ff5450;
            color: #ffffff;
            box-shadow: 0 4px 14px rgba(255, 84, 80, 0.4);
        }}

        /* Wallpaper Thumbnails Grid */
        .vault-card {{
            background-image: none;
            background-color: {card_bg_rgba};
            border: 1px solid rgba(255, 255, 255, 0.08);
            border-radius: {card_radius}px;
            padding: 6px;
            margin: 5px;
            transition: all 220ms cubic-bezier(0.16, 1, 0.3, 1);
        }}

        .vault-card:hover {{
            background-color: {card_hover_bg};
            border-color: {card_hover_border};
            box-shadow: 0 12px 28px rgba(0, 0, 0, 0.6), 0 0 20px {card_hover_glow};
            transform: scale(1.03) translateY(-2px);
        }}

        .vault-card.selected {{
            border: 2px solid {accent};
            box-shadow: 0 0 22px {card_selected_glow};
        }}

        .card-thumb-image {{
            border-radius: {thumb_radius}px;
        }}

        .card-caption {{
            font-size: 11px;
            font-weight: 600;
            color: {window_fg};
            padding-top: 5px;
            padding-bottom: 2px;
        }}

        .vault-card:hover .card-caption {{
            color: {accent};
        }}

        .card-badge-active {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: {accent};
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-audio {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #00bcd4;
            box-shadow: 0 0 8px rgba(0, 188, 212, 0.45);
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-scene {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #9c27b0;
            box-shadow: 0 0 8px rgba(156, 39, 176, 0.45);
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-video {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #ff5450;
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-mouse {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #2979ff;
            box-shadow: 0 0 8px rgba(41, 121, 255, 0.45);
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-xray {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #e91e63;
            box-shadow: 0 0 8px rgba(233, 30, 99, 0.50);
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        .card-badge-web {{
            font-size: 9px;
            font-weight: 800;
            color: #ffffff;
            background-color: #00897b;
            box-shadow: 0 0 8px rgba(0, 137, 123, 0.45);
            border-radius: {badge_radius}px;
            padding: 2px 6px;
            letter-spacing: 0.5px;
        }}

        /* Wallpaper Engine Settings Dashboard Cards */
        .settings-card {{
            background-color: {card_bg_rgba};
            border: 1px solid rgba(255, 255, 255, 0.08);
            border-radius: {card_radius}px;
            padding: 18px 22px;
            margin-bottom: 12px;
        }}

        .compat-hint-btn {{
            background-color: rgba(255, 183, 77, 0.14);
            color: #ffd180;
            border: 1px solid rgba(255, 183, 77, 0.38);
            border-radius: {control_radius}px;
            padding: 6px 10px;
            font-size: 11px;
            font-weight: 700;
        }}

        .compat-hint-btn:hover {{
            background-color: rgba(255, 183, 77, 0.24);
            border-color: rgba(255, 183, 77, 0.65);
        }}

        .prop-divider {{
            border-bottom: 1px solid rgba(255, 255, 255, 0.06);
            padding-bottom: 10px;
            margin-bottom: 6px;
        }}

        .settings-card-title {{
            font-size: 14px;
            font-weight: 800;
            color: #ffffff;
            letter-spacing: {letter_spacing};
            text-transform: {title_transform};
            margin-bottom: 8px;
        }}

        .settings-row-label {{
            font-size: 13px;
            font-weight: 600;
            color: #ffffff;
        }}

        .settings-row-desc {{
            font-size: 11px;
            color: {text_muted};
        }}

        /* Modern GTK Scale Slider */
        scale trough {{
            background-color: rgba(255, 255, 255, 0.10);
            border-radius: {pill_radius}px;
            min-height: 8px;
        }}

        scale highlight {{
            background-color: {accent};
            border-radius: {pill_radius}px;
            min-height: 8px;
        }}

        scale slider {{
            background-color: #ffffff;
            border-radius: {pill_radius}px;
            min-width: 16px;
            min-height: 16px;
            box-shadow: 0 2px 6px rgba(0, 0, 0, 0.5);
        }}

        /* Modern GTK Switch */
        switch {{
            background-color: rgba(255, 255, 255, 0.12);
            border-radius: {pill_radius}px;
            border: 1px solid rgba(255, 255, 255, 0.15);
            min-width: 44px;
            min-height: 24px;
        }}

        switch:checked {{
            background-color: {accent};
            border-color: {accent};
        }}

        /* Custom Modern Scrollbar */
        scrolledwindow scrollbar.vertical {{
            background-color: transparent;
            min-width: 6px;
        }}
        scrolledwindow scrollbar.vertical slider {{
            background-color: {scroll_slider_bg};
            border-radius: {pill_radius}px;
            min-width: 6px;
            transition: background-color 200ms ease;
        }}
        scrolledwindow scrollbar.vertical slider:hover {{
            background-color: {accent};
        }}
        {texture}
        "#,
    );

    provider.load_from_string(&ui_css);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
    provider
}

fn watch_theme_changes(
    provider_slot: Rc<RefCell<Option<gtk4::CssProvider>>>,
    window: ApplicationWindow,
) -> Vec<gtk4::gio::FileMonitor> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = PathBuf::from(
        std::env::var("XDG_CACHE_HOME").unwrap_or_else(|_| format!("{home}/.cache")),
    );
    let gtk4_dir = PathBuf::from(
        std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config")),
    )
    .join("gtk-4.0");
    let colors_path = gtk4_dir.join("colors.css");

    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let reload_now = {
        let slot = Rc::clone(&provider_slot);
        let win = window.clone();
        Rc::new(move || {
            if let Some(display) = gdk::Display::default() {
                if let Some(prev) = slot.borrow_mut().take() {
                    gtk4::style_context_remove_provider_for_display(&display, &prev);
                }
            }
            let next = load_css();
            *slot.borrow_mut() = Some(next);
            win.queue_draw();
        })
    };
    let schedule_reload = {
        let pending = Rc::clone(&pending);
        let reload = Rc::clone(&reload_now);
        let colors_path = colors_path.clone();
        Rc::new(move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_inner = Rc::clone(&pending);
            let reload_inner = Rc::clone(&reload);
            let colors_inner = colors_path.clone();
            let id = glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                *pending_inner.borrow_mut() = None;
                let empty_colors = fs::metadata(&colors_inner)
                    .map(|m| m.len() == 0)
                    .unwrap_or(false);
                if empty_colors {
                    let reload_retry = Rc::clone(&reload_inner);
                    glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                        reload_retry();
                    });
                    return;
                }
                reload_inner();
            });
            *pending.borrow_mut() = Some(id);
        })
    };

    let mut monitors = Vec::new();
    let watched_dirs: [(PathBuf, &[&str]); 2] = [
        (gtk4_dir, &["colors.css", "settings.ini"]),
        (
            cache_dir,
            &[
                soberano_theme_style::ACTIVE_THEME_FILE,
                soberano_theme_style::ACTIVE_EXT_SLUG_FILE,
                soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE,
                soberano_theme_style::MATUGEN_LIGHT_FILE,
                soberano_theme_style::APP_THEMES_FILE,
            ],
        ),
    ];
    for (dir, names) in watched_dirs {
        let dir_file = gtk4::gio::File::for_path(&dir);
        if let Ok(mon) = dir_file.monitor_directory(
            gtk4::gio::FileMonitorFlags::NONE,
            gtk4::gio::Cancellable::NONE,
        ) {
            let trigger = Rc::clone(&schedule_reload);
            let allow: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
            mon.connect_changed(move |_, file, other, _| {
                let matches = |f: &gtk4::gio::File| {
                    f.basename()
                        .and_then(|b| b.to_str().map(|s| allow.iter().any(|a| a == s)))
                        .unwrap_or(false)
                };
                if matches(file) || other.is_some_and(matches) {
                    trigger();
                }
            });
            monitors.push(mon);
        }
    }
    monitors
}

fn build_ui(app: &Application) {
    let provider_slot = Rc::new(RefCell::new(Some(load_css())));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Wallpaper Studio")
        .default_width(1440)
        .default_height(840)
        .build();

    let theme_monitors = watch_theme_changes(Rc::clone(&provider_slot), window.clone());
    window.connect_destroy(move |_| {
        let _ = &theme_monitors;
    });

    window.add_css_class("wallpaper-overlay");

    // Wayland Layer Shell
    window.init_layer_shell();
    window.set_namespace(Some("soberano-wallpaper-picker"));
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);

    let all_wallpapers = scan_wallpapers();

    // Separate: Static (curated), Live (Steam Engine), WA (Wallpaper Animator AI)
    let mut static_wallpapers = Vec::new();
    let mut live_wallpapers = Vec::new();
    let mut wa_wallpapers = Vec::new();

    for w in all_wallpapers {
        if w.category == "Wallpaper Animator" {
            wa_wallpapers.push(w);
        } else {
            match w.kind {
                WallpaperKind::Static => static_wallpapers.push(w),
                WallpaperKind::Live { .. } => live_wallpapers.push(w),
            }
        }
    }

    // Pre-warm missing static thumbnails asynchronously in exact grid order on a
    // dedicated background thread so cold-start stays instant (<50ms) and the first
    // visible viewport cards finish within ~300ms without blocking the GTK main loop.
    let bg_jobs: Vec<(PathBuf, PathBuf)> = static_wallpapers
        .iter()
        .filter(|w| !thumbnail_is_fresh(&w.path, &w.thumbnail_path))
        .map(|w| (w.path.clone(), w.thumbnail_path.clone()))
        .collect();
    if !bg_jobs.is_empty() {
        std::thread::spawn(move || {
            for (orig, thumb) in bg_jobs {
                let _ = ensure_thumbnail(&orig, &thumb);
            }
        });
    }

    let has_wa_support = is_wallpaper_animator_installed() && !wa_wallpapers.is_empty();

    // Single check of current active wallpaper (Eliminates the 105 pgrep subprocesses bottleneck!)
    let has_live_support = is_live_engine_installed() && !live_wallpapers.is_empty();
    let (current_active_path, raw_live_active) = current_active_wallpaper();
    let is_live_active = raw_live_active && has_live_support;

    // Default selected item
    let initial_item = if let Some(ref cur) = current_active_path {
        let cur_canon = canonical_or_self(cur);
        if is_live_active {
            live_wallpapers
                .iter()
                .find(|w| canonical_or_self(&w.path) == cur_canon)
                .cloned()
                .or_else(|| {
                    wa_wallpapers
                        .iter()
                        .find(|w| canonical_or_self(&w.path) == cur_canon)
                        .cloned()
                })
        } else {
            static_wallpapers
                .iter()
                .find(|w| canonical_or_self(&w.path) == cur_canon)
                .cloned()
        }
    } else {
        None
    };

    let selected_item = Rc::new(RefCell::new(
        initial_item.unwrap_or_else(|| {
            static_wallpapers.first().cloned().unwrap_or(WallpaperItem {
                path: PathBuf::new(),
                name: "Nenhum".to_string(),
                category: "Todos".to_string(),
                thumbnail_path: PathBuf::new(),
                preview_path: PathBuf::new(),
                kind: WallpaperKind::Static,
            })
        }),
    ));

    let live_config = Rc::new(RefCell::new(load_live_config()));
    let playlist_ui_holder: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

    // Root overlay container
    let root_box = GtkBox::new(Orientation::Vertical, 0);
    root_box.set_valign(gtk4::Align::Center);
    root_box.set_halign(gtk4::Align::Center);

    let wp_layout = soberano_theme_style::read_tool_layout("wallpaper");
    let is_banner_bar = matches!(wp_layout.as_str(), "banner" | "strip" | "showcase");
    let hide_hero = matches!(wp_layout.as_str(), "gallery" | "wall" | "compact");
    let grid_cols: u32 = match wp_layout.as_str() {
        "wall" => 6,
        "gallery" => 5,
        "banner" | "strip" | "wide-split" => 4,
        "cinema" | "showcase" => 2,
        _ => 3,
    };
    let (deck_w, deck_h): (i32, i32) = match wp_layout.as_str() {
        "wide-split" => (1600, 840),
        "wall" => (1560, 880),
        "cinema" => (1480, 820),
        "compact" => (1040, 660),
        "strip" | "showcase" => (1380, 840),
        _ => (1380, 800),
    };

    // Studio Deck Main Container
    let studio_deck = GtkBox::new(
        if is_banner_bar {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        },
        if is_banner_bar { 14 } else { 20 },
    );
    studio_deck.add_css_class("studio-deck");
    studio_deck.set_size_request(deck_w, deck_h);

    // -------------------------------------------------------------------------
    // LEFT STAGE: The Curator Showcase (Hero View)
    // -------------------------------------------------------------------------
    let hero_stage = GtkBox::new(
        if is_banner_bar {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        16,
    );
    hero_stage.add_css_class("hero-stage");
    if is_banner_bar {
        hero_stage.add_css_class("banner-mode");
        hero_stage.set_vexpand(false);
    } else if wp_layout == "cinema" {
        hero_stage.add_css_class("cinema-mode");
    }
    if hide_hero {
        hero_stage.set_visible(false);
    }

    let hero_picture = Picture::new();
    hero_picture.set_content_fit(ContentFit::Cover);
    hero_picture.set_can_shrink(true);
    let (hero_scale_w, hero_scale_h) = if is_banner_bar {
        hero_picture.set_size_request(280, 158);
        hero_picture.set_vexpand(false);
        hero_picture.set_hexpand(false);
        (280, 158)
    } else if wp_layout == "cinema" {
        hero_picture.set_size_request(600, 338);
        (1200, 676)
    } else {
        hero_picture.set_size_request(HERO_W, HERO_H);
        (HERO_W * 2, HERO_H * 2)
    };
    hero_picture.add_css_class("hero-image-frame");

    // Decode via GdkPixbuf (supports WebP/PNG/JPG reliably without GTK4 glycin blanking on 4K WebP)
    let update_hero_image = move |pic_widget: &Picture, path: &Path| {
        if let Ok(pb) = Pixbuf::from_file_at_scale(path, hero_scale_w, hero_scale_h, true) {
            #[allow(deprecated)]
            let tex = gdk::Texture::for_pixbuf(&pb);
            pic_widget.set_paintable(Some(&tex));
        } else {
            pic_widget.set_filename(Some(path));
        }
    };
    update_hero_image(&hero_picture, &selected_item.borrow().preview_path);

    // Metadata Row
    let meta_row = GtkBox::new(Orientation::Horizontal, 8);
    meta_row.set_valign(gtk4::Align::Center);

    let category_badge = Label::new(None);
    category_badge.add_css_class("hero-category-badge");

    let status_pill = Label::new(None);
    status_pill.add_css_class("hero-status-pill");

    let cur_active_path_rc = current_active_path.as_ref().map(|p| canonical_or_self(p));
    let update_meta_labels = move |cat_widget: &Label, status_widget: &Label, item: &WallpaperItem| {
        match &item.kind {
            WallpaperKind::Live {
                engine_type,
                subtype,
                caps,
            } => {
                if engine_type == "WA-Video" {
                    cat_widget.set_text("✨ IA WALLPAPER ANIMATOR • VÍDEO ANIMADO");
                } else {
                    match subtype {
                        LiveSubtype::Web => {
                            cat_widget.set_text("󰖟 WALLPAPER WEB (HTML / CEF)");
                        }
                        LiveSubtype::Video => {
                            cat_widget.set_text("🎬 VÍDEO PRÉ-GRAVADO (MP4)");
                        }
                        LiveSubtype::Scene => {
                            if caps.has_xray {
                                if caps.has_audio {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • X-RAY + ÁUDIO");
                                } else {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • X-RAY + MOUSE");
                                }
                            } else if caps.has_mouse && caps.has_audio {
                                cat_widget.set_text("󰍽 CENA INTERATIVA • MOUSE + ÁUDIO");
                            } else if caps.has_mouse {
                                if caps.has_parallax && caps.has_mouse_particles {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • PARALLAX + PARTÍCULAS");
                                } else if caps.has_parallax {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • PARALLAX 3D");
                                } else if caps.has_mouse_particles {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • PARTÍCULAS MOUSE");
                                } else {
                                    cat_widget.set_text("󰍽 CENA INTERATIVA • CURSOR");
                                }
                            } else if caps.has_audio {
                                cat_widget.set_text("󰎈 CENA REATIVA • ÁUDIO");
                            } else {
                                cat_widget.set_text("󰐌 CENA ANIMADA 2D/3D");
                            }
                        }
                    }
                }
            }
            WallpaperKind::Static => {
                if item.category == "Wallpaper Animator" {
                    cat_widget.set_text("✨ IA WALLPAPER ANIMATOR • ESTÁTICO");
                } else {
                    cat_widget.set_text(&format!("󰸉 {}", item.category));
                }
            }
        }

        let is_cur_active = cur_active_path_rc.as_ref() == Some(&canonical_or_self(&item.path));

        if is_cur_active {
            status_widget.set_text(if is_live_active { "✓ LIVE ATIVO NO DESKTOP" } else { "✓ ATUAL NO DESKTOP" });
            status_widget.remove_css_class("idle");
            status_widget.add_css_class("active");
        } else {
            status_widget.set_text("PRONTO PARA APLICAR");
            status_widget.remove_css_class("active");
            status_widget.add_css_class("idle");
        }
    };
    update_meta_labels(&category_badge, &status_pill, &selected_item.borrow());

    meta_row.append(&category_badge);
    meta_row.append(&status_pill);

    // Big Wallpaper Title
    let hero_title = Label::new(Some(&selected_item.borrow().name));
    hero_title.add_css_class("hero-title");
    hero_title.set_halign(gtk4::Align::Start);
    hero_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hero_title.set_max_width_chars(28);

    // Subtle compatibility hint when a selected scene needs audio/mouse enabled in Settings
    let compat_hint_btn = Button::new();
    compat_hint_btn.add_css_class("compat-hint-btn");
    compat_hint_btn.set_halign(gtk4::Align::Fill);
    compat_hint_btn.set_visible(false);

    let scene_props_btn = Button::with_label("󰒓  Propriedades da Cena");
    scene_props_btn.add_css_class("hero-btn-random");
    scene_props_btn.set_visible(false);

    let update_scene_controls = {
        let cfg_ref = Rc::clone(&live_config);
        move |props_btn: &Button, hint_btn: &Button, item: &WallpaperItem| {
            match &item.kind {
                WallpaperKind::Live {
                    engine_type,
                    subtype,
                    caps,
                } if engine_type != "WA-Video" && has_live_support => {
                    let meta = load_wallpaper_scene_meta(&item.path);
                    let prop_count = meta.properties.len();
                    if prop_count > 0 {
                        let prop_id = wallpaper_prop_id(&item.path);
                        let saved = load_wallpaper_prop_overrides(&prop_id);
                        let custom_count = meta
                            .properties
                            .iter()
                            .filter(|p| saved.contains_key(&p.key))
                            .count();
                        if custom_count > 0 {
                            props_btn.set_label(&format!(
                                "󰒓  Propriedades da Cena ({prop_count} • {custom_count} ajust.)"
                            ));
                        } else {
                            props_btn.set_label(&format!(
                                "󰒓  Propriedades da Cena ({prop_count})"
                            ));
                        }
                        props_btn.set_visible(true);
                    } else {
                        props_btn.set_visible(false);
                    }

                    let cfg = cfg_ref.borrow();
                    if (caps.has_audio || meta.supports_audio_processing) && !cfg.audio_processing {
                        hint_btn.set_label("⚠  Cena usa áudio reativo (clique para ativar)");
                        hint_btn.set_visible(true);
                    } else if (caps.has_mouse || *subtype == LiveSubtype::Web) && !cfg.mouse_interaction {
                        hint_btn.set_label("⚠  Interação com mouse desligada (clique para ativar)");
                        hint_btn.set_visible(true);
                    } else if caps.has_parallax && !cfg.parallax {
                        hint_btn.set_label("⚠  Cena usa paralaxe 3D (clique para ativar)");
                        hint_btn.set_visible(true);
                    } else if caps.has_mouse_particles && !cfg.particles {
                        hint_btn.set_label("⚠  Partículas desligadas nesta cena (clique para ativar)");
                        hint_btn.set_visible(true);
                    } else {
                        hint_btn.set_visible(false);
                    }
                }
                _ => {
                    props_btn.set_visible(false);
                    hint_btn.set_visible(false);
                }
            }
        }
    };
    update_scene_controls(&scene_props_btn, &compat_hint_btn, &selected_item.borrow());

    // Action Buttons Row
    let actions_box = GtkBox::new(Orientation::Vertical, 10);
    actions_box.set_vexpand(true);
    actions_box.set_valign(gtk4::Align::End);

    let apply_btn = Button::with_label("󰸉  Aplicar Wallpaper");
    apply_btn.add_css_class("hero-btn-apply");

    let update_apply_btn_label = |btn: &Button, item: &WallpaperItem| {
        match &item.kind {
            WallpaperKind::Live {
                engine_type,
                subtype,
                caps,
            } => {
                if engine_type == "WA-Video" {
                    btn.set_label("✨  Aplicar Vídeo IA (mpvpaper)");
                } else {
                    match subtype {
                        LiveSubtype::Web => {
                            btn.set_label("󰖟  Iniciar Wallpaper Web");
                        }
                        LiveSubtype::Video => {
                            btn.set_label("🎬  Reproduzir Vídeo (MP4)");
                        }
                        LiveSubtype::Scene if caps.has_xray => {
                            btn.set_label("󰍽  Iniciar Cena X-Ray Interativa");
                        }
                        LiveSubtype::Scene if caps.has_mouse => {
                            btn.set_label("󰍽  Iniciar Cena Interativa");
                        }
                        LiveSubtype::Scene if caps.has_audio => {
                            btn.set_label("󰎈  Iniciar Cena Áudio Reativa");
                        }
                        LiveSubtype::Scene => {
                            btn.set_label("󰐌  Iniciar Cena Animada");
                        }
                    }
                }
            }
            WallpaperKind::Static => {
                if item.category == "Wallpaper Animator" {
                    btn.set_label("✨  Aplicar Wallpaper IA");
                } else {
                    btn.set_label("󰸉  Aplicar Wallpaper");
                }
            }
        }
    };
    update_apply_btn_label(&apply_btn, &selected_item.borrow());

    let playlist_btn = Button::with_label("☆  Adicionar à Playlist");
    playlist_btn.add_css_class("hero-btn-random");
    playlist_btn.set_visible(false);

    let tryon_btn = Button::with_label("⏱  Experimentar por 60s");
    tryon_btn.add_css_class("hero-btn-random");
    tryon_btn.set_visible(false);

    let update_live_extra_btns = {
        let cfg_ref = Rc::clone(&live_config);
        move |pl_btn: &Button, try_btn: &Button, item: &WallpaperItem| {
            let is_live = matches!(item.kind, WallpaperKind::Live { .. }) && has_live_support;
            pl_btn.set_visible(is_live);
            try_btn.set_visible(is_live);
            if is_live {
                let path_str = item.path.to_string_lossy();
                let in_playlist = live_playlist_contains(&cfg_ref.borrow(), path_str.as_ref());
                pl_btn.set_label(if in_playlist {
                    "★  Na Playlist (remover)"
                } else {
                    "☆  Adicionar à Playlist"
                });
            }
        }
    };
    update_live_extra_btns(&playlist_btn, &tryon_btn, &selected_item.borrow());

    let pl_cfg = Rc::clone(&live_config);
    let pl_sel = Rc::clone(&selected_item);
    let pl_holder = Rc::downgrade(&playlist_ui_holder);
    playlist_btn.connect_clicked(move |btn| {
        let path = pl_sel.borrow().path.to_string_lossy().into_owned();
        match actions::toggle_live_playlist(&path) {
            Ok(now_in) => {
                *pl_cfg.borrow_mut() = load_live_config();
                btn.set_label(if now_in {
                    "★  Na Playlist (remover)"
                } else {
                    "☆  Adicionar à Playlist"
                });
                if let Some(holder) = pl_holder.upgrade() {
                    if let Some(rebuild) = holder.borrow().as_ref() {
                        rebuild();
                    }
                }
                if is_live_engine_running() {
                    sync_playlist_rotator();
                }
            }
            Err(err) => eprintln!("{err}"),
        }
    });

    let win_try = window.clone();
    let sel_try = Rc::clone(&selected_item);
    tryon_btn.connect_clicked(move |_| {
        let path = sel_try.borrow().path.to_string_lossy().into_owned();
        let args = ["--live-try", path.as_str(), "60"];
        spawn_self_cli(&args);
        win_try.close();
        std::thread::sleep(std::time::Duration::from_millis(60));
        std::process::exit(0);
    });

    let win_apply = window.clone();
    let sel_for_apply = Rc::clone(&selected_item);
    apply_btn.connect_clicked(move |_| {
        let item = sel_for_apply.borrow();
        apply_wallpaper(&item);
        win_apply.close();
        std::thread::sleep(std::time::Duration::from_millis(60));
        std::process::exit(0);
    });

    let random_btn = Button::with_label("󰒝  Sortear Aleatório");
    random_btn.add_css_class("hero-btn-random");

    let all_static_rand = static_wallpapers.clone();
    let win_rand = window.clone();
    random_btn.connect_clicked(move |_| {
        if !all_static_rand.is_empty() {
            use std::time::SystemTime;
            let seed = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(42);
            let idx = (seed as usize) % all_static_rand.len();
            apply_wallpaper(&all_static_rand[idx]);
            win_rand.close();
            std::thread::sleep(std::time::Duration::from_millis(60));
            std::process::exit(0);
        }
    });

    let stop_btn = Button::with_label("⏹  Parar Live Wallpaper");
    stop_btn.add_css_class("hero-btn-stop");
    stop_btn.set_visible(has_live_support);
    let win_stop = window.clone();
    stop_btn.connect_clicked(move |_| {
        stop_live_wallpaper();
        win_stop.close();
        std::process::exit(0);
    });

    let wa_studio_btn = Button::with_label("✨  Criar c/ IA (Wallpaper Animator)");
    wa_studio_btn.add_css_class("hero-btn-random");
    wa_studio_btn.set_visible(is_wallpaper_animator_installed());
    let win_wa = window.clone();
    wa_studio_btn.connect_clicked(move |_| {
        launch_wallpaper_animator_studio();
        win_wa.close();
        std::process::exit(0);
    });

    let ws_actions_box = GtkBox::new(Orientation::Vertical, 10);
    ws_actions_box.set_visible(false);
    let ws_primary_btn = Button::with_label("󰓓  Inscrever-se e Baixar");
    ws_primary_btn.add_css_class("hero-btn-apply");
    let ws_unsub_btn = Button::with_label("✕  Cancelar Inscrição");
    ws_unsub_btn.add_css_class("hero-btn-stop");
    ws_unsub_btn.set_visible(false);
    let ws_open_steam_btn = Button::with_label("󰏌  Abrir Página na Steam");
    ws_open_steam_btn.add_css_class("hero-btn-random");
    ws_actions_box.append(&ws_primary_btn);
    ws_actions_box.append(&ws_unsub_btn);
    ws_actions_box.append(&ws_open_steam_btn);

    let hint_label = Label::new(Some("Atalhos:  [Enter] Aplicar  •  [Esc] Fechar  •  Duplo Clique Aplica"));
    hint_label.add_css_class("hero-hint");
    hint_label.set_halign(gtk4::Align::Center);

    actions_box.append(&apply_btn);
    actions_box.append(&playlist_btn);
    actions_box.append(&tryon_btn);
    actions_box.append(&scene_props_btn);
    actions_box.append(&random_btn);
    actions_box.append(&stop_btn);
    if is_wallpaper_animator_installed() {
        actions_box.append(&wa_studio_btn);
    }
    actions_box.append(&ws_actions_box);
    actions_box.append(&hint_label);

    hero_stage.append(&hero_picture);
    if is_banner_bar {
        let banner_info = GtkBox::new(Orientation::Vertical, 8);
        banner_info.set_hexpand(true);
        banner_info.set_valign(gtk4::Align::Center);
        banner_info.append(&meta_row);
        banner_info.append(&hero_title);
        banner_info.append(&compat_hint_btn);
        actions_box.set_vexpand(false);
        actions_box.set_valign(gtk4::Align::Center);
        actions_box.set_width_request(260);
        hero_stage.append(&banner_info);
        hero_stage.append(&actions_box);
    } else {
        hero_stage.append(&meta_row);
        hero_stage.append(&hero_title);
        hero_stage.append(&compat_hint_btn);
        hero_stage.append(&actions_box);
    }

    // -------------------------------------------------------------------------
    // RIGHT STAGE: Dedicated Tabs (Nossos Wallpapers vs Vídeos vs Settings)
    // -------------------------------------------------------------------------
    let vault_stage = GtkBox::new(Orientation::Vertical, 14);
    vault_stage.add_css_class("vault-stage");
    vault_stage.set_hexpand(true);
    vault_stage.set_vexpand(true);

    // Top Controls Bar (Tabs + Search + Close)
    let top_bar = GtkBox::new(Orientation::Horizontal, 10);
    top_bar.set_valign(gtk4::Align::Center);

    let tabs_box = GtkBox::new(Orientation::Horizontal, 6);
    let tab_static_btn = Button::with_label(if has_live_support {
        "󰸉  Wallpapers"
    } else {
        "󰸉  Coleção"
    });
    tab_static_btn.add_css_class("tab-btn");

    let tab_live_btn = Button::with_label("󰑋  Steam Engine");
    tab_live_btn.add_css_class("tab-btn");

    let tab_workshop_btn = Button::with_label("󰓓  Oficina Steam");
    tab_workshop_btn.add_css_class("tab-btn");

    let tab_settings_btn = Button::with_label("󰒓  Áudio & Motor");
    tab_settings_btn.add_css_class("tab-btn");

    // Exclusive Wallpaper Animator tab (only shown when WA is installed and has items)
    let tab_wa_btn = Button::with_label("✨  IA");
    tab_wa_btn.add_css_class("tab-btn");
    tab_wa_btn.set_visible(has_wa_support);

    if is_live_active {
        tab_live_btn.add_css_class("active");
    } else {
        tab_static_btn.add_css_class("active");
    }

    tabs_box.append(&tab_static_btn);
    if has_live_support {
        tabs_box.append(&tab_live_btn);
    }
    tabs_box.append(&tab_workshop_btn);
    if has_live_support {
        tabs_box.append(&tab_settings_btn);
    }
    if has_wa_support {
        tabs_box.append(&tab_wa_btn);
    }

    let search_entry = SearchEntry::new();
    search_entry.set_placeholder_text(Some("Pesquisar nesta seção..."));
    search_entry.add_css_class("search-field");
    search_entry.set_hexpand(true);

    let count_badge = Label::new(Some(&format!(
        "{} itens",
        if is_live_active { live_wallpapers.len() } else { static_wallpapers.len() }
    )));
    count_badge.add_css_class("category-chip");

    let close_btn = Button::with_label("✕");
    close_btn.add_css_class("vault-close-btn");
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| {
        win_close.close();
        std::process::exit(0);
    });

    top_bar.append(&tabs_box);
    top_bar.append(&search_entry);
    top_bar.append(&count_badge);
    top_bar.append(&close_btn);

    // Shared Card Select Closure
    let hero_img_rc = hero_picture.clone();
    let hero_title_rc = hero_title.clone();
    let cat_badge_rc = category_badge.clone();
    let status_pill_rc = status_pill.clone();
    let apply_btn_rc = apply_btn.clone();
    let playlist_btn_rc = playlist_btn.clone();
    let tryon_btn_rc = tryon_btn.clone();
    let update_live_extra_sel = Rc::new(update_live_extra_btns);
    let scene_props_btn_sel = scene_props_btn.clone();
    let compat_hint_sel = compat_hint_btn.clone();
    let update_scene_controls_rc = Rc::new(update_scene_controls);
    let update_scene_controls_sel = Rc::clone(&update_scene_controls_rc);
    let sel_item_rc = Rc::clone(&selected_item);

    struct CardMeta {
        child: FlowBoxChild,
        container: GtkBox,
        name_lower: String,
        category: String,
        item: WallpaperItem,
        pic: Picture,
        thumb: PathBuf,
    }
    let static_registry = Rc::new(RefCell::new(Vec::<CardMeta>::new()));
    let live_registry = Rc::new(RefCell::new(Vec::<CardMeta>::new()));
    let wa_registry = Rc::new(RefCell::new(Vec::<CardMeta>::new()));

    let static_reg_for_sel = Rc::clone(&static_registry);
    let live_reg_for_sel = Rc::clone(&live_registry);
    let wa_reg_for_sel = Rc::clone(&wa_registry);
    let ws_ctrl_holder: Rc<RefCell<Option<workshop_ui::WorkshopController>>> =
        Rc::new(RefCell::new(None));
    let ws_ctrl_sel = Rc::clone(&ws_ctrl_holder);

    let select_card = Rc::new(move |item: WallpaperItem| {
        if let Some(ws) = ws_ctrl_sel.borrow().as_ref() {
            ws.clear_selection();
        }
        *sel_item_rc.borrow_mut() = item.clone();

        update_hero_image(&hero_img_rc, &item.preview_path);
        hero_title_rc.set_text(&item.name);
        update_meta_labels(&cat_badge_rc, &status_pill_rc, &item);
        update_apply_btn_label(&apply_btn_rc, &item);
        update_live_extra_sel(&playlist_btn_rc, &tryon_btn_rc, &item);
        update_scene_controls_sel(&scene_props_btn_sel, &compat_hint_sel, &item);

        for meta in static_reg_for_sel.borrow().iter() {
            if meta.item.path == item.path {
                meta.container.add_css_class("selected");
            } else {
                meta.container.remove_css_class("selected");
            }
        }

        for meta in live_reg_for_sel.borrow().iter() {
            if meta.item.path == item.path {
                meta.container.add_css_class("selected");
            } else {
                meta.container.remove_css_class("selected");
            }
        }

        for meta in wa_reg_for_sel.borrow().iter() {
            if meta.item.path == item.path {
                meta.container.add_css_class("selected");
            } else {
                meta.container.remove_css_class("selected");
            }
        }
    });

    // -------------------------------------------------------------------------
    // SECTION 1: Nossos Wallpapers Estáticos (Curados)
    // -------------------------------------------------------------------------
    let static_view = GtkBox::new(Orientation::Vertical, 12);
    static_view.set_vexpand(true);
    static_view.set_visible(!is_live_active);

    let static_chips_bar = GtkBox::new(Orientation::Horizontal, 8);
    let static_categories = ["Todos", "Dynamic", "Anime", "Lofi", "Natureza", "City", "Space"];
    let static_active_category = Rc::new(RefCell::new("Todos".to_string()));
    let static_category_buttons = Rc::new(RefCell::new(Vec::<Button>::new()));

    let static_flowbox = FlowBox::new();
    static_flowbox.set_valign(gtk4::Align::Start);
    static_flowbox.set_max_children_per_line(grid_cols);
    static_flowbox.set_min_children_per_line(grid_cols);
    static_flowbox.set_selection_mode(gtk4::SelectionMode::None);
    static_flowbox.set_homogeneous(true);

    for item in &static_wallpapers {
        let card_item = GtkBox::new(Orientation::Vertical, 4);
        card_item.add_css_class("vault-card");
        card_item.set_size_request(THUMB_W + 12, THUMB_H + 34);

        if item.path == selected_item.borrow().path {
            card_item.add_css_class("selected");
        }

        let is_active_now = current_active_path.as_ref() == Some(&item.path);

        let pic = Picture::new();
        pic.set_content_fit(ContentFit::Cover);
        pic.set_can_shrink(true);
        pic.set_size_request(THUMB_W, THUMB_H);
        pic.add_css_class("card-thumb-image");
        card_item.append(&pic);

        let label_row = GtkBox::new(Orientation::Horizontal, 6);
        let name_label = Label::new(Some(&item.name));
        name_label.add_css_class("card-caption");
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.set_hexpand(true);
        name_label.set_halign(gtk4::Align::Start);
        label_row.append(&name_label);

        if is_active_now {
            let badge = Label::new(Some("✓ ATIVO"));
            badge.add_css_class("card-badge-active");
            label_row.append(&badge);
        }
        card_item.append(&label_row);

        let click = GestureClick::new();
        let item_click = item.clone();
        let sel_fn = Rc::clone(&select_card);
        let win_apply_quick = window.clone();
        click.connect_released(move |_, n_press, _, _| {
            sel_fn(item_click.clone());
            if n_press >= 2 {
                apply_wallpaper(&item_click);
                win_apply_quick.close();
                std::thread::sleep(std::time::Duration::from_millis(60));
                std::process::exit(0);
            }
        });
        card_item.add_controller(click);

        let child = FlowBoxChild::new();
        child.set_child(Some(&card_item));
        static_flowbox.append(&child);

        static_registry.borrow_mut().push(CardMeta {
            child,
            container: card_item,
            name_lower: item.name.to_lowercase(),
            category: item.category.clone(),
            item: item.clone(),
            pic: pic.clone(),
            thumb: item.thumbnail_path.clone(),
        });
    }

    let static_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&static_flowbox)
        .vexpand(true)
        .build();

    static_view.append(&static_chips_bar);
    static_view.append(&static_scroll);

    // -------------------------------------------------------------------------
    // SECTION 2: Vídeos & Steam Wallpaper Engine (Separado)
    // -------------------------------------------------------------------------
    let live_view = GtkBox::new(Orientation::Vertical, 12);
    live_view.set_vexpand(true);
    live_view.set_visible(is_live_active);

    let live_chips_bar = GtkBox::new(Orientation::Horizontal, 8);
    let has_any_web = live_wallpapers.iter().any(|w| {
        matches!(
            w.kind,
            WallpaperKind::Live {
                subtype: LiveSubtype::Web,
                ..
            }
        )
    });
    let mut live_categories: Vec<&'static str> = vec![
        "Todos",
        "󰍽 Mouse / Interativo",
        "󰎈 Áudio Reativo",
        "󰐌 Cenas 2D/3D",
        "🎬 Vídeos",
    ];
    if has_any_web {
        live_categories.push("󰖟 Web");
    }
    let live_active_category = Rc::new(RefCell::new("Todos".to_string()));
    let live_category_buttons = Rc::new(RefCell::new(Vec::<Button>::new()));

    let live_flowbox = FlowBox::new();
    live_flowbox.set_valign(gtk4::Align::Start);
    live_flowbox.set_max_children_per_line(3);
    live_flowbox.set_min_children_per_line(3);
    live_flowbox.set_selection_mode(gtk4::SelectionMode::None);
    live_flowbox.set_homogeneous(true);

    let cur_live_canon = current_active_path.as_ref().map(|p| canonical_or_self(p));
    for item in &live_wallpapers {
        let card_item = GtkBox::new(Orientation::Vertical, 4);
        card_item.add_css_class("vault-card");
        card_item.set_size_request(THUMB_W + 12, THUMB_H + 34);

        if item.path == selected_item.borrow().path {
            card_item.add_css_class("selected");
        }

        let is_active_now = cur_live_canon.as_ref() == Some(&canonical_or_self(&item.path));

        let pic = Picture::new();
        pic.set_content_fit(ContentFit::Cover);
        pic.set_can_shrink(true);
        pic.set_size_request(THUMB_W, THUMB_H);
        pic.add_css_class("card-thumb-image");
        card_item.append(&pic);

        let label_row = GtkBox::new(Orientation::Horizontal, 6);
        let name_label = Label::new(Some(&item.name));
        name_label.add_css_class("card-caption");
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.set_hexpand(true);
        name_label.set_halign(gtk4::Align::Start);
        label_row.append(&name_label);

        let type_tag = match &item.kind {
            WallpaperKind::Live {
                subtype: LiveSubtype::Web,
                ..
            } => {
                let lbl = Label::new(Some("󰖟 WEB"));
                lbl.add_css_class("card-badge-web");
                lbl
            }
            WallpaperKind::Live {
                subtype: LiveSubtype::Video,
                ..
            } => {
                let lbl = Label::new(Some("🎬 VÍDEO"));
                lbl.add_css_class("card-badge-video");
                lbl
            }
            WallpaperKind::Live {
                subtype: LiveSubtype::Scene,
                caps,
                ..
            } => {
                if caps.has_xray {
                    let lbl = Label::new(Some("󰍽 X-RAY"));
                    lbl.add_css_class("card-badge-xray");
                    lbl
                } else if caps.has_mouse && caps.has_audio {
                    let lbl = Label::new(Some("󰍽+󰎈 MOUSE"));
                    lbl.add_css_class("card-badge-mouse");
                    lbl
                } else if caps.has_mouse {
                    let lbl = Label::new(Some("󰍽 MOUSE"));
                    lbl.add_css_class("card-badge-mouse");
                    lbl
                } else if caps.has_audio {
                    let lbl = Label::new(Some("󰎈 ÁUDIO"));
                    lbl.add_css_class("card-badge-audio");
                    lbl
                } else {
                    let lbl = Label::new(Some("󰐌 CENA"));
                    lbl.add_css_class("card-badge-scene");
                    lbl
                }
            }
            _ => {
                let lbl = Label::new(Some("󰐌 CENA"));
                lbl.add_css_class("card-badge-scene");
                lbl
            }
        };
        label_row.append(&type_tag);

        if is_active_now {
            let badge = Label::new(Some("✓ LIVE"));
            badge.add_css_class("card-badge-active");
            label_row.append(&badge);
        }
        card_item.append(&label_row);

        let click = GestureClick::new();
        let item_click = item.clone();
        let sel_fn = Rc::clone(&select_card);
        let win_apply_quick = window.clone();
        click.connect_released(move |_, n_press, _, _| {
            sel_fn(item_click.clone());
            if n_press >= 2 {
                apply_wallpaper(&item_click);
                win_apply_quick.close();
                std::thread::sleep(std::time::Duration::from_millis(60));
                std::process::exit(0);
            }
        });
        card_item.add_controller(click);

        let child = FlowBoxChild::new();
        child.set_child(Some(&card_item));
        live_flowbox.append(&child);

        live_registry.borrow_mut().push(CardMeta {
            child,
            container: card_item,
            name_lower: item.name.to_lowercase(),
            category: item.category.clone(),
            item: item.clone(),
            pic: pic.clone(),
            thumb: item.thumbnail_path.clone(),
        });
    }

    let live_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&live_flowbox)
        .vexpand(true)
        .build();

    live_view.append(&live_chips_bar);
    live_view.append(&live_scroll);

    // Search and Filtering across active section
    let active_tab_state = Rc::new(RefCell::new(if is_live_active { "live" } else { "static" }));

    // -------------------------------------------------------------------------
    // SECTION 3: Wallpaper Animator (IA) — Exclusive tab (only if WA installed)
    // -------------------------------------------------------------------------
    let wa_view = GtkBox::new(Orientation::Vertical, 12);
    wa_view.set_vexpand(true);
    wa_view.set_visible(false);

    let wa_flowbox = FlowBox::new();
    wa_flowbox.set_valign(gtk4::Align::Start);
    wa_flowbox.set_max_children_per_line(3);
    wa_flowbox.set_min_children_per_line(3);
    wa_flowbox.set_selection_mode(gtk4::SelectionMode::None);
    wa_flowbox.set_homogeneous(true);

    // Filter chips for WA tab: Todos / Estáticos / Animados
    let wa_chips_bar = GtkBox::new(Orientation::Horizontal, 8);
    let wa_filter_chips = ["Todos", "🖼 Estáticos", "🎬 Animados"];
    let wa_active_filter = Rc::new(RefCell::new("Todos".to_string()));
    let wa_filter_buttons = Rc::new(RefCell::new(Vec::<Button>::new()));

    if has_wa_support {
        for item in &wa_wallpapers {
            let card_item = GtkBox::new(Orientation::Vertical, 4);
            card_item.add_css_class("vault-card");
            card_item.set_size_request(THUMB_W + 12, THUMB_H + 34);

            if item.path == selected_item.borrow().path {
                card_item.add_css_class("selected");
            }

            let is_active_now = current_active_path.as_ref() == Some(&item.path);

            let pic = Picture::new();
            pic.set_content_fit(ContentFit::Cover);
            pic.set_can_shrink(true);
            pic.set_size_request(THUMB_W, THUMB_H);
            pic.add_css_class("card-thumb-image");
            card_item.append(&pic);

            let label_row = GtkBox::new(Orientation::Horizontal, 6);
            let name_label = Label::new(Some(&item.name));
            name_label.add_css_class("card-caption");
            name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_label.set_hexpand(true);
            name_label.set_halign(gtk4::Align::Start);
            label_row.append(&name_label);

            // Badge: animated (has video.mp4) vs static
            let is_wa_animated = matches!(&item.kind, WallpaperKind::Live { engine_type, .. } if engine_type == "WA-Video");
            if is_wa_animated {
                let lbl = Label::new(Some("🎬 ANIMADO"));
                lbl.add_css_class("card-badge-video");
                label_row.append(&lbl);
            } else {
                let lbl = Label::new(Some("✨ IA"));
                lbl.add_css_class("card-badge-scene");
                label_row.append(&lbl);
            }

            if is_active_now {
                let badge = Label::new(Some("✓ ATIVO"));
                badge.add_css_class("card-badge-active");
                label_row.append(&badge);
            }
            card_item.append(&label_row);

            let click = GestureClick::new();
            let item_click = item.clone();
            let sel_fn = Rc::clone(&select_card);
            let win_apply_quick = window.clone();
            click.connect_released(move |_, n_press, _, _| {
                sel_fn(item_click.clone());
                if n_press >= 2 {
                    apply_wallpaper(&item_click);
                    win_apply_quick.close();
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    std::process::exit(0);
                }
            });
            card_item.add_controller(click);

            let child = FlowBoxChild::new();
            child.set_child(Some(&card_item));
            wa_flowbox.append(&child);

            wa_registry.borrow_mut().push(CardMeta {
                child,
                container: card_item,
                name_lower: item.name.to_lowercase(),
                category: item.category.clone(),
                item: item.clone(),
                pic: pic.clone(),
                thumb: item.thumbnail_path.clone(),
            });
        }
    }

    let wa_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&wa_flowbox)
        .vexpand(true)
        .build();

    wa_view.append(&wa_chips_bar);
    wa_view.append(&wa_scroll);

    // Miniaturas sob demanda: o FlowBox realiza os cards de uma vez, e manter
    // todas as texturas 500x281 decodificadas custa ~108 MB privados.
    // compute_point(..., &scroll) já devolve Y relativo à viewport visível
    // (sem somar vadjustment.value()), mantendo carregado só o entorno da tela.
    let wire_lazy_thumbs = |scroll: &ScrolledWindow, registry: Rc<RefCell<Vec<CardMeta>>>| -> Rc<dyn Fn()> {
        let sync: Rc<dyn Fn()> = {
            let scroll = scroll.clone();
            Rc::new(move || {
                if !scroll.is_mapped() {
                    return;
                }
                let viewport = scroll.height() as f64;
                if viewport <= 1.0 {
                    return;
                }
                let margin = viewport * 0.75;
                let low = -margin;
                let high = viewport + margin;
                for meta in registry.borrow().iter() {
                    let Some(point) = meta
                        .child
                        .compute_point(&scroll, &gtk4::graphene::Point::new(0.0, 0.0))
                    else {
                        continue;
                    };
                    let y = point.y() as f64;
                    let mut h = meta.child.height() as f64;
                    if h <= 1.0 {
                        h = (THUMB_H + 34) as f64;
                    }
                    let bottom = y + h;
                    let near = meta.child.is_visible() && bottom >= low && y <= high;
                    let loaded = meta.pic.paintable().is_some();
                    if near && !loaded {
                        let thumb_ready = if matches!(meta.item.kind, WallpaperKind::Static)
                            && meta.item.category != "Wallpaper Animator"
                        {
                            thumbnail_is_fresh(&meta.item.path, &meta.thumb)
                        } else {
                            meta.thumb.exists()
                        };
                        if thumb_ready {
                            if let Ok(pb) = Pixbuf::from_file(&meta.thumb) {
                                #[allow(deprecated)]
                                let tex = gdk::Texture::for_pixbuf(&pb);
                                meta.pic.set_paintable(Some(&tex));
                            } else {
                                meta.pic.set_filename(Some(&meta.thumb));
                            }
                        }
                    } else if !near && loaded {
                        meta.pic.set_paintable(None::<&gdk::Paintable>);
                    }
                }
            })
        };
        {
            let sync = Rc::clone(&sync);
            scroll.vadjustment().connect_value_changed(move |_| sync());
        }
        {
            let sync = Rc::clone(&sync);
            scroll.connect_map(move |_| sync());
        }
        {
            let sync = Rc::clone(&sync);
            glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                sync();
                glib::ControlFlow::Continue
            });
        }
        sync
    };
    let sync_static = wire_lazy_thumbs(&static_scroll, Rc::clone(&static_registry));
    let sync_live = wire_lazy_thumbs(&live_scroll, Rc::clone(&live_registry));
    let sync_wa = wire_lazy_thumbs(&wa_scroll, Rc::clone(&wa_registry));

    let static_reg_filter = Rc::clone(&static_registry);
    let live_reg_filter = Rc::clone(&live_registry);
    let wa_reg_filter = Rc::clone(&wa_registry);
    let search_rc = search_entry.clone();
    let static_cat_rc = Rc::clone(&static_active_category);
    let live_cat_rc = Rc::clone(&live_active_category);
    let wa_filter_rc = Rc::clone(&wa_active_filter);
    let tab_state_filter = Rc::clone(&active_tab_state);

    let count_rc_filter = count_badge.clone();
    let recompute_filter = Rc::new(move || {
        let query = search_rc.text().to_lowercase();
        let tab = *tab_state_filter.borrow();

        if tab == "static" {
            let cat = static_cat_rc.borrow().clone();
            let reg = static_reg_filter.borrow();
            let mut visible = 0usize;
            for meta in reg.iter() {
                let matches_q = query.is_empty() || meta.name_lower.contains(&query);
                let matches_c = cat == "Todos" || meta.category == cat;
                let show = matches_q && matches_c;
                meta.child.set_visible(show);
                if show {
                    visible += 1;
                }
            }
            if visible == reg.len() {
                count_rc_filter.set_text(&format!("{} Wallpapers", reg.len()));
            } else {
                count_rc_filter.set_text(&format!("{visible} / {}", reg.len()));
            }
            drop(reg);
            sync_static();
        } else if tab == "live" {
            let cat = live_cat_rc.borrow().clone();
            let reg = live_reg_filter.borrow();
            let mut visible = 0usize;
            for meta in reg.iter() {
                let matches_q = query.is_empty() || meta.name_lower.contains(&query);
                let matches_c = match (&meta.item.kind, cat.as_str()) {
                    (WallpaperKind::Live { caps, subtype, .. }, "󰍽 Mouse / Interativo") => {
                        caps.has_mouse || *subtype == LiveSubtype::Web
                    }
                    (WallpaperKind::Live { caps, .. }, "󰎈 Áudio Reativo") => caps.has_audio,
                    (
                        WallpaperKind::Live {
                            subtype: LiveSubtype::Scene,
                            ..
                        },
                        "󰐌 Cenas 2D/3D",
                    ) => true,
                    (
                        WallpaperKind::Live {
                            subtype: LiveSubtype::Video,
                            ..
                        },
                        "🎬 Vídeos",
                    ) => true,
                    (
                        WallpaperKind::Live {
                            subtype: LiveSubtype::Web,
                            ..
                        },
                        "󰖟 Web",
                    ) => true,
                    (_, "Todos") => true,
                    _ => false,
                };
                let show = matches_q && matches_c;
                meta.child.set_visible(show);
                if show {
                    visible += 1;
                }
            }
            if visible == reg.len() {
                count_rc_filter.set_text(&format!("{} Vídeos & Cenas", reg.len()));
            } else {
                count_rc_filter.set_text(&format!("{visible} / {} Live", reg.len()));
            }
            drop(reg);
            sync_live();
        } else if tab == "wa" {
            let filter = wa_filter_rc.borrow().clone();
            let reg = wa_reg_filter.borrow();
            let mut visible = 0usize;
            for meta in reg.iter() {
                let matches_q = query.is_empty() || meta.name_lower.contains(&query);
                let matches_f = match filter.as_str() {
                    "🖼 Estáticos" => matches!(meta.item.kind, WallpaperKind::Static),
                    "🎬 Animados" => matches!(meta.item.kind, WallpaperKind::Live { .. }),
                    _ => true,
                };
                let show = matches_q && matches_f;
                meta.child.set_visible(show);
                if show {
                    visible += 1;
                }
            }
            if visible == reg.len() {
                count_rc_filter.set_text(&format!("{} Criações IA", reg.len()));
            } else {
                count_rc_filter.set_text(&format!("{visible} / {} IA", reg.len()));
            }
            drop(reg);
            sync_wa();
        }
    });

    // Wire WA filter chips
    for chip_name in wa_filter_chips {
        let btn = Button::with_label(chip_name);
        btn.add_css_class("category-chip");
        if chip_name == "Todos" {
            btn.add_css_class("active");
        }
        let chip_val = chip_name.to_string();
        let act_filter = Rc::clone(&wa_active_filter);
        let btn_list = Rc::clone(&wa_filter_buttons);
        let recomp = Rc::clone(&recompute_filter);
        btn.connect_clicked(move |clicked_btn| {
            *act_filter.borrow_mut() = chip_val.clone();
            for b in btn_list.borrow().iter() {
                b.remove_css_class("active");
            }
            clicked_btn.add_css_class("active");
            recomp();
        });
        wa_filter_buttons.borrow_mut().push(btn.clone());
        wa_chips_bar.append(&btn);
    }

    let recomp_search = Rc::clone(&recompute_filter);
    search_entry.connect_search_changed(move |_| {
        recomp_search();
    });

    for cat_name in static_categories {
        let btn = Button::with_label(cat_name);
        btn.add_css_class("category-chip");
        if cat_name == "Todos" {
            btn.add_css_class("active");
        }

        let cat_val = cat_name.to_string();
        let act_cat_set = Rc::clone(&static_active_category);
        let btn_list = Rc::clone(&static_category_buttons);
        let recomp_cat = Rc::clone(&recompute_filter);

        btn.connect_clicked(move |clicked_btn| {
            *act_cat_set.borrow_mut() = cat_val.clone();
            for b in btn_list.borrow().iter() {
                b.remove_css_class("active");
            }
            clicked_btn.add_css_class("active");
            recomp_cat();
        });

        static_category_buttons.borrow_mut().push(btn.clone());
        static_chips_bar.append(&btn);
    }

    for cat_name in live_categories {
        let btn = Button::with_label(cat_name);
        btn.add_css_class("category-chip");
        if cat_name == "Todos" {
            btn.add_css_class("active");
        }

        let cat_val = cat_name.to_string();
        let act_cat_set = Rc::clone(&live_active_category);
        let btn_list = Rc::clone(&live_category_buttons);
        let recomp_cat = Rc::clone(&recompute_filter);

        btn.connect_clicked(move |clicked_btn| {
            *act_cat_set.borrow_mut() = cat_val.clone();
            for b in btn_list.borrow().iter() {
                b.remove_css_class("active");
            }
            clicked_btn.add_css_class("active");
            recomp_cat();
        });

        live_category_buttons.borrow_mut().push(btn.clone());
        live_chips_bar.append(&btn);
    }

    // -------------------------------------------------------------------------
    // SECTION 3: Wallpaper Engine Control Center (Settings)
    // -------------------------------------------------------------------------
    let settings_view = GtkBox::new(Orientation::Vertical, 12);
    settings_view.set_vexpand(true);
    settings_view.set_visible(false);

    let settings_content = GtkBox::new(Orientation::Vertical, 10);
    settings_content.set_margin_top(4);
    settings_content.set_margin_bottom(12);
    settings_content.set_margin_start(4);
    settings_content.set_margin_end(8);

    // Audio & Volume Card
    let audio_card = GtkBox::new(Orientation::Vertical, 10);
    audio_card.add_css_class("settings-card");

    let audio_title = Label::new(Some("󰕾  Controle de Áudio & Volume"));
    audio_title.add_css_class("settings-card-title");
    audio_title.set_halign(gtk4::Align::Start);
    audio_card.append(&audio_title);

    let vol_box = GtkBox::new(Orientation::Vertical, 4);
    let vol_header_row = GtkBox::new(Orientation::Horizontal, 8);
    let vol_lbl = Label::new(Some("Volume Principal"));
    vol_lbl.add_css_class("settings-row-label");
    vol_lbl.set_hexpand(true);
    vol_lbl.set_halign(gtk4::Align::Start);

    let vol_val_lbl = Label::new(Some(&format!("{}%", live_config.borrow().volume)));
    vol_val_lbl.add_css_class("hero-category-badge");
    vol_header_row.append(&vol_lbl);
    vol_header_row.append(&vol_val_lbl);

    let vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    vol_scale.set_value(live_config.borrow().volume as f64);
    vol_scale.set_draw_value(false);
    vol_scale.set_hexpand(true);

    let cfg_vol = Rc::clone(&live_config);
    let vol_val_lbl_clone = vol_val_lbl.clone();
    vol_scale.connect_value_changed(move |s| {
        let v = s.value().round() as u32;
        cfg_vol.borrow_mut().volume = v;
        vol_val_lbl_clone.set_text(&format!("{}%", v));
        save_live_config(&cfg_vol.borrow());
        let effective_vol = map_perceptual_volume(v);
        set_live_volume_realtime(effective_vol);
    });

    vol_box.append(&vol_header_row);
    vol_box.append(&vol_scale);
    audio_card.append(&vol_box);

    let mute_row = GtkBox::new(Orientation::Horizontal, 12);
    let mute_texts = GtkBox::new(Orientation::Vertical, 2);
    mute_texts.set_hexpand(true);
    let mute_title = Label::new(Some("Mudo Total (--silent)"));
    mute_title.add_css_class("settings-row-label");
    mute_title.set_halign(gtk4::Align::Start);
    let mute_desc = Label::new(Some("Desativa completamente o som reproduzido pelo wallpaper"));
    mute_desc.add_css_class("settings-row-desc");
    mute_desc.set_halign(gtk4::Align::Start);
    mute_texts.append(&mute_title);
    mute_texts.append(&mute_desc);

    let mute_switch = Switch::new();
    mute_switch.set_active(live_config.borrow().silent);
    mute_switch.set_valign(gtk4::Align::Center);
    let cfg_mute = Rc::clone(&live_config);
    mute_switch.connect_active_notify(move |sw| {
        let active = sw.is_active();
        cfg_mute.borrow_mut().silent = active;
        save_live_config(&cfg_mute.borrow());
        set_live_mute_realtime(active);
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    mute_row.append(&mute_texts);
    mute_row.append(&mute_switch);
    audio_card.append(&mute_row);

    let automute_row = GtkBox::new(Orientation::Horizontal, 12);
    let automute_texts = GtkBox::new(Orientation::Vertical, 2);
    automute_texts.set_hexpand(true);
    let automute_title = Label::new(Some("Auto-Mute Inteligente"));
    automute_title.add_css_class("settings-row-label");
    automute_title.set_halign(gtk4::Align::Start);
    let automute_desc = Label::new(Some("Muta e pausa o vídeo do wallpaper quando outro app (Spotify, Jogos, navegador) tocar áudio"));
    automute_desc.add_css_class("settings-row-desc");
    automute_desc.set_halign(gtk4::Align::Start);
    automute_texts.append(&automute_title);
    automute_texts.append(&automute_desc);

    let automute_switch = Switch::new();
    automute_switch.set_active(live_config.borrow().automute);
    automute_switch.set_valign(gtk4::Align::Center);
    let cfg_automute = Rc::clone(&live_config);
    automute_switch.connect_active_notify(move |sw| {
        cfg_automute.borrow_mut().automute = sw.is_active();
        save_live_config(&cfg_automute.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    automute_row.append(&automute_texts);
    automute_row.append(&automute_switch);
    audio_card.append(&automute_row);

    let autopause_row = GtkBox::new(Orientation::Horizontal, 12);
    let autopause_texts = GtkBox::new(Orientation::Vertical, 2);
    autopause_texts.set_hexpand(true);
    let autopause_title = Label::new(Some("Pausar Vídeo com Auto-Mute"));
    autopause_title.add_css_class("settings-row-label");
    autopause_title.set_halign(gtk4::Align::Start);
    let autopause_desc = Label::new(Some("Congela o vídeo do wallpaper enquanto outro app toca áudio (retoma quando o áudio para)"));
    autopause_desc.add_css_class("settings-row-desc");
    autopause_desc.set_halign(gtk4::Align::Start);
    autopause_texts.append(&autopause_title);
    autopause_texts.append(&autopause_desc);

    let autopause_switch = Switch::new();
    autopause_switch.set_active(live_config.borrow().automute_pause);
    autopause_switch.set_valign(gtk4::Align::Center);
    let cfg_autopause = Rc::clone(&live_config);
    autopause_switch.connect_active_notify(move |sw| {
        // The watcher re-reads livewallpaper.json every tick; no engine restart needed.
        cfg_autopause.borrow_mut().automute_pause = sw.is_active();
        save_live_config(&cfg_autopause.borrow());
    });
    autopause_row.append(&autopause_texts);
    autopause_row.append(&autopause_switch);
    audio_card.append(&autopause_row);

    let audioproc_row = GtkBox::new(Orientation::Horizontal, 12);
    let audioproc_texts = GtkBox::new(Orientation::Vertical, 2);
    audioproc_texts.set_hexpand(true);
    let audioproc_title = Label::new(Some("Processamento Reativo de Áudio"));
    audioproc_title.add_css_class("settings-row-label");
    audioproc_title.set_halign(gtk4::Align::Start);
    let audioproc_desc = Label::new(Some("Equalizadores dinâmicos e reações visuais ao som (cenas Wallpaper Engine)"));
    audioproc_desc.add_css_class("settings-row-desc");
    audioproc_desc.set_halign(gtk4::Align::Start);
    audioproc_texts.append(&audioproc_title);
    audioproc_texts.append(&audioproc_desc);

    let audioproc_switch = Switch::new();
    audioproc_switch.set_active(live_config.borrow().audio_processing);
    audioproc_switch.set_valign(gtk4::Align::Center);
    let cfg_audioproc = Rc::clone(&live_config);
    let ap_uc = Rc::clone(&update_scene_controls_rc);
    let ap_pbtn = scene_props_btn.clone();
    let ap_hbtn = compat_hint_btn.clone();
    let ap_sel = Rc::clone(&selected_item);
    audioproc_switch.connect_active_notify(move |sw| {
        cfg_audioproc.borrow_mut().audio_processing = sw.is_active();
        save_live_config(&cfg_audioproc.borrow());
        ap_uc(&ap_pbtn, &ap_hbtn, &ap_sel.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    audioproc_row.append(&audioproc_texts);
    audioproc_row.append(&audioproc_switch);
    audio_card.append(&audioproc_row);

    // Performance & FPS Card
    let perf_card = GtkBox::new(Orientation::Vertical, 10);
    perf_card.add_css_class("settings-card");

    let perf_title = Label::new(Some("󰓅  Desempenho & Taxa de Atualização"));
    perf_title.add_css_class("settings-card-title");
    perf_title.set_halign(gtk4::Align::Start);
    perf_card.append(&perf_title);

    let fps_box = GtkBox::new(Orientation::Vertical, 6);
    let fps_lbl = Label::new(Some("Limite de Taxa de Quadros (FPS / Hz)"));
    fps_lbl.add_css_class("settings-row-label");
    fps_lbl.set_halign(gtk4::Align::Start);
    let native_hz = detect_primary_refresh_rate();
    let fps_desc_text = match native_hz {
        Some(hz) => format!(
            "Limite de FPS/Hz. Cenas sincronizam com o monitor ({} Hz nativo): use Nativo ou 240 Hz para travar 1:1 sem judder; 120/144 Hz ficam ideais em painéis 120/144/240 Hz. Vídeos usam o framerate nativo (30/60 FPS).",
            hz
        ),
        None => "Limite de FPS/Hz. Cenas 3D/OpenGL sincronizam com o monitor (use Nativo ou 240 Hz para evitar judder); vídeos usam o framerate nativo (30/60 FPS).".to_string(),
    };
    let fps_desc = Label::new(Some(fps_desc_text.as_str()));
    fps_desc.add_css_class("settings-row-desc");
    fps_desc.set_halign(gtk4::Align::Start);
    fps_desc.set_wrap(true);
    fps_desc.set_xalign(0.0);
    fps_box.append(&fps_lbl);
    fps_box.append(&fps_desc);

    let fps_chips_row = GtkBox::new(Orientation::Horizontal, 8);
    let mut fps_options = vec![30u32, 60, 120, 144, 240];
    if let Some(hz) = native_hz {
        if !fps_options.contains(&hz) {
            fps_options.push(hz);
        }
    }
    let current_fps = live_config.borrow().fps;
    if !fps_options.contains(&current_fps) {
        fps_options.push(current_fps);
    }
    fps_options.sort_unstable();
    let fps_buttons = Rc::new(RefCell::new(Vec::<Button>::new()));

    for f in fps_options {
        let is_native = native_hz == Some(f) && !matches!(f, 30 | 60 | 120 | 144 | 240);
        let label = if is_native {
            format!("{} Hz (Nativo)", f)
        } else {
            format!("{} FPS", f)
        };
        let btn = Button::with_label(&label);
        btn.add_css_class("category-chip");
        if f == current_fps {
            btn.add_css_class("active");
        }

        let cfg_fps = Rc::clone(&live_config);
        let btns_clone = Rc::clone(&fps_buttons);
        btn.connect_clicked(move |clicked| {
            cfg_fps.borrow_mut().fps = f;
            for b in btns_clone.borrow().iter() {
                b.remove_css_class("active");
            }
            clicked.add_css_class("active");
            save_live_config(&cfg_fps.borrow());
            if is_live_engine_running() {
                reload_live_wallpaper();
            }
        });

        fps_buttons.borrow_mut().push(btn.clone());
        fps_chips_row.append(&btn);
    }
    fps_box.append(&fps_chips_row);
    perf_card.append(&fps_box);

    let pause_row = GtkBox::new(Orientation::Horizontal, 12);
    let pause_texts = GtkBox::new(Orientation::Vertical, 2);
    pause_texts.set_hexpand(true);
    let pause_title = Label::new(Some("Pausar em Tela Cheia (Super + F / Jogos)"));
    pause_title.add_css_class("settings-row-label");
    pause_title.set_halign(gtk4::Align::Start);
    let pause_desc = Label::new(Some("Suspende vídeo e áudio para 0% de GPU quando um jogo ou janela estiver em tela cheia real"));
    pause_desc.add_css_class("settings-row-desc");
    pause_desc.set_halign(gtk4::Align::Start);
    pause_texts.append(&pause_title);
    pause_texts.append(&pause_desc);

    let pause_switch = Switch::new();
    pause_switch.set_active(live_config.borrow().fullscreen_pause);
    pause_switch.set_valign(gtk4::Align::Center);
    let cfg_pause = Rc::clone(&live_config);
    pause_switch.connect_active_notify(move |sw| {
        cfg_pause.borrow_mut().fullscreen_pause = sw.is_active();
        save_live_config(&cfg_pause.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    pause_row.append(&pause_texts);
    pause_row.append(&pause_switch);
    perf_card.append(&pause_row);

    let max_row = GtkBox::new(Orientation::Horizontal, 12);
    let max_texts = GtkBox::new(Orientation::Vertical, 2);
    max_texts.set_hexpand(true);
    let max_title = Label::new(Some("Pausar com Janela Maximizada"));
    max_title.add_css_class("settings-row-label");
    max_title.set_halign(gtk4::Align::Start);
    let max_desc = Label::new(Some("Congela o wallpaper quando uma janela maximizada (não tela cheia) cobre o desktop"));
    max_desc.add_css_class("settings-row-desc");
    max_desc.set_halign(gtk4::Align::Start);
    max_texts.append(&max_title);
    max_texts.append(&max_desc);

    let max_switch = Switch::new();
    max_switch.set_active(live_config.borrow().maximized_pause);
    max_switch.set_valign(gtk4::Align::Center);
    let cfg_max = Rc::clone(&live_config);
    max_switch.connect_active_notify(move |sw| {
        cfg_max.borrow_mut().maximized_pause = sw.is_active();
        save_live_config(&cfg_max.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    max_row.append(&max_texts);
    max_row.append(&max_switch);
    perf_card.append(&max_row);

    let scale_box = GtkBox::new(Orientation::Vertical, 6);
    let scale_lbl = Label::new(Some("Enquadramento de Imagem (Scaling)"));
    scale_lbl.add_css_class("settings-row-label");
    scale_lbl.set_halign(gtk4::Align::Start);
    scale_box.append(&scale_lbl);

    let scale_chips_row = GtkBox::new(Orientation::Horizontal, 8);
    let scale_options = [("fill", "Preencher (Fill)"), ("fit", "Ajustar (Fit)"), ("stretch", "Esticar (Stretch)")];
    let scale_buttons = Rc::new(RefCell::new(Vec::<Button>::new()));

    for &(s_mode, s_label) in &scale_options {
        let btn = Button::with_label(s_label);
        btn.add_css_class("category-chip");
        if s_mode == live_config.borrow().scaling {
            btn.add_css_class("active");
        }

        let cfg_scale = Rc::clone(&live_config);
        let s_val = s_mode.to_string();
        let s_btns_clone = Rc::clone(&scale_buttons);
        btn.connect_clicked(move |clicked| {
            cfg_scale.borrow_mut().scaling = s_val.clone();
            for b in s_btns_clone.borrow().iter() {
                b.remove_css_class("active");
            }
            clicked.add_css_class("active");
            save_live_config(&cfg_scale.borrow());
            if is_live_engine_running() {
                reload_live_wallpaper();
            }
        });

        scale_buttons.borrow_mut().push(btn.clone());
        scale_chips_row.append(&btn);
    }
    scale_box.append(&scale_chips_row);
    perf_card.append(&scale_box);

    // Effects Card
    let fx_card = GtkBox::new(Orientation::Vertical, 10);
    fx_card.add_css_class("settings-card");

    let fx_title = Label::new(Some("󰍽  Interatividade & Física de Efeitos"));
    fx_title.add_css_class("settings-card-title");
    fx_title.set_halign(gtk4::Align::Start);
    fx_card.append(&fx_title);

    let mouse_row = GtkBox::new(Orientation::Horizontal, 12);
    let mouse_texts = GtkBox::new(Orientation::Vertical, 2);
    mouse_texts.set_hexpand(true);
    let mouse_title = Label::new(Some("Interação com o Cursor do Mouse"));
    mouse_title.add_css_class("settings-row-label");
    mouse_title.set_halign(gtk4::Align::Start);
    let mouse_desc = Label::new(Some("Partículas e objetos reagem ao cursor (cenas interativas 3D/Web)"));
    mouse_desc.add_css_class("settings-row-desc");
    mouse_desc.set_halign(gtk4::Align::Start);
    mouse_texts.append(&mouse_title);
    mouse_texts.append(&mouse_desc);

    let mouse_switch = Switch::new();
    mouse_switch.set_active(live_config.borrow().mouse_interaction);
    mouse_switch.set_valign(gtk4::Align::Center);
    let cfg_mouse = Rc::clone(&live_config);
    let ms_uc = Rc::clone(&update_scene_controls_rc);
    let ms_pbtn = scene_props_btn.clone();
    let ms_hbtn = compat_hint_btn.clone();
    let ms_sel = Rc::clone(&selected_item);
    mouse_switch.connect_active_notify(move |sw| {
        cfg_mouse.borrow_mut().mouse_interaction = sw.is_active();
        save_live_config(&cfg_mouse.borrow());
        ms_uc(&ms_pbtn, &ms_hbtn, &ms_sel.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    mouse_row.append(&mouse_texts);
    mouse_row.append(&mouse_switch);
    fx_card.append(&mouse_row);

    let parallax_row = GtkBox::new(Orientation::Horizontal, 12);
    let parallax_texts = GtkBox::new(Orientation::Vertical, 2);
    parallax_texts.set_hexpand(true);
    let parallax_title = Label::new(Some("Câmera Paralaxe 3D"));
    parallax_title.add_css_class("settings-row-label");
    parallax_title.set_halign(gtk4::Align::Start);
    let parallax_desc = Label::new(Some("Profundidade 3D ao mover o mouse (cenas interativas 3D/Web)"));
    parallax_desc.add_css_class("settings-row-desc");
    parallax_desc.set_halign(gtk4::Align::Start);
    parallax_texts.append(&parallax_title);
    parallax_texts.append(&parallax_desc);

    let parallax_switch = Switch::new();
    parallax_switch.set_active(live_config.borrow().parallax);
    parallax_switch.set_valign(gtk4::Align::Center);
    let cfg_parallax = Rc::clone(&live_config);
    let px_uc = Rc::clone(&update_scene_controls_rc);
    let px_pbtn = scene_props_btn.clone();
    let px_hbtn = compat_hint_btn.clone();
    let px_sel = Rc::clone(&selected_item);
    parallax_switch.connect_active_notify(move |sw| {
        cfg_parallax.borrow_mut().parallax = sw.is_active();
        save_live_config(&cfg_parallax.borrow());
        px_uc(&px_pbtn, &px_hbtn, &px_sel.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    parallax_row.append(&parallax_texts);
    parallax_row.append(&parallax_switch);
    fx_card.append(&parallax_row);

    let part_row = GtkBox::new(Orientation::Horizontal, 12);
    let part_texts = GtkBox::new(Orientation::Vertical, 2);
    part_texts.set_hexpand(true);
    let part_title = Label::new(Some("Renderização de Partículas"));
    part_title.add_css_class("settings-row-label");
    part_title.set_halign(gtk4::Align::Start);
    let part_desc = Label::new(Some("Chuva, neve, brasas e partículas (cenas interativas 3D/Web)"));
    part_desc.add_css_class("settings-row-desc");
    part_desc.set_halign(gtk4::Align::Start);
    part_texts.append(&part_title);
    part_texts.append(&part_desc);

    let part_switch = Switch::new();
    part_switch.set_active(live_config.borrow().particles);
    part_switch.set_valign(gtk4::Align::Center);
    let cfg_part = Rc::clone(&live_config);
    let pt_uc = Rc::clone(&update_scene_controls_rc);
    let pt_pbtn = scene_props_btn.clone();
    let pt_hbtn = compat_hint_btn.clone();
    let pt_sel = Rc::clone(&selected_item);
    part_switch.connect_active_notify(move |sw| {
        cfg_part.borrow_mut().particles = sw.is_active();
        save_live_config(&cfg_part.borrow());
        pt_uc(&pt_pbtn, &pt_hbtn, &pt_sel.borrow());
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });
    part_row.append(&part_texts);
    part_row.append(&part_switch);
    fx_card.append(&part_row);

    // Per-Application Rules Card (evaluated by soberano-wallpaper-watcher-rs)
    let rules_card = GtkBox::new(Orientation::Vertical, 10);
    rules_card.add_css_class("settings-card");

    let rules_title = Label::new(Some("󰒓  Regras por Aplicativo (Hyprland)"));
    rules_title.add_css_class("settings-card-title");
    rules_title.set_halign(gtk4::Align::Start);
    rules_card.append(&rules_title);

    let rules_desc = Label::new(Some("Quando o app estiver em foco: Pausar congela o wallpaper, Manter ativo ignora tela cheia/maximizado, Silenciar só muta o áudio. A classe aceita curinga (*)."));
    rules_desc.add_css_class("settings-row-desc");
    rules_desc.set_halign(gtk4::Align::Start);
    rules_desc.set_wrap(true);
    rules_card.append(&rules_desc);

    let rules_list = GtkBox::new(Orientation::Vertical, 6);
    rules_card.append(&rules_list);

    let add_rule_row = GtkBox::new(Orientation::Horizontal, 8);
    let class_entry = Entry::new();
    class_entry.set_placeholder_text(Some("Classe do app (ex.: discord, firefox)"));
    class_entry.set_hexpand(true);
    let action_dropdown = gtk4::DropDown::from_strings(&["Pausar", "Manter ativo", "Silenciar"]);
    let add_rule_btn = Button::with_label("Adicionar");
    add_rule_btn.add_css_class("category-chip");
    add_rule_row.append(&class_entry);
    add_rule_row.append(&action_dropdown);
    add_rule_row.append(&add_rule_btn);
    rules_card.append(&add_rule_row);

    // The rebuild closure holds a Weak to its own holder slot, so remove buttons
    // can refresh the list without creating an Rc cycle.
    let rebuild_rules_holder: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let rebuild_rules: Rc<dyn Fn()> = {
        let holder_weak = Rc::downgrade(&rebuild_rules_holder);
        let list = rules_list.clone();
        let cfg_for_list = Rc::clone(&live_config);
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let rules = cfg_for_list.borrow().rules.clone();
            if rules.is_empty() {
                let empty = Label::new(Some("Nenhuma regra configurada — tela cheia e maximizado seguem os interruptores acima."));
                empty.add_css_class("settings-row-desc");
                empty.set_halign(gtk4::Align::Start);
                empty.set_wrap(true);
                list.append(&empty);
                return;
            }
            for (idx, rule) in rules.iter().enumerate() {
                let action_label = match rule.action.as_str() {
                    "keep" => "Manter ativo",
                    "mute" => "Silenciar",
                    _ => "Pausar",
                };
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let label = Label::new(Some(&format!("{}  →  {}", rule.class, action_label)));
                label.add_css_class("settings-row-label");
                label.set_hexpand(true);
                label.set_halign(gtk4::Align::Start);
                let remove_btn = Button::with_label("Remover");
                let cfg_rm = Rc::clone(&cfg_for_list);
                let holder_rm = holder_weak.clone();
                remove_btn.connect_clicked(move |_| {
                    {
                        let mut cfg = cfg_rm.borrow_mut();
                        if idx < cfg.rules.len() {
                            cfg.rules.remove(idx);
                        }
                    }
                    save_live_config(&cfg_rm.borrow());
                    if let Some(holder) = holder_rm.upgrade() {
                        if let Some(rebuild) = holder.borrow().as_ref() {
                            rebuild();
                        }
                    }
                    if is_live_engine_running() {
                        reload_live_wallpaper();
                    }
                });
                row.append(&label);
                row.append(&remove_btn);
                list.append(&row);
            }
        })
    };
    *rebuild_rules_holder.borrow_mut() = Some(Rc::clone(&rebuild_rules));
    rebuild_rules();

    let cfg_add = Rc::clone(&live_config);
    let rebuild_add = Rc::clone(&rebuild_rules);
    let entry_add = class_entry.clone();
    let dd_add = action_dropdown.clone();
    add_rule_btn.connect_clicked(move |_| {
        let class = entry_add.text().trim().to_string();
        if class.is_empty() {
            return;
        }
        let action = match dd_add.selected() {
            1 => "keep",
            2 => "mute",
            _ => "pause",
        };
        {
            let mut cfg = cfg_add.borrow_mut();
            if let Some(existing) = cfg
                .rules
                .iter_mut()
                .find(|r| r.class.eq_ignore_ascii_case(&class))
            {
                existing.class = class.clone();
                existing.action = action.to_string();
            } else {
                cfg.rules.push(LiveAppRule {
                    class: class.clone(),
                    action: action.to_string(),
                });
            }
        }
        save_live_config(&cfg_add.borrow());
        entry_add.set_text("");
        rebuild_add();
        if is_live_engine_running() {
            reload_live_wallpaper();
        }
    });

    // Playlist & Rotation Card
    let playlist_card = GtkBox::new(Orientation::Vertical, 10);
    playlist_card.add_css_class("settings-card");

    let pl_title = Label::new(Some("󰐊  Playlist & Rotação Automática"));
    pl_title.add_css_class("settings-card-title");
    pl_title.set_halign(gtk4::Align::Start);
    playlist_card.append(&pl_title);

    let pl_desc = Label::new(Some("Adicione live wallpapers pelo botão \"Adicionar à Playlist\" na galeria. Com rotação ligada, o wallpaper animado troca sozinho (e re-sincroniza o Matugen) no intervalo escolhido."));
    pl_desc.add_css_class("settings-row-desc");
    pl_desc.set_halign(gtk4::Align::Start);
    pl_desc.set_wrap(true);
    playlist_card.append(&pl_desc);

    let rot_lbl = Label::new(Some("Intervalo de Rotação"));
    rot_lbl.add_css_class("settings-row-label");
    rot_lbl.set_halign(gtk4::Align::Start);
    playlist_card.append(&rot_lbl);

    let rot_chips_row = GtkBox::new(Orientation::Horizontal, 8);
    let rot_options = [
        ("Desligado", 0u32),
        ("1 min", 1),
        ("5 min", 5),
        ("15 min", 15),
        ("30 min", 30),
        ("60 min", 60),
    ];
    let rot_buttons = Rc::new(RefCell::new(Vec::<(u32, Button)>::new()));
    let playlist_items_box = GtkBox::new(Orientation::Vertical, 6);

    let rebuild_playlist: Rc<dyn Fn()> = {
        let holder_weak = Rc::downgrade(&playlist_ui_holder);
        let list = playlist_items_box.clone();
        let cfg_for_list = Rc::clone(&live_config);
        let rot_btns = Rc::clone(&rot_buttons);
        let pl_btn_ui = playlist_btn.clone();
        let sel_item_ui = Rc::clone(&selected_item);
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let cfg = cfg_for_list.borrow().clone();
            for (mins, btn) in rot_btns.borrow().iter() {
                if *mins == cfg.rotation_minutes {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }
            let sel_path = sel_item_ui.borrow().path.to_string_lossy().into_owned();
            let in_pl = live_playlist_contains(&cfg, &sel_path);
            pl_btn_ui.set_label(if in_pl {
                "★  Na Playlist (remover)"
            } else {
                "☆  Adicionar à Playlist"
            });

            if cfg.playlist.is_empty() {
                let empty = Label::new(Some("Playlist vazia — selecione um live wallpaper na galeria e clique em \"Adicionar à Playlist\"."));
                empty.add_css_class("settings-row-desc");
                empty.set_halign(gtk4::Align::Start);
                empty.set_wrap(true);
                list.append(&empty);
                return;
            }
            for (idx, raw) in cfg.playlist.iter().enumerate() {
                if raw.trim().is_empty() {
                    continue;
                }
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let name = Path::new(raw)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(raw.as_str())
                    .to_string();
                let texts = GtkBox::new(Orientation::Vertical, 1);
                texts.set_hexpand(true);
                let name_lbl = Label::new(Some(&name));
                name_lbl.add_css_class("settings-row-label");
                name_lbl.set_halign(gtk4::Align::Start);
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                let path_lbl = Label::new(Some(raw));
                path_lbl.add_css_class("settings-row-desc");
                path_lbl.set_halign(gtk4::Align::Start);
                path_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                texts.append(&name_lbl);
                texts.append(&path_lbl);

                let remove_btn = Button::with_label("Remover");
                let cfg_rm = Rc::clone(&cfg_for_list);
                let holder_rm = holder_weak.clone();
                remove_btn.connect_clicked(move |_| {
                    {
                        let mut cfg = cfg_rm.borrow_mut();
                        if idx < cfg.playlist.len() {
                            cfg.playlist.remove(idx);
                        }
                    }
                    save_live_config(&cfg_rm.borrow());
                    if let Some(holder) = holder_rm.upgrade() {
                        if let Some(rebuild) = holder.borrow().as_ref() {
                            rebuild();
                        }
                    }
                    if is_live_engine_running() {
                        sync_playlist_rotator();
                    }
                });
                row.append(&texts);
                row.append(&remove_btn);
                list.append(&row);
            }
        })
    };
    *playlist_ui_holder.borrow_mut() = Some(Rc::clone(&rebuild_playlist));

    for &(rot_label, rot_val) in &rot_options {
        let btn = Button::with_label(rot_label);
        btn.add_css_class("category-chip");
        let cfg_rot = Rc::clone(&live_config);
        let holder_rot = Rc::downgrade(&playlist_ui_holder);
        btn.connect_clicked(move |_| {
            cfg_rot.borrow_mut().rotation_minutes = rot_val;
            save_live_config(&cfg_rot.borrow());
            if let Some(holder) = holder_rot.upgrade() {
                if let Some(rebuild) = holder.borrow().as_ref() {
                    rebuild();
                }
            }
            if is_live_engine_running() {
                sync_playlist_rotator();
            }
        });
        rot_buttons.borrow_mut().push((rot_val, btn.clone()));
        rot_chips_row.append(&btn);
    }
    playlist_card.append(&rot_chips_row);
    playlist_card.append(&playlist_items_box);

    let pl_actions_row = GtkBox::new(Orientation::Horizontal, 8);
    let next_pl_btn = Button::with_label("⏭  Avançar Agora");
    next_pl_btn.add_css_class("category-chip");
    next_pl_btn.connect_clicked(move |_| {
        spawn_self_cli(&["--playlist-next"]);
    });
    pl_actions_row.append(&next_pl_btn);
    playlist_card.append(&pl_actions_row);

    rebuild_playlist();

    // Actions Row
    let actions_row = GtkBox::new(Orientation::Horizontal, 12);
    actions_row.set_margin_top(6);

    let apply_reload_btn = Button::with_label("󰑋  Aplicar Alterações no Wallpaper Ativo");
    apply_reload_btn.add_css_class("hero-btn-apply");
    apply_reload_btn.set_hexpand(true);

    let cfg_save_reload = Rc::clone(&live_config);
    apply_reload_btn.connect_clicked(move |_| {
        save_live_config(&cfg_save_reload.borrow());
        reload_live_wallpaper();
    });

    let stop_engine_btn = Button::with_label("⏹  Parar Engine");
    stop_engine_btn.add_css_class("hero-btn-stop");
    stop_engine_btn.connect_clicked(move |_| {
        stop_live_wallpaper();
    });

    actions_row.append(&apply_reload_btn);
    actions_row.append(&stop_engine_btn);

    settings_content.append(&audio_card);
    settings_content.append(&perf_card);
    settings_content.append(&rules_card);
    settings_content.append(&playlist_card);
    settings_content.append(&fx_card);
    settings_content.append(&actions_row);

    let settings_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&settings_content)
        .vexpand(true)
        .build();

    settings_view.append(&settings_scroll);

    // -------------------------------------------------------------------------
    // SECTION 3B: Per-Wallpaper Scene Properties Inspector (`project.json`)
    // -------------------------------------------------------------------------
    let props_view = GtkBox::new(Orientation::Vertical, 12);
    props_view.set_vexpand(true);
    props_view.set_visible(false);

    let props_content = GtkBox::new(Orientation::Vertical, 10);
    props_content.set_margin_top(4);
    props_content.set_margin_bottom(12);
    props_content.set_margin_start(4);
    props_content.set_margin_end(8);

    let props_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&props_content)
        .vexpand(true)
        .build();
    props_view.append(&props_scroll);

    // Connect Tab Switchers
    let stat_view_rc = static_view.clone();
    let live_view_rc = live_view.clone();
    let set_view_rc = settings_view.clone();
    let props_view_rc = props_view.clone();
    let wa_view_rc = wa_view.clone();
    let tab_stat_rc = tab_static_btn.clone();
    let tab_live_rc = tab_live_btn.clone();
    let tab_ws_rc = tab_workshop_btn.clone();
    let tab_set_rc = tab_settings_btn.clone();
    let tab_wa_rc = tab_wa_btn.clone();
    let search_rc_tab = search_entry.clone();
    let count_rc_tab = count_badge.clone();
    let tab_state_1 = Rc::clone(&active_tab_state);
    let static_len = static_wallpapers.len();
    let live_len = live_wallpapers.len();
    let wa_len = wa_wallpapers.len();

    let ws_ctrl = {
        let s_reg = Rc::clone(&static_registry);
        let l_reg = Rc::clone(&live_registry);
        let w_reg = Rc::clone(&wa_registry);
        let clear_local_highlight: Rc<dyn Fn()> = Rc::new(move || {
            for meta in s_reg.borrow().iter() {
                meta.container.remove_css_class("selected");
            }
            for meta in l_reg.borrow().iter() {
                meta.container.remove_css_class("selected");
            }
            for meta in w_reg.borrow().iter() {
                meta.container.remove_css_class("selected");
            }
        });
        let apply_dir_fn: Rc<dyn Fn(&Path)> = Rc::new(|dir: &Path| {
            apply_live_dir(dir);
        });
        workshop_ui::build_workshop_section(
            workshop_ui::HeroBindings {
                hero_picture: hero_picture.clone(),
                hero_title: hero_title.clone(),
                category_badge: category_badge.clone(),
                status_pill: status_pill.clone(),
                count_badge: count_badge.clone(),
                scene_props_btn: scene_props_btn.clone(),
                compat_hint_btn: compat_hint_btn.clone(),
                apply_btn: apply_btn.clone(),
                random_btn: random_btn.clone(),
                stop_btn: stop_btn.clone(),
                wa_studio_btn: wa_studio_btn.clone(),
                ws_actions_box: ws_actions_box.clone(),
                ws_primary_btn: ws_primary_btn.clone(),
                ws_unsub_btn: ws_unsub_btn.clone(),
                ws_open_steam_btn: ws_open_steam_btn.clone(),
            },
            &window,
            apply_dir_fn,
            clear_local_highlight,
            has_live_support,
            is_wallpaper_animator_installed(),
        )
    };
    *ws_ctrl_holder.borrow_mut() = Some(ws_ctrl.clone());
    let ws_view_rc = ws_ctrl.root_view.clone();
    let ws_ctrl_search = ws_ctrl.clone();
    let tab_state_search = Rc::clone(&active_tab_state);
    search_entry.connect_activate(move |entry| {
        if *tab_state_search.borrow() == "workshop" {
            ws_ctrl_search.trigger_search(entry.text().as_str());
        }
    });
    let ws_ctrl_clear = ws_ctrl.clone();
    let tab_state_clear = Rc::clone(&active_tab_state);
    search_entry.connect_search_changed(move |entry| {
        if *tab_state_clear.borrow() == "workshop" && entry.text().is_empty() {
            ws_ctrl_clear.clear_search_if_active();
        }
    });

    let rebuild_props_view: Rc<dyn Fn(&WallpaperItem)> = {
        let content_box = props_content.clone();
        let back_live_btn = tab_live_btn.clone();
        let props_btn_refresh = scene_props_btn.clone();
        let hint_btn_refresh = compat_hint_btn.clone();
        let update_ctrl = Rc::clone(&update_scene_controls_rc);

        fn build_props_ui(
            content_box: &GtkBox,
            item: &WallpaperItem,
            back_live_btn: &Button,
            props_btn_refresh: &Button,
            hint_btn_refresh: &Button,
            update_ctrl: &Rc<impl Fn(&Button, &Button, &WallpaperItem) + 'static>,
        ) {
            while let Some(child) = content_box.first_child() {
                content_box.remove(&child);
            }

            let meta = load_wallpaper_scene_meta(&item.path);
            let prop_id = wallpaper_prop_id(&item.path);
            let saved = load_wallpaper_prop_overrides(&prop_id);

            let header_card = GtkBox::new(Orientation::Vertical, 10);
            header_card.add_css_class("settings-card");

            let hdr_title = Label::new(Some(&format!("󰒓  Propriedades — {}", item.name)));
            hdr_title.add_css_class("settings-card-title");
            hdr_title.set_halign(gtk4::Align::Start);
            hdr_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            header_card.append(&hdr_title);

            let hdr_desc = Label::new(Some(
                "Personalize sliders, cores, modos e efeitos reais deste wallpaper (project.json). Os ajustes ficam salvos só para esta cena.",
            ));
            hdr_desc.add_css_class("settings-row-desc");
            hdr_desc.set_halign(gtk4::Align::Start);
            hdr_desc.set_wrap(true);
            header_card.append(&hdr_desc);

            let hdr_actions = GtkBox::new(Orientation::Horizontal, 8);
            let back_btn = Button::with_label("←  Voltar à Galeria");
            back_btn.add_css_class("hero-btn-random");
            let back_tab = back_live_btn.clone();
            back_btn.connect_clicked(move |_| {
                back_tab.emit_clicked();
            });

            let reset_btn = Button::with_label("↺  Restaurar Padrões");
            reset_btn.add_css_class("hero-btn-random");
            {
                let pid = prop_id.clone();
                let item_c = item.clone();
                let cb = content_box.clone();
                let bt = back_live_btn.clone();
                let pbr = props_btn_refresh.clone();
                let hbr = hint_btn_refresh.clone();
                let uc = Rc::clone(update_ctrl);
                reset_btn.connect_clicked(move |_| {
                    reset_wallpaper_prop_overrides(&pid);
                    uc(&pbr, &hbr, &item_c);
                    build_props_ui(&cb, &item_c, &bt, &pbr, &hbr, &uc);
                });
            }

            let apply_props_btn = Button::with_label("󰑋  Aplicar Alterações na Cena");
            apply_props_btn.add_css_class("hero-btn-apply");
            apply_props_btn.set_hexpand(true);
            {
                let item_apply = item.clone();
                apply_props_btn.connect_clicked(move |_| {
                    apply_wallpaper(&item_apply);
                });
            }

            hdr_actions.append(&back_btn);
            hdr_actions.append(&reset_btn);
            hdr_actions.append(&apply_props_btn);
            header_card.append(&hdr_actions);
            content_box.append(&header_card);

            if meta.properties.is_empty() {
                let empty_card = GtkBox::new(Orientation::Vertical, 6);
                empty_card.add_css_class("settings-card");
                let empty_lbl = Label::new(Some(
                    "Este wallpaper não declara propriedades editáveis em project.json.",
                ));
                empty_lbl.add_css_class("settings-row-desc");
                empty_lbl.set_halign(gtk4::Align::Start);
                empty_card.append(&empty_lbl);
                content_box.append(&empty_card);
                return;
            }

            let list_card = GtkBox::new(Orientation::Vertical, 10);
            list_card.add_css_class("settings-card");

            for prop in meta.properties {
                match prop.kind {
                    WallpaperPropertyKind::Bool { default } => {
                        let row = GtkBox::new(Orientation::Horizontal, 12);
                        row.add_css_class("prop-divider");
                        let lbl = Label::new(Some(&prop.label));
                        lbl.add_css_class("settings-row-label");
                        lbl.set_halign(gtk4::Align::Start);
                        lbl.set_hexpand(true);
                        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                        let current = saved
                            .get(&prop.key)
                            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                            .unwrap_or(default);
                        let sw = Switch::new();
                        sw.set_active(current);
                        sw.set_valign(gtk4::Align::Center);

                        let pid = prop_id.clone();
                        let key = prop.key.clone();
                        let item_c = item.clone();
                        let pbr = props_btn_refresh.clone();
                        let hbr = hint_btn_refresh.clone();
                        let uc = Rc::clone(update_ctrl);
                        sw.connect_active_notify(move |s| {
                            let active = s.is_active();
                            if active == default {
                                save_wallpaper_prop_override(&pid, &key, None);
                            } else {
                                save_wallpaper_prop_override(
                                    &pid,
                                    &key,
                                    Some(if active { "1" } else { "0" }),
                                );
                            }
                            uc(&pbr, &hbr, &item_c);
                        });

                        row.append(&lbl);
                        row.append(&sw);
                        list_card.append(&row);
                    }
                    WallpaperPropertyKind::Slider {
                        default,
                        min,
                        max,
                        step,
                        fraction,
                    } => {
                        let row = GtkBox::new(Orientation::Vertical, 4);
                        row.add_css_class("prop-divider");

                        let top = GtkBox::new(Orientation::Horizontal, 8);
                        let lbl = Label::new(Some(&prop.label));
                        lbl.add_css_class("settings-row-label");
                        lbl.set_halign(gtk4::Align::Start);
                        lbl.set_hexpand(true);
                        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                        let current = saved
                            .get(&prop.key)
                            .and_then(|v| v.parse::<f64>().ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(default)
                            .clamp(min, max);
                        let val_lbl = Label::new(Some(&format_slider_value(current, fraction)));
                        val_lbl.add_css_class("hero-category-badge");
                        top.append(&lbl);
                        top.append(&val_lbl);

                        let scale = Scale::with_range(Orientation::Horizontal, min, max, step);
                        scale.set_value(current);
                        scale.set_draw_value(false);
                        scale.set_hexpand(true);

                        let pid = prop_id.clone();
                        let key = prop.key.clone();
                        let item_c = item.clone();
                        let pbr = props_btn_refresh.clone();
                        let hbr = hint_btn_refresh.clone();
                        let uc = Rc::clone(update_ctrl);
                        let vl = val_lbl.clone();
                        scale.connect_value_changed(move |sc| {
                            let v = sc.value();
                            let formatted = format_slider_value(v, fraction);
                            vl.set_text(&formatted);
                            if (v - default).abs() < 1e-4 {
                                save_wallpaper_prop_override(&pid, &key, None);
                            } else {
                                save_wallpaper_prop_override(&pid, &key, Some(&formatted));
                            }
                            uc(&pbr, &hbr, &item_c);
                        });

                        row.append(&top);
                        row.append(&scale);
                        list_card.append(&row);
                    }
                    WallpaperPropertyKind::Combo { default, options } => {
                        let row = GtkBox::new(Orientation::Vertical, 6);
                        row.add_css_class("prop-divider");

                        let lbl = Label::new(Some(&prop.label));
                        lbl.add_css_class("settings-row-label");
                        lbl.set_halign(gtk4::Align::Start);
                        row.append(&lbl);

                        let current = saved
                            .get(&prop.key)
                            .cloned()
                            .unwrap_or_else(|| default.clone());
                        let chips_flow = FlowBox::new();
                        chips_flow.set_selection_mode(gtk4::SelectionMode::None);
                        chips_flow.set_max_children_per_line(6);
                        chips_flow.set_row_spacing(6);
                        chips_flow.set_column_spacing(6);

                        let group_btns = Rc::new(RefCell::new(Vec::<Button>::new()));
                        for opt in options {
                            let btn = Button::with_label(&opt.label);
                            btn.add_css_class("category-chip");
                            if opt.value == current {
                                btn.add_css_class("active");
                            }
                            let pid = prop_id.clone();
                            let key = prop.key.clone();
                            let val = opt.value.clone();
                            let def_val = default.clone();
                            let btns = Rc::clone(&group_btns);
                            let item_c = item.clone();
                            let pbr = props_btn_refresh.clone();
                            let hbr = hint_btn_refresh.clone();
                            let uc = Rc::clone(update_ctrl);
                            btn.connect_clicked(move |clicked| {
                                for b in btns.borrow().iter() {
                                    b.remove_css_class("active");
                                }
                                clicked.add_css_class("active");
                                if val == def_val {
                                    save_wallpaper_prop_override(&pid, &key, None);
                                } else {
                                    save_wallpaper_prop_override(&pid, &key, Some(&val));
                                }
                                uc(&pbr, &hbr, &item_c);
                            });
                            group_btns.borrow_mut().push(btn.clone());
                            chips_flow.insert(&btn, -1);
                        }
                        row.append(&chips_flow);
                        list_card.append(&row);
                    }
                    WallpaperPropertyKind::Color { default } => {
                        let row = GtkBox::new(Orientation::Horizontal, 12);
                        row.add_css_class("prop-divider");

                        let lbl = Label::new(Some(&prop.label));
                        lbl.add_css_class("settings-row-label");
                        lbl.set_halign(gtk4::Align::Start);
                        lbl.set_hexpand(true);
                        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                        let current_str = saved
                            .get(&prop.key)
                            .cloned()
                            .unwrap_or_else(|| default.clone());
                        let (r, g, b) = parse_rgb_string(&current_str);
                        let hex_lbl = Label::new(Some(&format!(
                            "#{:02X}{:02X}{:02X}",
                            (r * 255.0).round() as u8,
                            (g * 255.0).round() as u8,
                            (b * 255.0).round() as u8
                        )));
                        hex_lbl.add_css_class("hero-category-badge");

                        let dialog = ColorDialog::new();
                        dialog.set_with_alpha(false);
                        let color_btn = ColorDialogButton::new(Some(dialog));
                        color_btn.set_rgba(&gdk::RGBA::new(r, g, b, 1.0));
                        color_btn.set_valign(gtk4::Align::Center);

                        let pid = prop_id.clone();
                        let key = prop.key.clone();
                        let def_str = default.clone();
                        let hl = hex_lbl.clone();
                        let item_c = item.clone();
                        let pbr = props_btn_refresh.clone();
                        let hbr = hint_btn_refresh.clone();
                        let uc = Rc::clone(update_ctrl);
                        color_btn.connect_rgba_notify(move |cb| {
                            let rgba = cb.rgba();
                            let formatted = format_rgb_string(rgba.red(), rgba.green(), rgba.blue());
                            hl.set_text(&format!(
                                "#{:02X}{:02X}{:02X}",
                                (rgba.red().clamp(0.0, 1.0) * 255.0).round() as u8,
                                (rgba.green().clamp(0.0, 1.0) * 255.0).round() as u8,
                                (rgba.blue().clamp(0.0, 1.0) * 255.0).round() as u8
                            ));
                            if formatted == def_str {
                                save_wallpaper_prop_override(&pid, &key, None);
                            } else {
                                save_wallpaper_prop_override(&pid, &key, Some(&formatted));
                            }
                            uc(&pbr, &hbr, &item_c);
                        });

                        row.append(&lbl);
                        row.append(&hex_lbl);
                        row.append(&color_btn);
                        list_card.append(&row);
                    }
                }
            }

            content_box.append(&list_card);
        }

        Rc::new(move |item: &WallpaperItem| {
            build_props_ui(
                &content_box,
                item,
                &back_live_btn,
                &props_btn_refresh,
                &hint_btn_refresh,
                &update_ctrl,
            );
        })
    };

    // Clicking "Propriedades da Cena" opens the Scene Properties inspector for selected_item
    {
        let stat_v = stat_view_rc.clone();
        let live_v = live_view_rc.clone();
        let set_v = set_view_rc.clone();
        let props_v = props_view_rc.clone();
        let wa_v = wa_view_rc.clone();
        let ws_v = ws_view_rc.clone();
        let t_stat = tab_stat_rc.clone();
        let t_live = tab_live_rc.clone();
        let t_ws = tab_ws_rc.clone();
        let t_set = tab_set_rc.clone();
        let t_wa = tab_wa_rc.clone();
        let search_p = search_rc_tab.clone();
        let count_p = count_rc_tab.clone();
        let tab_state_p = Rc::clone(&tab_state_1);
        let sel_p = Rc::clone(&selected_item);
        let rebuild_p = Rc::clone(&rebuild_props_view);
        let ws_rel_p = ws_ctrl.clone();
        scene_props_btn.connect_clicked(move |_| {
            ws_rel_p.release_textures();
            let item = sel_p.borrow().clone();
            rebuild_p(&item);
            *tab_state_p.borrow_mut() = "props";
            t_stat.remove_css_class("active");
            t_live.remove_css_class("active");
            t_ws.remove_css_class("active");
            t_set.remove_css_class("active");
            t_wa.remove_css_class("active");

            stat_v.set_visible(false);
            live_v.set_visible(false);
            ws_v.set_visible(false);
            set_v.set_visible(false);
            wa_v.set_visible(false);
            props_v.set_visible(true);

            search_p.set_visible(false);
            count_p.set_visible(false);
        });
    }

    // Clicking the compatibility hint jumps straight to "Configurar Áudio & Motor"
    {
        let settings_tab_jump = tab_settings_btn.clone();
        compat_hint_btn.connect_clicked(move |_| {
            settings_tab_jump.emit_clicked();
        });
    }

    // Tab 1: Nossos Wallpapers
    let stat_view_c1 = stat_view_rc.clone();
    let live_view_c1 = live_view_rc.clone();
    let ws_view_c1 = ws_view_rc.clone();
    let set_view_c1 = set_view_rc.clone();
    let props_view_c1 = props_view_rc.clone();
    let wa_view_c1 = wa_view_rc.clone();
    let t_stat_c1 = tab_stat_rc.clone();
    let t_live_c1 = tab_live_rc.clone();
    let t_ws_c1 = tab_ws_rc.clone();
    let t_set_c1 = tab_set_rc.clone();
    let t_wa_c1 = tab_wa_rc.clone();
    let search_c1 = search_rc_tab.clone();
    let count_c1 = count_rc_tab.clone();
    let tab_state_c1 = Rc::clone(&tab_state_1);
    let recomp_t1 = Rc::clone(&recompute_filter);
    let sel_fn_t1 = Rc::clone(&select_card);
    let sel_item_t1 = Rc::clone(&selected_item);
    let ws_rel_t1 = ws_ctrl.clone();
    tab_static_btn.connect_clicked(move |_| {
        ws_rel_t1.release_textures();
        *tab_state_c1.borrow_mut() = "static";
        t_stat_c1.add_css_class("active");
        t_live_c1.remove_css_class("active");
        t_ws_c1.remove_css_class("active");
        t_set_c1.remove_css_class("active");
        t_wa_c1.remove_css_class("active");

        stat_view_c1.set_visible(true);
        live_view_c1.set_visible(false);
        ws_view_c1.set_visible(false);
        set_view_c1.set_visible(false);
        props_view_c1.set_visible(false);
        wa_view_c1.set_visible(false);

        search_c1.set_placeholder_text(Some("Pesquisar nesta seção..."));
        search_c1.set_visible(true);
        count_c1.set_visible(true);
        count_c1.set_text(&format!("{} Wallpapers", static_len));
        let cur = sel_item_t1.borrow().clone();
        sel_fn_t1(cur);
        recomp_t1();
    });

    // Tab 2: Vídeos & Steam Engine
    let stat_view_c2 = stat_view_rc.clone();
    let live_view_c2 = live_view_rc.clone();
    let ws_view_c2 = ws_view_rc.clone();
    let set_view_c2 = set_view_rc.clone();
    let props_view_c2 = props_view_rc.clone();
    let wa_view_c2 = wa_view_rc.clone();
    let t_stat_c2 = tab_stat_rc.clone();
    let t_live_c2 = tab_live_rc.clone();
    let t_ws_c2 = tab_ws_rc.clone();
    let t_set_c2 = tab_set_rc.clone();
    let t_wa_c2 = tab_wa_rc.clone();
    let search_c2 = search_rc_tab.clone();
    let count_c2 = count_rc_tab.clone();
    let tab_state_c2 = Rc::clone(&tab_state_1);
    let recomp_t2 = Rc::clone(&recompute_filter);
    let sel_fn_t2 = Rc::clone(&select_card);
    let sel_item_t2 = Rc::clone(&selected_item);
    let ws_rel_t2 = ws_ctrl.clone();
    tab_live_btn.connect_clicked(move |_| {
        ws_rel_t2.release_textures();
        *tab_state_c2.borrow_mut() = "live";
        t_live_c2.add_css_class("active");
        t_stat_c2.remove_css_class("active");
        t_ws_c2.remove_css_class("active");
        t_set_c2.remove_css_class("active");
        t_wa_c2.remove_css_class("active");

        stat_view_c2.set_visible(false);
        live_view_c2.set_visible(true);
        ws_view_c2.set_visible(false);
        set_view_c2.set_visible(false);
        props_view_c2.set_visible(false);
        wa_view_c2.set_visible(false);

        search_c2.set_placeholder_text(Some("Pesquisar nesta seção..."));
        search_c2.set_visible(true);
        count_c2.set_visible(true);
        count_c2.set_text(&format!("{} Vídeos & Cenas", live_len));
        let cur = sel_item_t2.borrow().clone();
        sel_fn_t2(cur);
        recomp_t2();
    });

    // Tab 2B: Oficina Steam (AppID 431960 + QR Auth)
    {
        let stat_view_cw = stat_view_rc.clone();
        let live_view_cw = live_view_rc.clone();
        let ws_view_cw = ws_view_rc.clone();
        let set_view_cw = set_view_rc.clone();
        let props_view_cw = props_view_rc.clone();
        let wa_view_cw = wa_view_rc.clone();
        let t_stat_cw = tab_stat_rc.clone();
        let t_live_cw = tab_live_rc.clone();
        let t_ws_cw = tab_ws_rc.clone();
        let t_set_cw = tab_set_rc.clone();
        let t_wa_cw = tab_wa_rc.clone();
        let search_cw = search_rc_tab.clone();
        let count_cw = count_rc_tab.clone();
        let tab_state_cw = Rc::clone(&tab_state_1);
        let ws_ctrl_cw = ws_ctrl.clone();
        tab_workshop_btn.connect_clicked(move |_| {
            *tab_state_cw.borrow_mut() = "workshop";
            t_ws_cw.add_css_class("active");
            t_stat_cw.remove_css_class("active");
            t_live_cw.remove_css_class("active");
            t_set_cw.remove_css_class("active");
            t_wa_cw.remove_css_class("active");

            stat_view_cw.set_visible(false);
            live_view_cw.set_visible(false);
            ws_view_cw.set_visible(true);
            set_view_cw.set_visible(false);
            props_view_cw.set_visible(false);
            wa_view_cw.set_visible(false);

            search_cw.set_placeholder_text(Some("Pesquisar Oficina ou colar URL / ID e Enter..."));
            search_cw.set_visible(true);
            count_cw.set_visible(true);
            ws_ctrl_cw.sync_count_badge();
            ws_ctrl_cw.ensure_loaded();
        });
    }

    // Tab 3: Configurar Áudio & Motor
    let stat_view_c3 = stat_view_rc.clone();
    let live_view_c3 = live_view_rc.clone();
    let ws_view_c3 = ws_view_rc.clone();
    let set_view_c3 = set_view_rc.clone();
    let props_view_c3 = props_view_rc.clone();
    let wa_view_c3 = wa_view_rc.clone();
    let t_stat_c3 = tab_stat_rc.clone();
    let t_live_c3 = tab_live_rc.clone();
    let t_ws_c3 = tab_ws_rc.clone();
    let t_set_c3 = tab_set_rc.clone();
    let t_wa_c3 = tab_wa_rc.clone();
    let search_c3 = search_rc_tab.clone();
    let count_c3 = count_rc_tab.clone();
    let tab_state_c3 = Rc::clone(&tab_state_1);
    let sel_fn_t3 = Rc::clone(&select_card);
    let sel_item_t3 = Rc::clone(&selected_item);
    let ws_rel_t3 = ws_ctrl.clone();
    tab_settings_btn.connect_clicked(move |_| {
        ws_rel_t3.release_textures();
        *tab_state_c3.borrow_mut() = "settings";
        t_set_c3.add_css_class("active");
        t_stat_c3.remove_css_class("active");
        t_live_c3.remove_css_class("active");
        t_ws_c3.remove_css_class("active");
        t_wa_c3.remove_css_class("active");

        stat_view_c3.set_visible(false);
        live_view_c3.set_visible(false);
        ws_view_c3.set_visible(false);
        set_view_c3.set_visible(true);
        props_view_c3.set_visible(false);
        wa_view_c3.set_visible(false);

        search_c3.set_visible(false);
        count_c3.set_visible(false);
        let cur = sel_item_t3.borrow().clone();
        sel_fn_t3(cur);
    });

    // Tab 4: Wallpaper Animator (IA) — exclusive
    if has_wa_support {
        let stat_view_c4 = stat_view_rc.clone();
        let live_view_c4 = live_view_rc.clone();
        let ws_view_c4 = ws_view_rc.clone();
        let set_view_c4 = set_view_rc.clone();
        let props_view_c4 = props_view_rc.clone();
        let wa_view_c4 = wa_view_rc.clone();
        let t_stat_c4 = tab_stat_rc.clone();
        let t_live_c4 = tab_live_rc.clone();
        let t_ws_c4 = tab_ws_rc.clone();
        let t_set_c4 = tab_set_rc.clone();
        let t_wa_c4 = tab_wa_rc.clone();
        let search_c4 = search_rc_tab.clone();
        let count_c4 = count_rc_tab.clone();
        let tab_state_c4 = Rc::clone(&tab_state_1);
        let recomp_t4 = Rc::clone(&recompute_filter);
        let sel_fn_t4 = Rc::clone(&select_card);
        let sel_item_t4 = Rc::clone(&selected_item);
        let ws_rel_t4 = ws_ctrl.clone();
        tab_wa_btn.connect_clicked(move |_| {
            ws_rel_t4.release_textures();
            *tab_state_c4.borrow_mut() = "wa";
            t_wa_c4.add_css_class("active");
            t_stat_c4.remove_css_class("active");
            t_live_c4.remove_css_class("active");
            t_ws_c4.remove_css_class("active");
            t_set_c4.remove_css_class("active");

            stat_view_c4.set_visible(false);
            live_view_c4.set_visible(false);
            ws_view_c4.set_visible(false);
            set_view_c4.set_visible(false);
            props_view_c4.set_visible(false);
            wa_view_c4.set_visible(true);

            search_c4.set_placeholder_text(Some("Pesquisar nesta seção..."));
            search_c4.set_visible(true);
            count_c4.set_visible(true);
            count_c4.set_text(&format!("{} Criações IA", wa_len));
            let cur = sel_item_t4.borrow().clone();
            sel_fn_t4(cur);
            recomp_t4();
        });
    }

    vault_stage.append(&top_bar);
    vault_stage.append(&static_view);
    if has_live_support {
        vault_stage.append(&live_view);
        vault_stage.append(&settings_view);
        vault_stage.append(&props_view);
    }
    vault_stage.append(&ws_ctrl.root_view);
    if has_wa_support {
        vault_stage.append(&wa_view);
    }

    if matches!(wp_layout.as_str(), "mirrored" | "strip") {
        studio_deck.append(&vault_stage);
        studio_deck.append(&hero_stage);
    } else {
        studio_deck.append(&hero_stage);
        studio_deck.append(&vault_stage);
    }
    root_box.append(&studio_deck);

    // Click outside deck closes window
    let bg_click = GestureClick::new();
    let win_bg = window.clone();
    let deck_w_f = deck_w as f64;
    let deck_h_f = deck_h as f64;
    bg_click.connect_released(move |gesture, _, x, y| {
        if let Some(widget) = gesture.widget() {
            let width = widget.width() as f64;
            let height = widget.height() as f64;
            let deck_w = deck_w_f;
            let deck_h = deck_h_f;
            let min_x = (width - deck_w) / 2.0;
            let max_x = min_x + deck_w;
            let min_y = (height - deck_h) / 2.0;
            let max_y = min_y + deck_h;

            if x < min_x || x > max_x || y < min_y || y > max_y {
                win_bg.close();
                std::process::exit(0);
            }
        }
    });
    window.add_controller(bg_click);

    // Global Key Controller
    let key_controller = EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let win_key = window.clone();
    let sel_for_key = Rc::clone(&selected_item);
    let tab_state_key = Rc::clone(&active_tab_state);
    let search_key = search_entry.clone();
    let ws_btn_key = ws_primary_btn.clone();
    let ws_box_key = ws_actions_box.clone();

    key_controller.connect_key_pressed(move |_, keyval, _, _| {
        if keyval == gdk::Key::Escape {
            win_key.close();
            std::process::exit(0);
        } else if keyval == gdk::Key::Return || keyval == gdk::Key::KP_Enter {
            if *tab_state_key.borrow() == "workshop" {
                if search_key.has_focus() {
                    return glib::Propagation::Proceed;
                }
                if ws_box_key.is_visible() {
                    ws_btn_key.emit_clicked();
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            let item = sel_for_key.borrow();
            apply_wallpaper(&item);
            win_key.close();
            std::thread::sleep(std::time::Duration::from_millis(60));
            std::process::exit(0);
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(key_controller);

    window.set_child(Some(&root_box));
    if OPEN_WORKSHOP_TAB.load(Ordering::Relaxed) {
        tab_workshop_btn.emit_clicked();
    }
    window.present();
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--refresh-cache") {
        let items = scan_wallpapers_with_options(true);
        println!("Refreshed wallpaper manifest ({} items).", items.len());
        return glib::ExitCode::SUCCESS;
    }

    if let Some(code) = actions::try_handle_cli(&args) {
        return glib::ExitCode::from(code as u8);
    }

    if args.iter().any(|a| a == "--workshop") {
        OPEN_WORKSHOP_TAB.store(true, Ordering::Relaxed);
    }

    soberano_theme_style::init_fast_gtk_env();
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run_with_args(&["wallpaper-picker-rs"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "soberano-wp-test-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn signature_invalidates_when_workshop_item_added() {
        let root = unique_temp_dir("workshop");
        let wall_dir = root.join("wallpapers");
        let ws_dir = root.join("workshop_431960");
        let wa_dir = root.join("wa");
        fs::create_dir_all(&wall_dir).unwrap();
        fs::create_dir_all(&ws_dir).unwrap();
        fs::write(wall_dir.join("Mountain.webp"), b"fake").unwrap();

        let s1 = compute_wallpaper_signature(&wall_dir, std::slice::from_ref(&ws_dir), &[], &wa_dir, true, false);
        let s1_repeat = compute_wallpaper_signature(&wall_dir, std::slice::from_ref(&ws_dir), &[], &wa_dir, true, false);
        assert_eq!(s1, s1_repeat, "unchanged dirs must keep identical signature");

        // Simulate Steam downloading a new Workshop item after initial cache
        fs::create_dir_all(ws_dir.join("3410266156")).unwrap();
        let s2 = compute_wallpaper_signature(&wall_dir, std::slice::from_ref(&ws_dir), &[], &wa_dir, true, false);
        assert_ne!(s1, s2, "new Steam Workshop item must invalidate manifest signature");

        // Simulate engine toggling off -> on
        let s_no_engine = compute_wallpaper_signature(&wall_dir, &[], &[], &wa_dir, false, false);
        assert_ne!(s_no_engine, s1, "installing linux-wallpaperengine must invalidate signature");

        // Simulate manually dropping a new static wallpaper
        fs::write(wall_dir.join("Custom.webp"), b"new").unwrap();
        let s3 = compute_wallpaper_signature(&wall_dir, std::slice::from_ref(&ws_dir), &[], &wa_dir, true, false);
        assert_ne!(s2, s3, "adding a static wallpaper must invalidate signature");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn thumbnail_freshness_invalidates_when_source_wallpaper_changes() {
        let root = unique_temp_dir("thumb-mtime");
        let orig = root.join("Theme-light.webp");
        let thumb = root.join("cached.jpg");
        fs::write(&orig, vec![0u8; 2048]).unwrap();
        assert!(!thumbnail_is_fresh(&orig, &thumb), "missing thumb must not be fresh");

        // Tiny/corrupt thumb must not be considered fresh
        fs::write(&thumb, b"tiny").unwrap();
        assert!(!thumbnail_is_fresh(&orig, &thumb), "tiny thumb must not be fresh");

        // Fresh thumb written after source
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&thumb, vec![1u8; 2048]).unwrap();
        assert!(thumbnail_is_fresh(&orig, &thumb), "newer valid thumb must be fresh");

        // Overwriting source wallpaper later must invalidate cached thumb
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&orig, vec![2u8; 2048]).unwrap();
        assert!(
            !thumbnail_is_fresh(&orig, &thumb),
            "replacing source wallpaper must invalidate stale cached thumbnail"
        );

        let _ = fs::remove_dir_all(&root);
    }
}
