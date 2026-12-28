//! Native Rust Static & Live Wallpaper Engine.
//!
//! Consolidates `scripts/WallpaperSelect.sh` and `scripts/soberano-livewallpaper.sh`
//! into a single zero-shell, zero-jq, zero-awk execution backend shared between
//! CLI subcommands and the GTK4 Wallpaper Studio UI.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;
const SIGCONT: i32 = 18;
const LOCK_EX: i32 = 2;
const PLAYLIST_ROTATE_UNIT: &str = "soberano-playlist-rotate";

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn flock(fd: i32, operation: i32) -> i32;
}

/// Per-application rule evaluated by `soberano-wallpaper-watcher-rs` against
/// the focused Hyprland window class. `class` accepts `*` / `?` wildcards,
/// case-insensitively; `action` is `pause`, `keep` or `mute`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LiveAppRule {
    #[serde(default)]
    pub class: String,
    #[serde(default = "default_rule_action")]
    pub action: String,
}

fn default_rule_action() -> String {
    "pause".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LiveWallpaperConfig {
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_volume")]
    pub volume: u32,
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub automute: bool,
    /// Pause the live video (not just mute audio) while another app plays audio.
    #[serde(default = "default_true")]
    pub automute_pause: bool,
    #[serde(default = "default_true")]
    pub audio_processing: bool,
    #[serde(default = "default_true")]
    pub fullscreen_pause: bool,
    #[serde(default = "default_true")]
    pub maximized_pause: bool,
    #[serde(default = "default_scaling")]
    pub scaling: String,
    #[serde(default = "default_true")]
    pub mouse_interaction: bool,
    #[serde(default = "default_true")]
    pub parallax: bool,
    #[serde(default = "default_true")]
    pub particles: bool,
    #[serde(default)]
    pub rules: Vec<LiveAppRule>,
    /// Automatic live-wallpaper rotation interval in minutes; 0 disables it.
    #[serde(default)]
    pub rotation_minutes: u32,
    /// Live wallpaper targets (canonical paths) rotated by the playlist worker.
    #[serde(default)]
    pub playlist: Vec<String>,
}

fn default_fps() -> u32 {
    144
}
fn default_volume() -> u32 {
    50
}
fn default_true() -> bool {
    true
}
fn default_scaling() -> String {
    "fill".to_string()
}

impl Default for LiveWallpaperConfig {
    fn default() -> Self {
        Self {
            fps: 144,
            volume: 50,
            silent: false,
            automute: false,
            automute_pause: true,
            audio_processing: true,
            fullscreen_pause: true,
            maximized_pause: true,
            scaling: "fill".to_string(),
            mouse_interaction: true,
            parallax: true,
            particles: true,
            rules: Vec::new(),
            rotation_minutes: 0,
            playlist: Vec::new(),
        }
    }
}

pub fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn dirs_or_home_cache() -> PathBuf {
    if let Ok(c) = env::var("XDG_CACHE_HOME") {
        if !c.is_empty() {
            return PathBuf::from(c);
        }
    }
    home_dir().join(".cache")
}

pub fn dirs_or_home_config() -> PathBuf {
    if let Ok(c) = env::var("XDG_CONFIG_HOME") {
        if !c.is_empty() {
            return PathBuf::from(c);
        }
    }
    home_dir().join(".config")
}

pub fn dotfiles_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe().and_then(fs::canonicalize) {
        if let Some(root) = exe.parent().and_then(|d| d.parent()) {
            if root.join("config/wayle/config.toml").is_file() {
                return root.to_path_buf();
            }
        }
    }
    home_dir().join("dotfiles")
}

pub fn get_config_file() -> PathBuf {
    dirs_or_home_config().join("soberano/livewallpaper.json")
}

pub fn get_props_file() -> PathBuf {
    dirs_or_home_config().join("soberano/livewallpaper_props.json")
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComboOption {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WallpaperPropertyKind {
    Bool {
        default: bool,
    },
    Slider {
        default: f64,
        min: f64,
        max: f64,
        step: f64,
        fraction: bool,
    },
    Combo {
        default: String,
        options: Vec<ComboOption>,
    },
    Color {
        default: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct WallpaperProperty {
    pub key: String,
    pub label: String,
    pub order: i64,
    pub kind: WallpaperPropertyKind,
}

#[derive(Clone, Debug, Default)]
pub struct WallpaperSceneMeta {
    pub supports_audio_processing: bool,
    pub properties: Vec<WallpaperProperty>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveSubtype {
    Video,
    Web,
    Scene,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveCapabilities {
    #[serde(default)]
    pub has_mouse: bool,
    #[serde(default)]
    pub has_xray: bool,
    #[serde(default)]
    pub has_parallax: bool,
    #[serde(default)]
    pub has_mouse_particles: bool,
    #[serde(default)]
    pub has_audio: bool,
    #[serde(default)]
    pub prop_count: u16,
}

#[derive(Clone, Debug)]
pub struct LiveItemAnalysis {
    pub title: String,
    pub engine_type: String,
    pub category: String,
    pub subtype: LiveSubtype,
    pub caps: LiveCapabilities,
}

pub fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn dedup_existing_dirs(candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for cand in candidates {
        if !cand.is_dir() {
            continue;
        }
        let canon = canonical_or_self(cand);
        if seen.insert(canon.clone()) {
            out.push(canon);
        }
    }
    out
}

pub(crate) fn analyze_scene_json_str(txt: &str, caps: &mut LiveCapabilities) {
    let lower = txt.to_ascii_lowercase();
    if lower.contains("audiospectrum")
        || lower.contains("audioprocessing")
        || lower.contains("audiobounds")
        || lower.contains("audiobars")
    {
        caps.has_audio = true;
    }

    // Genuine SceneScript cursor APIs & shader pointer uniforms (avoid false positives on comments)
    if txt.contains("cursorScreenPosition")
        || txt.contains("cursorWorldPosition")
        || txt.contains("cursorLeftDown")
        || txt.contains("cursorMove")
        || txt.contains("cursorClick")
        || txt.contains("cursorDown")
        || txt.contains("cursorUp")
        || txt.contains("cursorEnter")
        || txt.contains("cursorLeave")
        || txt.contains("g_PointerPosition")
    {
        caps.has_mouse = true;
    }

    if let Ok(root) = serde_json::from_str::<serde_json::Value>(txt) {
        if let Some(general) = root.get("general").and_then(|v| v.as_object()) {
            let parallax_on = general
                .get("cameraparallax")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if parallax_on {
                let amount = general
                    .get("cameraparallaxamount")
                    .and_then(|v| v.as_f64())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.5);
                let influence = general
                    .get("cameraparallaxmouseinfluence")
                    .and_then(|v| v.as_f64())
                    .filter(|v| v.is_finite())
                    .unwrap_or(1.0);
                // Ignore near-zero residual parallax (< 8% displacement) when classifying interactive scenes
                if (amount * influence).abs() >= 0.08 {
                    caps.has_parallax = true;
                    caps.has_mouse = true;
                }
            }
        }
    }
}

pub(crate) fn analyze_particle_json_str(txt: &str, caps: &mut LiveCapabilities) {
    if let Ok(root) = serde_json::from_str::<serde_json::Value>(txt) {
        if root
            .get("locktopointer")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            caps.has_mouse_particles = true;
            caps.has_mouse = true;
        }
        if let Some(cps) = root.get("controlpoint").and_then(|v| v.as_array()) {
            for cp in cps {
                let flags = cp.get("flags").and_then(|v| v.as_i64()).unwrap_or(0);
                // Bit 0 (flags & 1) = Link Control Point to Mouse in Wallpaper Engine particle schema
                if (flags & 1) != 0 {
                    caps.has_mouse_particles = true;
                    caps.has_mouse = true;
                    break;
                }
            }
        }
    }
}

/// Inspects a Wallpaper Engine `scene.pkg` (`PKGVxxxx`) header without loading large media blobs.
/// Reads only the directory table plus small JSON/shader entries (`scene.json`, `particles/*.json`,
/// `shaders/*.frag`, `shaders/*.vert`).
pub(crate) fn inspect_scene_pkg(pkg_path: &Path, caps: &mut LiveCapabilities) {
    let Ok(mut file) = fs::File::open(pkg_path) else {
        return;
    };
    let read_u32 = |f: &mut fs::File| -> Option<u32> {
        let mut buf = [0u8; 4];
        f.read_exact(&mut buf).ok()?;
        Some(u32::from_le_bytes(buf))
    };

    let Some(vlen) = read_u32(&mut file) else {
        return;
    };
    if vlen == 0 || vlen > 32 {
        return;
    }
    let mut ver = vec![0u8; vlen as usize];
    if file.read_exact(&mut ver).is_err() || !ver.starts_with(b"PKG") {
        return;
    }
    let Some(entry_count) = read_u32(&mut file) else {
        return;
    };
    if entry_count > 20_000 {
        return;
    }

    let mut to_read: Vec<(String, u32, u32)> = Vec::new();
    for _ in 0..entry_count {
        let Some(nlen) = read_u32(&mut file) else {
            return;
        };
        if nlen == 0 || nlen > 1024 {
            return;
        }
        let mut name_buf = vec![0u8; nlen as usize];
        if file.read_exact(&mut name_buf).is_err() {
            return;
        }
        let Some(offset) = read_u32(&mut file) else {
            return;
        };
        let Some(size) = read_u32(&mut file) else {
            return;
        };
        let name = String::from_utf8_lossy(&name_buf).into_owned();
        let nl = name.to_ascii_lowercase();

        if nl.contains("effects/xray") {
            caps.has_xray = true;
            caps.has_mouse = true;
        }

        let want = (nl == "scene.json" && size <= 8 * 1024 * 1024)
            || (nl.starts_with("particles/") && nl.ends_with(".json") && size <= 512 * 1024)
            || ((nl.ends_with(".frag") || nl.ends_with(".vert")) && size <= 256 * 1024);
        if want {
            to_read.push((nl, offset, size));
        }
    }

    let Ok(data_base) = file.stream_position() else {
        return;
    };

    for (nl, offset, size) in to_read {
        if file.seek(SeekFrom::Start(data_base + offset as u64)).is_err() {
            continue;
        }
        let mut buf = vec![0u8; size as usize];
        if file.read_exact(&mut buf).is_err() {
            continue;
        }
        let txt = String::from_utf8_lossy(&buf);
        if nl == "scene.json" {
            analyze_scene_json_str(&txt, caps);
        } else if nl.starts_with("particles/") && nl.ends_with(".json") {
            analyze_particle_json_str(&txt, caps);
        } else if txt.contains("g_PointerPosition") {
            caps.has_mouse = true;
        }
    }
}

pub fn inspect_workshop_item<F>(item_dir: &Path, detect_category_fn: F) -> LiveItemAnalysis
where
    F: Fn(&str) -> &'static str,
{
    let mut title = item_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Workshop Item")
        .to_string();
    let mut engine_type = "Scene".to_string();
    let mut category = "Geral".to_string();
    let mut caps = LiveCapabilities::default();
    let mut file_is_video = false;
    let mut file_is_web = false;

    let project_file = item_dir.join("project.json");
    if project_file.is_file() {
        if let Ok(content) = fs::read_to_string(&project_file) {
            let scene_meta = parse_wallpaper_scene_meta(&content);
            caps.prop_count = scene_meta.properties.len().min(u16::MAX as usize) as u16;
            if scene_meta.supports_audio_processing {
                caps.has_audio = true;
            }

            if let Ok(root) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(t) = root.get("title").and_then(|v| v.as_str()).map(str::trim) {
                    if !t.is_empty() {
                        title = t.to_string();
                    }
                }
                if let Some(t) = root.get("type").and_then(|v| v.as_str()).map(str::trim) {
                    if !t.is_empty() {
                        engine_type = t.to_string();
                    }
                }
                if let Some(f) = root.get("file").and_then(|v| v.as_str()) {
                    let fl = f.to_ascii_lowercase();
                    if fl.ends_with(".mp4") || fl.ends_with(".webm") || fl.ends_with(".mkv") {
                        file_is_video = true;
                    } else if fl.ends_with(".html") || fl.ends_with(".htm") {
                        file_is_web = true;
                    }
                }
                if let Some(tags) = root.get("tags").and_then(|v| v.as_array()) {
                    let tag_str = tags
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_ascii_lowercase();
                    let det = detect_category_fn(&tag_str);
                    if det != "Outros" {
                        category = det.to_string();
                    }
                }
            }

            let content_lower = content.to_ascii_lowercase();
            for ak in [
                "audioresponsive",
                "audiovisualiser",
                "audiobars",
                "audiospectrum",
            ] {
                if content_lower.contains(ak) {
                    caps.has_audio = true;
                    break;
                }
            }
        }
    }

    let pkg_path = item_dir.join("scene.pkg");
    let loose_scene = item_dir.join("scene.json");
    let has_scene = pkg_path.is_file() || loose_scene.is_file();

    let type_lower = engine_type.to_ascii_lowercase();
    let has_index_html = item_dir.join("index.html").is_file();
    let is_web = type_lower == "web" || file_is_web || (!has_scene && has_index_html);

    let mut is_video = type_lower == "video" || file_is_video;
    if !has_scene && !is_web && !is_video {
        if let Ok(entries) = fs::read_dir(item_dir) {
            for e in entries.flatten() {
                if is_video_ext(&e.path()) {
                    is_video = true;
                    break;
                }
            }
        }
    }

    let subtype = if is_web {
        LiveSubtype::Web
    } else if is_video && !has_scene {
        LiveSubtype::Video
    } else {
        LiveSubtype::Scene
    };

    if subtype == LiveSubtype::Scene {
        if pkg_path.is_file() {
            inspect_scene_pkg(&pkg_path, &mut caps);
        } else if loose_scene.is_file() {
            if let Ok(txt) = fs::read_to_string(&loose_scene) {
                analyze_scene_json_str(&txt, &mut caps);
            }
            let pdir = item_dir.join("particles");
            if pdir.is_dir() {
                for entry in WalkDir::new(&pdir).max_depth(3).into_iter().flatten() {
                    let ep = entry.path();
                    if ep.is_file() && ep.extension().and_then(|s| s.to_str()) == Some("json") {
                        if let Ok(txt) = fs::read_to_string(ep) {
                            analyze_particle_json_str(&txt, &mut caps);
                        }
                    }
                }
            }
        }
    }

    LiveItemAnalysis {
        title,
        engine_type,
        category,
        subtype,
        caps,
    }
}

pub fn wallpaper_prop_id(target: &Path) -> String {
    target
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("live")
        .to_string()
}

pub(crate) fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse_rgb_string(s: &str) -> (f32, f32, f32) {
    let nums: Vec<f32> = s
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.parse::<f32>().ok())
        .collect();
    if nums.len() >= 3 {
        let max_v = nums[0].max(nums[1]).max(nums[2]);
        let scale = if max_v > 1.0 { 255.0 } else { 1.0 };
        (
            (nums[0] / scale).clamp(0.0, 1.0),
            (nums[1] / scale).clamp(0.0, 1.0),
            (nums[2] / scale).clamp(0.0, 1.0),
        )
    } else {
        (1.0, 1.0, 1.0)
    }
}

pub fn format_rgb_string(r: f32, g: f32, b: f32) -> String {
    format!(
        "{:.3} {:.3} {:.3}",
        r.clamp(0.0, 1.0),
        g.clamp(0.0, 1.0),
        b.clamp(0.0, 1.0)
    )
}

pub fn format_slider_value(val: f64, fraction: bool) -> String {
    if !val.is_finite() {
        return "0".to_string();
    }
    if !fraction {
        return format!("{}", val.round() as i64);
    }
    let s = format!("{val:.3}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn parse_wallpaper_scene_meta(project_json: &str) -> WallpaperSceneMeta {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(project_json) else {
        return WallpaperSceneMeta::default();
    };
    let Some(general) = root.get("general").and_then(|v| v.as_object()) else {
        return WallpaperSceneMeta::default();
    };

    let supports_audio_processing = general
        .get("supportsaudioprocessing")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut items: Vec<(i64, i64, WallpaperProperty)> = Vec::new();
    if let Some(props) = general.get("properties").and_then(|v| v.as_object()) {
        for (key, val) in props {
            if key.eq_ignore_ascii_case("schemecolor") || key.trim().is_empty() {
                continue;
            }
            let Some(obj) = val.as_object() else {
                continue;
            };
            let Some(ptype) = obj.get("type").and_then(|v| v.as_str()) else {
                continue;
            };
            let order = obj.get("order").and_then(|v| v.as_i64()).unwrap_or(1000);
            let index = obj.get("index").and_then(|v| v.as_i64()).unwrap_or(1000);
            let raw_text = obj
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or(key.as_str());
            let clean_label = strip_html_tags(raw_text);
            let label = if clean_label.is_empty() || clean_label.starts_with("ui_browse_") {
                key.replace('_', " ")
            } else {
                clean_label
            };

            let kind = match ptype.to_ascii_lowercase().as_str() {
                "bool" => {
                    let default = obj
                        .get("value")
                        .map(|v| {
                            v.as_bool().unwrap_or_else(|| {
                                v.as_i64().map(|n| n != 0).unwrap_or_else(|| {
                                    v.as_str()
                                        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                                        .unwrap_or(false)
                                })
                            })
                        })
                        .unwrap_or(false);
                    WallpaperPropertyKind::Bool { default }
                }
                "slider" => {
                    let default = obj
                        .get("value")
                        .and_then(|v| {
                            v.as_f64()
                                .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
                        })
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    let min = obj
                        .get("min")
                        .and_then(|v| v.as_f64())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    let mut max = obj
                        .get("max")
                        .and_then(|v| v.as_f64())
                        .filter(|v| v.is_finite())
                        .unwrap_or(1.0);
                    if max <= min {
                        max = min + 1.0;
                    }
                    let fraction = obj
                        .get("fraction")
                        .and_then(|v| v.as_bool())
                        .unwrap_or_else(|| {
                            (default.fract().abs() > 1e-6)
                                || (max - min) <= 2.0 && obj.get("step").is_some()
                        });
                    let step = obj
                        .get("step")
                        .and_then(|v| v.as_f64())
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(if fraction {
                            ((max - min) / 100.0).clamp(0.01, 0.1)
                        } else {
                            1.0
                        });
                    WallpaperPropertyKind::Slider {
                        default: default.clamp(min, max),
                        min,
                        max,
                        step,
                        fraction,
                    }
                }
                "combo" => {
                    let mut options = Vec::new();
                    if let Some(arr) = obj.get("options").and_then(|v| v.as_array()) {
                        for opt in arr {
                            let val_str = opt
                                .get("value")
                                .and_then(|v| {
                                    v.as_str()
                                        .map(str::to_string)
                                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                                        .or_else(|| v.as_f64().map(|n| n.to_string()))
                                })
                                .unwrap_or_default();
                            if val_str.is_empty() {
                                continue;
                            }
                            let lbl_raw = opt
                                .get("label")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&val_str);
                            let lbl = strip_html_tags(lbl_raw);
                            options.push(ComboOption {
                                label: if lbl.is_empty() { val_str.clone() } else { lbl },
                                value: val_str,
                            });
                        }
                    }
                    if options.is_empty() {
                        continue;
                    }
                    let default = obj
                        .get("value")
                        .and_then(|v| {
                            v.as_str()
                                .map(str::to_string)
                                .or_else(|| v.as_i64().map(|n| n.to_string()))
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| options[0].value.clone());
                    WallpaperPropertyKind::Combo { default, options }
                }
                "color" => {
                    let raw_c = obj
                        .get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or("1 1 1");
                    let (r, g, b) = parse_rgb_string(raw_c);
                    WallpaperPropertyKind::Color {
                        default: format_rgb_string(r, g, b),
                    }
                }
                _ => continue,
            };

            items.push((
                order,
                index,
                WallpaperProperty {
                    key: key.clone(),
                    label,
                    order,
                    kind,
                },
            ));
        }
    }

    items.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.key.cmp(&b.2.key))
    });

    WallpaperSceneMeta {
        supports_audio_processing,
        properties: items.into_iter().map(|(_, _, p)| p).collect(),
    }
}

pub fn load_wallpaper_scene_meta(target: &Path) -> WallpaperSceneMeta {
    let proj = if target.is_dir() {
        target.join("project.json")
    } else if let Some(parent) = target.parent() {
        parent.join("project.json")
    } else {
        return WallpaperSceneMeta::default();
    };
    let Ok(raw) = fs::read_to_string(&proj) else {
        return WallpaperSceneMeta::default();
    };
    parse_wallpaper_scene_meta(&raw)
}

pub fn load_all_wallpaper_prop_overrides() -> HashMap<String, HashMap<String, String>> {
    let path = get_props_file();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(map) = serde_json::from_str(&content) {
            return map;
        }
    }
    HashMap::new()
}

pub fn load_wallpaper_prop_overrides(item_id: &str) -> HashMap<String, String> {
    load_all_wallpaper_prop_overrides()
        .remove(item_id)
        .unwrap_or_default()
}

pub fn save_wallpaper_prop_override(item_id: &str, key: &str, value: Option<&str>) {
    let mut all = load_all_wallpaper_prop_overrides();
    match value {
        Some(v) => {
            all.entry(item_id.to_string())
                .or_default()
                .insert(key.to_string(), v.to_string());
        }
        None => {
            if let Some(entry) = all.get_mut(item_id) {
                entry.remove(key);
                if entry.is_empty() {
                    all.remove(item_id);
                }
            }
        }
    }
    if let Ok(json) = serde_json::to_string_pretty(&all) {
        atomic_write_string(&get_props_file(), &format!("{json}\n"));
    }
}

pub fn reset_wallpaper_prop_overrides(item_id: &str) {
    let mut all = load_all_wallpaper_prop_overrides();
    if all.remove(item_id).is_some() {
        if let Ok(json) = serde_json::to_string_pretty(&all) {
            atomic_write_string(&get_props_file(), &format!("{json}\n"));
        }
    }
}

pub fn atomic_write_string(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if fs::write(&tmp, content).is_ok() && fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        let _ = fs::write(path, content);
    }
}

pub fn load_live_config() -> LiveWallpaperConfig {
    let path = get_config_file();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str(&content) {
            return cfg;
        }
    }
    LiveWallpaperConfig::default()
}

pub fn save_live_config(cfg: &LiveWallpaperConfig) {
    let path = get_config_file();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        atomic_write_string(&path, &format!("{json}\n"));
    }
}

/// Canonical, de-duplicated playlist entries in insertion order.
fn live_playlist_entries(playlist: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in playlist {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let canon = canonical_or_self(&resolve_live_target(trimmed));
        if seen.insert(canon.clone()) {
            out.push(canon.to_string_lossy().into_owned());
        }
    }
    out
}

/// A path that the live engine can actually run: Wallpaper Animator video
/// folders, standalone video files, LWE scene packages or web projects.
fn is_valid_live_target(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    if detect_wa_video(path).is_some() {
        return true;
    }
    path.is_dir()
        && ["project.json", "scene.pkg", "scene.json", "index.html"]
            .iter()
            .any(|f| path.join(f).is_file())
}

/// Playlist entries that still resolve to a valid live wallpaper target.
fn live_playlist_existing_entries(playlist: &[String]) -> Vec<String> {
    live_playlist_entries(playlist)
        .into_iter()
        .filter(|entry| is_valid_live_target(&resolve_live_target(entry)))
        .collect()
}

pub fn live_playlist_contains(cfg: &LiveWallpaperConfig, target: &str) -> bool {
    let canon = canonical_or_self(&resolve_live_target(target));
    live_playlist_entries(&cfg.playlist)
        .iter()
        .any(|entry| canonical_or_self(&resolve_live_target(entry)) == canon)
}

/// Adds `target` to the playlist or removes it if already present. Returns
/// `Ok(true)` when the item is now in the playlist, `Ok(false)` when removed.
pub fn toggle_live_playlist(target: &str) -> Result<bool, String> {
    let path = resolve_live_target(target);
    if !is_valid_live_target(&path) {
        return Err(format!(
            "Wallpaper inválido para a playlist: {}",
            path.display()
        ));
    }
    let canon = canonical_or_self(&path);
    let mut cfg = load_live_config();
    let present = live_playlist_entries(&cfg.playlist)
        .iter()
        .any(|entry| canonical_or_self(&resolve_live_target(entry)) == canon);
    if present {
        cfg.playlist.retain(|raw| {
            let trimmed = raw.trim();
            !trimmed.is_empty() && canonical_or_self(&resolve_live_target(trimmed)) != canon
        });
    } else {
        cfg.playlist.push(canon.to_string_lossy().into_owned());
    }
    save_live_config(&cfg);
    Ok(!present)
}

/// Next playlist target after `current`, wrapping around. Pure index logic:
/// compares canonicalized targets and falls back to the first entry when the
/// current wallpaper is not part of the playlist.
pub(crate) fn next_playlist_target(playlist: &[String], current: Option<&str>) -> Option<String> {
    let entries = live_playlist_entries(playlist);
    if entries.is_empty() {
        return None;
    }
    let current_canon = current
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|c| canonical_or_self(&resolve_live_target(c)));
    let current_pos = current_canon.and_then(|cur| {
        entries
            .iter()
            .position(|entry| canonical_or_self(&resolve_live_target(entry)) == cur)
    });
    let next_pos = current_pos.map_or(0, |i| (i + 1) % entries.len());
    Some(entries[next_pos].clone())
}

fn playlist_rotation_active(cfg: &LiveWallpaperConfig) -> bool {
    cfg.rotation_minutes > 0 && !live_playlist_existing_entries(&cfg.playlist).is_empty()
}

/// Advances the active live wallpaper to the next valid playlist entry,
/// re-syncing Matugen/Wayle through the normal apply path. With no live
/// wallpaper running, starts the first valid playlist entry instead.
pub fn advance_playlist() -> Result<(), String> {
    let cfg = load_live_config();
    let entries = live_playlist_existing_entries(&cfg.playlist);
    if entries.is_empty() {
        return Err(
            "Playlist vazia: adicione wallpapers animados na galeria (botão Playlist)."
                .to_string(),
        );
    }
    if !is_live_engine_running() {
        return apply_live_wallpaper(&entries[0]);
    }
    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    let current = fs::read_to_string(&state_file).ok();
    let current = current.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let Some(next) = next_playlist_target(&entries, current) else {
        return Err("Playlist sem wallpapers válidos.".to_string());
    };
    if let Some(cur) = current {
        if canonical_or_self(&resolve_live_target(cur))
            == canonical_or_self(&resolve_live_target(&next))
        {
            return Ok(());
        }
    }
    apply_live_wallpaper(&next)
}

/// Long-running rotation worker spawned as transient unit while a live
/// wallpaper is active and `rotation_minutes > 0`. Each tick spawns a child
/// with `SOBERANO_ROTATION_TICK=1` so the apply pass keeps this unit alive.
/// The config file is re-read while sleeping so interval/playlist edits apply
/// without restarting the unit manually.
pub fn run_playlist_rotator() -> Result<(), String> {
    let cfg_path = get_config_file();
    let mut last_mtime = fs::metadata(&cfg_path).and_then(|m| m.modified()).ok();
    let mut cfg = load_live_config();
    let mut elapsed = Duration::ZERO;

    loop {
        if !playlist_rotation_active(&cfg) || !is_live_engine_running() {
            return Ok(());
        }
        let interval = Duration::from_secs(
            (cfg.rotation_minutes as u64).saturating_mul(60).max(60),
        );
        if elapsed >= interval {
            elapsed = Duration::ZERO;
            let exe = env::current_exe().map_err(|e| format!("exec atual indisponível: {e}"))?;
            let status = Command::new(&exe)
                .arg("--playlist-next")
                .env("SOBERANO_ROTATION_TICK", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if let Err(err) = status {
                return Err(format!("falha ao avançar playlist: {err}"));
            }
            if !is_live_engine_running() {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_secs(1));
        elapsed += Duration::from_secs(1);

        let mtime = fs::metadata(&cfg_path).and_then(|m| m.modified()).ok();
        if mtime != last_mtime {
            last_mtime = mtime;
            let fresh = load_live_config();
            if fresh.rotation_minutes != cfg.rotation_minutes || fresh.playlist != cfg.playlist {
                elapsed = Duration::ZERO;
            }
            cfg = fresh;
        }
    }
}

fn kill_playlist_rotator_procs() {
    for pid in find_matching_pids(|argv| argv.iter().any(|a| a == "--playlist-rotate-worker")) {
        unsafe {
            let _ = kill(pid, SIGTERM);
        }
    }
}

fn stop_playlist_rotator_unit() {
    if systemd_unit_needs_cleanup(PLAYLIST_ROTATE_UNIT) {
        run_quiet("systemctl", &["--user", "stop", PLAYLIST_ROTATE_UNIT]);
        run_quiet(
            "systemctl",
            &["--user", "reset-failed", PLAYLIST_ROTATE_UNIT],
        );
    }
    kill_playlist_rotator_procs();
}

fn start_playlist_rotator(cfg: &LiveWallpaperConfig) {
    // A rotation tick child must leave its own worker unit untouched.
    if env::var("SOBERANO_ROTATION_TICK").ok().as_deref() == Some("1") {
        return;
    }
    if !playlist_rotation_active(cfg) {
        return;
    }
    let Ok(exe) = env::current_exe() else {
        return;
    };
    let prog = vec![
        exe.to_string_lossy().into_owned(),
        "--playlist-rotate-worker".to_string(),
    ];
    spawn_systemd_transient_unit(
        PLAYLIST_ROTATE_UNIT,
        &collect_systemd_env_args(),
        &prog,
    );
}

/// Starts, restarts or stops the rotation worker to match the saved config
/// while a live wallpaper is active. Called after settings/playlist edits.
pub fn sync_playlist_rotator() {
    if env::var("SOBERANO_ROTATION_TICK").ok().as_deref() == Some("1") {
        return;
    }
    let running = systemd_unit_needs_cleanup(PLAYLIST_ROTATE_UNIT);
    let cfg = load_live_config();
    let want = playlist_rotation_active(&cfg) && is_live_engine_running();
    if !want {
        if running {
            stop_playlist_rotator_unit();
        } else {
            kill_playlist_rotator_procs();
        }
        return;
    }
    // Restart so playlist/interval edits reset the countdown deterministically.
    if running {
        stop_playlist_rotator_unit();
    }
    start_playlist_rotator(&cfg);
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct LiveTryOnState {
    token: String,
    target: String,
    prev_live: Option<String>,
    prev_static: Option<String>,
}

fn live_try_on_state_file() -> PathBuf {
    dirs_or_home_cache().join("soberano_live_tryon.json")
}

fn kill_live_try_workers() {
    for pid in find_matching_pids(|argv| argv.iter().any(|a| a == "--live-try-worker")) {
        unsafe {
            let _ = kill(pid, SIGTERM);
        }
    }
}

pub fn cancel_live_try_on() {
    kill_live_try_workers();
    let _ = fs::remove_file(live_try_on_state_file());
}

fn live_try_on_state_matches_target(target_canon: &str) -> bool {
    let Ok(raw) = fs::read_to_string(live_try_on_state_file()) else {
        return false;
    };
    let Ok(state) = serde_json::from_str::<LiveTryOnState>(&raw) else {
        return false;
    };
    canonical_or_self(&resolve_live_target(&state.target)).to_string_lossy() == target_canon
}

fn spawn_live_try_worker(seconds: u64, token: &str) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| format!("exec atual indisponível: {e}"))?;
    Command::new(exe)
        .args(["--live-try-worker", &seconds.to_string(), token])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("falha ao agendar reversão do teste: {e}"))
}

/// Applies `target` as a timed preview. The previous live wallpaper (or
/// previous static wallpaper) is restored when the timer expires unless the
/// user applies something else first.
pub fn start_live_try_on(target: &str, seconds: u64) -> Result<(), String> {
    let path = resolve_live_target(target);
    if !is_valid_live_target(&path) {
        return Err(format!("Wallpaper inválido para teste: {}", path.display()));
    }
    let secs = seconds.clamp(1, 3600);
    let cache = dirs_or_home_cache();
    let existing_state = fs::read_to_string(live_try_on_state_file())
        .ok()
        .and_then(|raw| serde_json::from_str::<LiveTryOnState>(&raw).ok());
    cancel_live_try_on();

    let (prev_live, prev_static) = if let Some(st) = existing_state {
        (
            st.prev_live.filter(|p| Path::new(p).exists()),
            st.prev_static.filter(|p| Path::new(p).is_file()),
        )
    } else {
        let prev_live = if is_live_engine_running() {
            fs::read_to_string(cache.join("soberano_livewallpaper.state"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && Path::new(s).exists())
        } else {
            None
        };
        let prev_static = fs::read_to_string(cache.join("soberano_wallpaper.txt"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && Path::new(s).is_file());
        (prev_live, prev_static)
    };

    let token = next_req_token("tryon");
    let target_str = path.to_string_lossy().into_owned();
    apply_live_wallpaper_with_opts(&target_str, false)?;

    // A newer request may have superseded this apply; only arm the timer when
    // the target actually became the active live wallpaper.
    let state_file = cache.join("soberano_livewallpaper.state");
    let applied_now = fs::read_to_string(&state_file)
        .ok()
        .map(|s| canonical_or_self(&resolve_live_target(s.trim())) == canonical_or_self(&path))
        .unwrap_or(false);
    if !applied_now {
        return Ok(());
    }

    let state = LiveTryOnState {
        token: token.clone(),
        target: target_str,
        prev_live,
        prev_static,
    };
    let json = serde_json::to_string(&state)
        .map_err(|e| format!("falha ao registrar teste: {e}"))?;
    let _ = fs::create_dir_all(&cache);
    atomic_write_string(&live_try_on_state_file(), &format!("{json}\n"));
    spawn_live_try_worker(secs, &token)?;

    notify(
        "normal",
        "Soberano Wallpapers",
        "⏱ Live Wallpaper em Teste",
        &format!("Prévia por {secs}s — aplique outro wallpaper para manter."),
    );
    Ok(())
}

/// Worker process: sleeps for `seconds`, then restores the previous wallpaper
/// only if its token is still the active try-on session.
pub fn run_live_try_worker(seconds: u64, token: &str) -> Result<(), String> {
    thread::sleep(Duration::from_secs(seconds.clamp(1, 3600)));
    let path = live_try_on_state_file();
    let Ok(raw) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(state) = serde_json::from_str::<LiveTryOnState>(&raw) else {
        let _ = fs::remove_file(&path);
        return Ok(());
    };
    if state.token != token {
        return Ok(());
    }
    // Remove state before applying so the nested apply does not try to cancel
    // (and kill) this very worker.
    let _ = fs::remove_file(&path);
    if let Some(prev_live) = state.prev_live {
        if resolve_live_target(&prev_live).exists() {
            return apply_live_wallpaper_with_opts(&prev_live, false);
        }
    }
    if let Some(prev_static) = state.prev_static {
        let p = Path::new(&prev_static);
        if p.is_file() {
            return apply_static_wallpaper(p);
        }
    }
    stop_live_wallpaper()
}

pub fn command_exists(bin: &str) -> bool {
    if bin.contains('/') {
        let p = Path::new(bin);
        return p.is_file() && is_executable(p);
    }
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&paths) {
        let cand = dir.join(bin);
        if cand.is_file() && is_executable(&cand) {
            return true;
        }
    }
    false
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn is_live_engine_installed() -> bool {
    command_exists("linux-wallpaperengine")
}

pub fn is_wallpaper_animator_installed() -> bool {
    home_dir()
        .join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun")
        .is_file()
}

pub fn map_perceptual_volume(slider_val: u32) -> u32 {
    if slider_val == 0 {
        return 0;
    }
    // Perceptual audio curve: slider_val^0.6 scaled to 100%
    let norm = (slider_val.min(100) as f64) / 100.0;
    let mapped = norm.powf(0.6) * 100.0;
    mapped.round().clamp(0.0, 100.0) as u32
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Like `run_quiet` but bounded: `pactl set-sink-input-mute` can block forever
/// when the stream's owning client is frozen (SIGSTOP), so a wedged child is
/// killed after `timeout` instead of freezing the caller.
fn run_quiet_timeout(program: &str, args: &[&str], timeout: Duration) -> bool {
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn notify(urgency: &str, app: &str, summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-u", urgency, "-a", app, summary, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Scans `/proc/<pid>/cmdline` in pure Rust (immune to the Linux 15-byte `/proc/pid/comm`
/// truncation that breaks `pgrep -x linux-wallpaperengine`).
fn find_matching_pids<F>(predicate: F) -> Vec<i32>
where
    F: Fn(&[String]) -> bool,
{
    let self_pid = std::process::id() as i32;
    let mut pids = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if pid == self_pid || pid <= 1 {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let argv: Vec<String> = bytes
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        if !argv.is_empty() && predicate(&argv) {
            pids.push(pid);
        }
    }
    pids
}

fn argv0_basename(argv: &[String]) -> &str {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

fn is_proc_running_by_name(name: &str) -> bool {
    !find_matching_pids(|argv| argv0_basename(argv) == name).is_empty()
}

fn kill_procs_by_name(name: &str, sig: i32) {
    for pid in find_matching_pids(|argv| argv0_basename(argv) == name) {
        unsafe {
            let _ = kill(pid, sig);
        }
    }
}

fn read_proc_ppid(pid: i32) -> Option<i32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rparen = stat.rfind(')')?;
    let rest = stat.get(rparen + 1..)?.trim_start();
    // Fields after ')': state (0), ppid (1)
    rest.split_whitespace().nth(1)?.parse::<i32>().ok()
}

fn is_awww_parent_wayle() -> bool {
    for pid in find_matching_pids(|argv| argv0_basename(argv) == "awww-daemon") {
        let Some(ppid) = read_proc_ppid(pid) else {
            continue;
        };
        if let Ok(bytes) = fs::read(format!("/proc/{ppid}/cmdline")) {
            let cmd = String::from_utf8_lossy(&bytes);
            let first = cmd.split('\0').next().unwrap_or("");
            let base = Path::new(first).file_name().and_then(|s| s.to_str()).unwrap_or("");
            if base == "wayle" || base == "wayle-bin" {
                return true;
            }
        }
    }
    false
}

/// Disables Wayle's built-in `awww` backend and stops any running `awww-daemon` cleanly so
/// Wayle never respawns `awww-daemon` under live wallpaper or keeps `<defunct>` children.
fn stop_awww_cleanly_for_live(dotfiles: &Path) {
    let wayle_changed = update_wayle_engine_enabled(dotfiles, false);
    let spawned_by_wayle = is_awww_parent_wayle();

    run_quiet("systemctl", &["--user", "stop", "awww-daemon.service"]);
    if is_proc_running_by_name("awww-daemon") {
        kill_procs_by_name("awww-daemon", SIGTERM);
        for _ in 0..10 {
            if !is_proc_running_by_name("awww-daemon") {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        if is_proc_running_by_name("awww-daemon") {
            kill_procs_by_name("awww-daemon", SIGKILL);
        }
    }

    if (spawned_by_wayle || wayle_changed)
        && run_quiet("systemctl", &["--user", "is-active", "--quiet", "wayle.service"])
    {
        run_quiet("systemctl", &["--user", "reset-failed", "wayle.service"]);
        let _ = Command::new("systemctl")
            .args(["--user", "restart", "--no-block", "wayle.service"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn kill_watcher_procs() {
    for pid in find_matching_pids(|argv| {
        let base = argv0_basename(argv);
        base.starts_with("soberano-wallpaper-watcher")
    }) {
        unsafe {
            let _ = kill(pid, SIGTERM);
        }
    }
}

pub fn is_live_engine_running() -> bool {
    if run_quiet(
        "systemctl",
        &["--user", "is-active", "--quiet", "soberano-livewallpaper"],
    ) {
        return true;
    }
    is_proc_running_by_name("linux-wallpaperengine") || is_proc_running_by_name("mpvpaper")
}

struct ParsedMonitor {
    name: String,
    focused: bool,
    resolution: Option<(u32, u32)>,
    refresh_hz: Option<u32>,
}

fn parse_active_monitors(json_bytes: &[u8]) -> Vec<ParsedMonitor> {
    let Ok(monitors) = serde_json::from_slice::<serde_json::Value>(json_bytes) else {
        return Vec::new();
    };
    let Some(arr) = monitors.as_array() else {
        return Vec::new();
    };

    let mut out: Vec<ParsedMonitor> = Vec::new();
    for m in arr {
        if m.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        if let Some(mirror) = m.get("mirrorOf").and_then(|v| v.as_str()) {
            let trimmed = mirror.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("none") {
                continue;
            }
        }
        let Some(name) = m.get("name").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        if name.is_empty() || out.iter().any(|existing| existing.name == name) {
            continue;
        }
        let focused = m.get("focused").and_then(|v| v.as_bool()) == Some(true);
        let resolution = match (
            m.get("width").and_then(|v| v.as_u64()),
            m.get("height").and_then(|v| v.as_u64()),
        ) {
            (Some(w), Some(h)) if w > 0 && h > 0 => {
                let rot = m.get("transform").and_then(|v| v.as_u64()).unwrap_or(0) % 2 == 1;
                if rot {
                    Some((h as u32, w as u32))
                } else {
                    Some((w as u32, h as u32))
                }
            }
            _ => None,
        };
        let refresh_hz = m
            .get("refreshRate")
            .and_then(|v| v.as_f64())
            .filter(|r| *r > 1.0 && r.is_finite())
            .map(|r| r.round().max(1.0) as u32);
        out.push(ParsedMonitor {
            name: name.to_string(),
            focused,
            resolution,
            refresh_hz,
        });
    }
    out.sort_by_key(|m| !m.focused);
    out
}

pub(crate) fn parse_hyprland_monitors_json(json_bytes: &[u8]) -> Vec<String> {
    parse_active_monitors(json_bytes)
        .into_iter()
        .map(|m| m.name)
        .collect()
}

pub(crate) fn parse_primary_monitor_resolution_json(json_bytes: &[u8]) -> Option<(u32, u32)> {
    parse_active_monitors(json_bytes)
        .into_iter()
        .find_map(|m| m.resolution)
}

pub fn detect_primary_monitor_resolution() -> Option<(u32, u32)> {
    let out = Command::new("hyprctl").args(["monitors", "-j"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_primary_monitor_resolution_json(&out.stdout)
}

pub(crate) fn parse_primary_monitor_refresh_json(json_bytes: &[u8]) -> Option<u32> {
    parse_active_monitors(json_bytes)
        .into_iter()
        .find_map(|m| m.refresh_hz)
}

/// Returns the rounded refresh rate (Hz) of the active/focused Hyprland monitor.
pub fn detect_primary_refresh_rate() -> Option<u32> {
    let out = Command::new("hyprctl").args(["monitors", "-j"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_primary_monitor_refresh_json(&out.stdout)
}

pub(crate) fn parse_max_monitor_refresh_json(json_bytes: &[u8]) -> Option<u32> {
    parse_active_monitors(json_bytes)
        .into_iter()
        .filter_map(|m| m.refresh_hz)
        .max()
}

/// Highest rounded refresh rate (Hz) among active, non-mirrored Hyprland monitors.
pub fn detect_max_refresh_rate() -> Option<u32> {
    let out = Command::new("hyprctl").args(["monitors", "-j"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_max_monitor_refresh_json(&out.stdout)
}

/// Maps the user's FPS choice to the `--fps` value handed to `linux-wallpaperengine`.
///
/// The Wayland driver of LWE waits for `wl_surface_frame` (one per vblank) and then
/// `usleep`s for whatever is left of `1/fps`. When `fps` is equal to or slightly above the
/// refresh rate, that sleep lands after the frame callback and misses the next vblank
/// (measured: `--fps 165` on 165 Hz -> 156-159 fps, `--fps 240` -> 165). When the choice
/// is at or above the fastest monitor, the compositor frame callback is already the real
/// limit, so pass 1.5x the refresh rate to keep the sleep from ever firing.
pub(crate) fn effective_lwe_fps(requested: u32, max_refresh_hz: Option<u32>) -> u32 {
    let requested = requested.clamp(15, 1000);
    match max_refresh_hz {
        Some(hz) if hz >= 15 && requested >= hz => requested.max(hz.saturating_mul(3) / 2).clamp(15, 1000),
        _ => requested,
    }
}

pub fn detect_monitors() -> Vec<String> {
    if let Ok(out) = Command::new("hyprctl").args(["monitors", "-j"]).output() {
        if out.status.success() {
            let parsed = parse_hyprland_monitors_json(&out.stdout);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    vec!["DP-1".to_string()]
}

pub(crate) fn parse_hyprland_layers_has_namespace(json_bytes: &[u8], namespace: &str) -> bool {
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(json_bytes) else {
        return false;
    };
    let Some(monitors_map) = root.as_object() else {
        return false;
    };
    for mon_val in monitors_map.values() {
        let Some(levels) = mon_val.get("levels").and_then(|v| v.as_object()) else {
            continue;
        };
        for entries in levels.values() {
            let Some(arr) = entries.as_array() else {
                continue;
            };
            for layer in arr {
                if let Some(ns) = layer.get("namespace").and_then(|v| v.as_str()) {
                    if ns == namespace || ns.starts_with(namespace) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn hyprland_has_layer_namespace(namespace: &str) -> bool {
    let Ok(out) = Command::new("hyprctl").args(["layers", "-j"]).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    parse_hyprland_layers_has_namespace(&out.stdout, namespace)
}

fn wait_for_live_layer_ready(
    namespace: &str,
    expected_proc: &str,
    max_wait: Duration,
    req_file: &Path,
    req_token: &str,
) -> bool {
    let start = Instant::now();
    while start.elapsed() < max_wait {
        if !is_live_req_current(req_file, req_token) {
            return false;
        }
        if hyprland_has_layer_namespace(namespace) {
            // Brief settle so the first EGL/video frame commits before awww-daemon exits
            thread::sleep(Duration::from_millis(120));
            return true;
        }
        if start.elapsed() >= Duration::from_millis(250) && !is_proc_running_by_name(expected_proc) {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    is_proc_running_by_name(expected_proc)
}

fn resolve_runtime_dir() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return p;
        }
    }
    if let Ok(meta) = fs::metadata("/proc/self") {
        let cand = PathBuf::from(format!("/run/user/{}", meta.uid()));
        if cand.is_dir() {
            return cand;
        }
    }
    PathBuf::from("/tmp")
}

fn discover_active_hyprland_signature(runtime_dir: &Path) -> Option<String> {
    let hypr_dir = runtime_dir.join("hypr");
    if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let trimmed = sig.trim();
        if !trimmed.is_empty() && hypr_dir.join(trimmed).join(".socket.sock").exists() {
            return Some(trimmed.to_string());
        }
    }
    let entries = fs::read_dir(&hypr_dir).ok()?;
    entries
        .flatten()
        .filter_map(|entry| {
            let sock = entry.path().join(".socket.sock");
            if !sock.exists() {
                return None;
            }
            let mtime = fs::metadata(&sock)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            let name = entry.file_name().to_str()?.to_string();
            Some((mtime, name))
        })
        .max_by_key(|(mtime, _)| *mtime)
        .map(|(_, name)| name)
}

fn discover_wayland_display(runtime_dir: &Path) -> Option<String> {
    if let Ok(disp) = env::var("WAYLAND_DISPLAY") {
        let trimmed = disp.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let entries = fs::read_dir(runtime_dir).ok()?;
    let mut socks: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            if name.starts_with("wayland-") && !name.ends_with(".lock") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    socks.sort();
    socks.into_iter().next()
}

/// Collects fresh Wayland / Hyprland / Audio / D-Bus `--setenv=K=V` arguments for
/// `systemd-run --user`, ensuring Hyprland IPC global mouse tracking, PipeWire FFT
/// loopback capture, and MPRIS media integration never inherit stale session env.
fn collect_systemd_env_args() -> Vec<String> {
    let runtime_dir = resolve_runtime_dir();
    let mut env_args = Vec::with_capacity(8);

    env_args.push(format!("--setenv=XDG_RUNTIME_DIR={}", runtime_dir.display()));

    if let Some(wl) = discover_wayland_display(&runtime_dir) {
        env_args.push(format!("--setenv=WAYLAND_DISPLAY={wl}"));
    }
    if let Some(sig) = discover_active_hyprland_signature(&runtime_dir) {
        env_args.push(format!("--setenv=HYPRLAND_INSTANCE_SIGNATURE={sig}"));
        let desktop = env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Hyprland".to_string());
        env_args.push(format!("--setenv=XDG_CURRENT_DESKTOP={desktop}"));
    } else if let Ok(desktop) = env::var("XDG_CURRENT_DESKTOP") {
        if !desktop.trim().is_empty() {
            env_args.push(format!("--setenv=XDG_CURRENT_DESKTOP={desktop}"));
        }
    }

    for key in [
        "DBUS_SESSION_BUS_ADDRESS",
        "PULSE_SERVER",
        "PIPEWIRE_RUNTIME_DIR",
        "DISPLAY",
    ] {
        if let Ok(val) = env::var(key) {
            if !val.trim().is_empty() {
                env_args.push(format!("--setenv={key}={val}"));
            }
        }
    }

    env_args
}

struct LiveTransitionLock {
    _file: fs::File,
}

fn next_req_token(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}:{}:{nanos}", std::process::id())
}

fn live_req_file(cache: &Path) -> PathBuf {
    cache.join("soberano_livewallpaper.req")
}

fn is_live_req_current(req_file: &Path, expected_token: &str) -> bool {
    fs::read_to_string(req_file)
        .ok()
        .map(|s| s.trim() == expected_token)
        .unwrap_or(false)
}

fn acquire_live_transition_lock(cache: &Path) -> Option<LiveTransitionLock> {
    let _ = fs::create_dir_all(cache);
    let lock_path = cache.join("soberano_livewallpaper.lock");
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .ok()?;
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX) };
    if rc == 0 {
        Some(LiveTransitionLock { _file: file })
    } else {
        None
    }
}

pub fn replace_wayle_wallpaper_toml(content: &str, img_path: &str) -> String {
    let escaped = img_path.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = String::with_capacity(content.len() + 64);
    for line in content.lines() {
        if line.starts_with("wallpaper = ") {
            out.push_str(&format!("wallpaper = \"{escaped}\"\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub fn replace_wayle_matugen_light_toml(content: &str, is_light: bool) -> String {
    let val = if is_light { "true" } else { "false" };
    let lines: Vec<&str> = content.lines().collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut in_styling = false;
    let mut found_table = false;
    let mut wrote = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "[styling]" {
            in_styling = true;
            found_table = true;
            out.push(line.to_string());
            continue;
        }
        if in_styling && trimmed.starts_with('[') {
            if !wrote {
                out.push(format!("matugen-light = {val}"));
                wrote = true;
            }
            in_styling = false;
        }
        if in_styling {
            if let Some(after) = trimmed.strip_prefix("matugen-light") {
                if after.trim_start().starts_with('=') {
                    out.push(format!("matugen-light = {val}"));
                    wrote = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    if in_styling && !wrote {
        out.push(format!("matugen-light = {val}"));
    }
    if !found_table {
        return content.to_string();
    }
    let mut result = out.join("\n");
    if content.ends_with('\n') {
        result.push('\n');
    }
    result
}

pub fn replace_wayle_engine_enabled_toml(content: &str, enabled: bool) -> String {
    let val = if enabled { "true" } else { "false" };
    let mut out = String::with_capacity(content.len() + 32);
    let mut in_wallpaper = false;
    let mut wrote = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_wallpaper && !wrote {
                out.push_str(&format!("engine-enabled = {val}\n"));
                wrote = true;
            }
            in_wallpaper = trimmed == "[wallpaper]";
        }
        if in_wallpaper && trimmed.starts_with("engine-enabled") && trimmed.contains('=') {
            out.push_str(&format!("engine-enabled = {val}\n"));
            wrote = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if in_wallpaper && !wrote {
        out.push_str(&format!("engine-enabled = {val}\n"));
    }
    out
}

fn update_wayle_engine_enabled(dotfiles: &Path, enabled: bool) -> bool {
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(content) = fs::read_to_string(&wayle_cfg) {
        let updated = replace_wayle_engine_enabled_toml(&content, enabled);
        if updated != content {
            return fs::write(&wayle_cfg, updated).is_ok();
        }
    }
    false
}

fn update_wayle_config_wallpaper(dotfiles: &Path, img_path: &Path) {
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(content) = fs::read_to_string(&wayle_cfg) {
        let updated = replace_wayle_wallpaper_toml(&content, &img_path.to_string_lossy());
        if updated != content {
            let _ = fs::write(&wayle_cfg, updated);
        }
    }
}

#[derive(Debug, Clone, Default)]
struct PactlSinkEntry {
    id: String,
    client_id: Option<String>,
    app_name: String,
    binary: String,
}

#[derive(Debug, Clone, Default)]
struct PactlClientEntry {
    app_name: String,
    binary: String,
    process_id: Option<i32>,
}

fn parse_pactl_clients(stdout: &str) -> HashMap<String, PactlClientEntry> {
    let mut out = HashMap::new();
    let mut cur_id: Option<String> = None;
    let mut cur = PactlClientEntry::default();

    for raw in stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Client #") {
            if let Some(id) = cur_id.take() {
                out.insert(id, cur);
            }
            cur = PactlClientEntry::default();
            let id = rest.trim();
            if !id.is_empty() {
                cur_id = Some(id.to_string());
            }
            continue;
        }
        if cur_id.is_none() {
            continue;
        }
        if let Some((key, val)) = line.split_once(" = ") {
            let val = val.trim().trim_matches('"');
            match key.trim() {
                "application.name" => cur.app_name = val.to_string(),
                "application.process.binary" => cur.binary = val.to_string(),
                "application.process.id" => cur.process_id = val.parse().ok(),
                _ => {}
            }
        }
    }
    if let Some(id) = cur_id {
        out.insert(id, cur);
    }
    out
}

fn parse_pactl_sink_entries(stdout: &str) -> Vec<PactlSinkEntry> {
    let mut out = Vec::new();
    let mut cur: Option<PactlSinkEntry> = None;

    for raw in stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Sink Input #") {
            if let Some(prev) = cur.take() {
                out.push(prev);
            }
            cur = Some(PactlSinkEntry {
                id: rest.trim().to_string(),
                ..Default::default()
            });
            continue;
        }
        let Some(s) = cur.as_mut() else {
            continue;
        };
        if let Some(v) = line.strip_prefix("Client:") {
            let id = v.trim();
            if !id.is_empty() {
                s.client_id = Some(id.to_string());
            }
        } else if let Some((key, val)) = line.split_once(" = ") {
            let val = val.trim().trim_matches('"');
            match key.trim() {
                "application.name" => s.app_name = val.to_string(),
                "application.process.binary" => s.binary = val.to_string(),
                _ => {}
            }
        }
    }
    if let Some(last) = cur {
        out.push(last);
    }
    out
}

fn pactl_entry_is_wallpaper(
    s: &PactlSinkEntry,
    clients: &HashMap<String, PactlClientEntry>,
    engine_pids: &[i32],
) -> bool {
    let client = s.client_id.as_deref().and_then(|id| clients.get(id));
    let app = format!(
        "{} {}",
        s.app_name,
        client.map(|c| c.app_name.as_str()).unwrap_or("")
    )
    .to_ascii_lowercase();
    let bin = format!(
        "{} {}",
        s.binary,
        client.map(|c| c.binary.as_str()).unwrap_or("")
    )
    .to_ascii_lowercase();
    if app.contains("linux-wallpaperengine")
        || bin.contains("linux-wallpaperengine")
        || app.contains("mpvpaper")
        || bin.contains("mpvpaper")
    {
        return true;
    }
    client
        .and_then(|c| c.process_id)
        .map(|pid| engine_pids.contains(&pid))
        .unwrap_or(false)
}

/// Returns sink-input IDs owned by the live wallpaper engines. Ownership is
/// resolved through `pactl list clients` too: Wallpaper Engine scene videos
/// carrying `mpv` metadata expose `application.name = "mpv"` while their
/// PipeWire client is the `linux-wallpaperengine` process. A plain `mpv`
/// instance (the user's video player) is NOT a wallpaper stream.
pub fn parse_pactl_sink_inputs(
    sink_stdout: &str,
    clients_stdout: &str,
    engine_pids: &[i32],
) -> Vec<String> {
    let clients = parse_pactl_clients(clients_stdout);
    parse_pactl_sink_entries(sink_stdout)
        .into_iter()
        .filter(|s| !s.id.is_empty() && s.id.bytes().all(|b| b.is_ascii_digit()))
        .filter(|s| pactl_entry_is_wallpaper(s, &clients, engine_pids))
        .map(|s| s.id)
        .collect()
}

fn pactl_list(kind: &str) -> Option<String> {
    let out = Command::new("pactl")
        .args(["list", kind])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn pactl_live_sink_input_ids() -> Vec<String> {
    let Some(sinks) = pactl_list("sink-inputs") else {
        return Vec::new();
    };
    let clients = pactl_list("clients").unwrap_or_default();
    let engine_pids = find_matching_pids(|argv| {
        let base = argv0_basename(argv);
        base == "linux-wallpaperengine" || base == "mpvpaper"
    });
    parse_pactl_sink_inputs(&sinks, &clients, &engine_pids)
}

pub fn apply_runtime_volume(vol: u32) {
    let clamped = vol.min(100);
    let vol_arg = format!("{clamped}%");
    for id in pactl_live_sink_input_ids() {
        run_quiet_timeout(
            "pactl",
            &["set-sink-input-volume", &id, &vol_arg],
            Duration::from_millis(400),
        );
    }
}

pub fn set_live_volume(vol: u32) {
    let clamped = vol.min(100);
    let cfg_path = get_config_file();
    if cfg_path.is_file() {
        let mut cfg = load_live_config();
        cfg.volume = clamped;
        save_live_config(&cfg);
    }
    apply_runtime_volume(clamped);
}

pub fn set_runtime_mute(mute: bool) {
    let arg = if mute { "1" } else { "0" };
    for id in pactl_live_sink_input_ids() {
        run_quiet_timeout(
            "pactl",
            &["set-sink-input-mute", &id, arg],
            Duration::from_millis(400),
        );
    }
}

pub fn set_live_mute(mute: bool) {
    let cfg_path = get_config_file();
    if cfg_path.is_file() {
        let mut cfg = load_live_config();
        cfg.silent = mute;
        save_live_config(&cfg);
    }
    set_runtime_mute(mute);
}

pub(crate) fn parse_libraryfolders_vdf_paths(content: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for line in content.lines() {
        let mut iter = line.split('"');
        let _prefix = iter.next();
        while let Some(key) = iter.next() {
            let Some(sep) = iter.next() else {
                break;
            };
            if key.eq_ignore_ascii_case("path") && sep.trim().is_empty() {
                if let Some(val) = iter.next() {
                    let raw = val.replace("\\\\", "/");
                    if !raw.is_empty() {
                        let p = PathBuf::from(raw);
                        if !roots.contains(&p) {
                            roots.push(p);
                        }
                    }
                    // Consume trailing delimiter outside quotes before next key
                    let _ = iter.next();
                }
            }
        }
    }
    roots
}

fn find_steam_library_roots() -> Vec<PathBuf> {
    let home = home_dir();
    let base_candidates = [
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];

    let mut all_candidates = Vec::with_capacity(8);
    all_candidates.extend(base_candidates.iter().cloned());

    // Read libraryfolders.vdf from deduplicated base Steam dirs so symlinked ~/.steam/steam
    // does not re-parse the same VDF or duplicate Workshop directories.
    for base in dedup_existing_dirs(&base_candidates) {
        let vdf = base.join("steamapps/libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf) {
            all_candidates.extend(parse_libraryfolders_vdf_paths(&content));
        }
    }

    dedup_existing_dirs(&all_candidates)
}

pub fn find_steam_assets_dir() -> Option<PathBuf> {
    for root in find_steam_library_roots() {
        let cand = root.join("steamapps/common/wallpaper_engine/assets");
        if cand.is_dir() {
            return Some(cand);
        }
    }
    for sys in [
        Path::new("/usr/share/linux-wallpaperengine/assets"),
        Path::new("/opt/linux-wallpaperengine/assets"),
    ] {
        if sys.is_dir() {
            return Some(sys.to_path_buf());
        }
    }
    None
}

/// Patches Steam's `common_softblending.h` so `linux-wallpaperengine`'s `#include`-hoisting
/// shader preprocessor does not fail with `'SOFTBLEND_DEPTH_SAMPLER' : undeclared identifier`
/// on `genericparticle`, `genericropeparticle`, `generic4`, and `billboard4` scenes.
pub(crate) fn patch_common_softblending_h(src: &str) -> String {
    if src.contains("defined(SOFTBLEND_DEPTH_SAMPLER)") || !src.contains("SOFTBLEND_DEPTH_SAMPLER") {
        return src.to_string();
    }
    let Some(fn_pos) = src.find("ComputeSoftBlend") else {
        return src.to_string();
    };
    let Some(open_rel) = src[fn_pos..].find('{') else {
        return src.to_string();
    };
    let open_idx = fn_pos + open_rel;
    let mut depth = 0usize;
    let mut close_idx = None;
    for (offset, ch) in src[open_idx..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_idx = Some(open_idx + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close_idx) = close_idx else {
        return src.to_string();
    };

    let head = &src[..=open_idx];
    let body = &src[open_idx + 1..close_idx];
    let tail = &src[close_idx..];
    format!(
        "{head}\n#if defined(SOFTBLEND_DEPTH_SAMPLER){body}#else\n\treturn 1.0;\n#endif\n{tail}"
    )
}

/// Guards `#if RIMLIGHTING` in `common_pbr.h` / `common_pbr_2.h` against hoisted `#include`s
/// where `RIM_LIGHTING_EXPONENT` / `RIM_LIGHTING_AMOUNT` are defined later in the shader.
pub(crate) fn patch_common_pbr_h(src: &str) -> String {
    if !src.contains("RIM_LIGHTING_EXPONENT") || src.contains("defined(RIM_LIGHTING_EXPONENT)") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 128);
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed == "#if RIMLIGHTING" {
            out.push_str("#if RIMLIGHTING && defined(RIM_LIGHTING_EXPONENT) && defined(RIM_LIGHTING_AMOUNT)\n");
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Replaces the unsupported `_rt_FullDepthBuffer` default sampler annotation in
/// particle/soft-blending fragment shaders with `util/white`. `linux-wallpaperengine`'s
/// shader parser scans `uniform sampler2D` defaults even inside `#if SOFTBLENDING` blocks
/// that evaluate to 0 and throws `Cannot resolve texture _rt_FullDepthBuffer`.
pub(crate) fn patch_depth_buffer_sampler(src: &str) -> String {
    if !src.contains("_rt_FullDepthBuffer") {
        return src.to_string();
    }
    src.replace(
        "\"default\":\"_rt_FullDepthBuffer\"",
        "\"default\":\"util/white\"",
    )
    .replace(
        "\"default\": \"_rt_FullDepthBuffer\"",
        "\"default\": \"util/white\"",
    )
}

fn file_mtime_nanos(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Builds a non-destructive hardlink overlay of Steam's Wallpaper Engine `assets/` folder
/// inside `~/.cache/soberano_lwe_assets/`, patching only known shader-header incompatibilities
/// without ever modifying Steam's own files or duplicating disk space.
///
/// Hardlinks (inside real directories) are used instead of symlinks because
/// `linux-wallpaperengine`'s `DirectoryAdapter::physicalPath` canonicalizes paths and rejects
/// symlinks resolving outside `--assets-dir`. Falls back cleanly to `raw_assets` on cross-device
/// Steam libraries.
pub fn prepare_compatible_assets_dir(raw_assets: &Path, cache: &Path) -> PathBuf {
    let raw_shaders = raw_assets.join("shaders");
    if !raw_shaders.is_dir() {
        return raw_assets.to_path_buf();
    }

    let _ = fs::create_dir_all(cache);
    let Ok(raw_meta) = fs::metadata(raw_assets) else {
        return raw_assets.to_path_buf();
    };
    let Ok(cache_meta) = fs::metadata(cache) else {
        return raw_assets.to_path_buf();
    };
    // Hardlinks require same filesystem; on a separate Steam drive fall back cleanly
    if raw_meta.dev() != cache_meta.dev() {
        return raw_assets.to_path_buf();
    }

    let overlay = cache.join("soberano_lwe_assets");
    let overlay_shaders = overlay.join("shaders");
    let sig_file = overlay.join(".soberano_overlay_sig");

    let sb_src = raw_shaders.join("common_softblending.h");
    let pbr_src = raw_shaders.join("common_pbr.h");
    let pbr2_src = raw_shaders.join("common_pbr_2.h");
    let gp_src = raw_shaders.join("genericparticle.frag");
    let grp_src = raw_shaders.join("genericropeparticle.frag");
    let g4_src = raw_shaders.join("generic4.frag");
    let bb4_src = raw_shaders.join("billboard4.frag");
    let sig = format!(
        "v3-hardlink|{}|{}|{}|{}|{}|{}|{}|{}\n",
        raw_assets.display(),
        file_mtime_nanos(&sb_src),
        file_mtime_nanos(&pbr_src),
        file_mtime_nanos(&pbr2_src),
        file_mtime_nanos(&gp_src),
        file_mtime_nanos(&grp_src),
        file_mtime_nanos(&g4_src),
        file_mtime_nanos(&bb4_src),
    );

    if fs::read_to_string(&sig_file).ok().as_deref() == Some(sig.as_str())
        && overlay_shaders.join("common_softblending.h").is_file()
    {
        return overlay;
    }

    // Build cleanly in a staging directory and swap into place atomically
    let staging = cache.join(format!("soberano_lwe_assets.tmp.{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    if fs::create_dir_all(&staging).is_err() {
        return raw_assets.to_path_buf();
    }

    for entry in WalkDir::new(raw_assets).into_iter().filter_map(|e| e.ok()) {
        let src = entry.path();
        let Ok(rel) = src.strip_prefix(raw_assets) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let dst = staging.join(rel);
        if entry.file_type().is_dir() {
            if fs::create_dir_all(&dst).is_err() {
                let _ = fs::remove_dir_all(&staging);
                return raw_assets.to_path_buf();
            }
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let rel_str = rel.to_string_lossy();
        match rel_str.as_ref() {
            "shaders/common_softblending.h" => {
                if let Ok(raw) = fs::read_to_string(src) {
                    if fs::write(&dst, patch_common_softblending_h(&raw)).is_err() {
                        let _ = fs::remove_dir_all(&staging);
                        return raw_assets.to_path_buf();
                    }
                    continue;
                }
            }
            "shaders/common_pbr.h" | "shaders/common_pbr_2.h" => {
                if let Ok(raw) = fs::read_to_string(src) {
                    if fs::write(&dst, patch_common_pbr_h(&raw)).is_err() {
                        let _ = fs::remove_dir_all(&staging);
                        return raw_assets.to_path_buf();
                    }
                    continue;
                }
            }
            "shaders/genericparticle.frag"
            | "shaders/genericropeparticle.frag"
            | "shaders/generic4.frag"
            | "shaders/billboard4.frag" => {
                if let Ok(raw) = fs::read_to_string(src) {
                    if fs::write(&dst, patch_depth_buffer_sampler(&raw)).is_err() {
                        let _ = fs::remove_dir_all(&staging);
                        return raw_assets.to_path_buf();
                    }
                    continue;
                }
            }
            _ => {}
        }

        if fs::hard_link(src, &dst).is_err() {
            let _ = fs::remove_dir_all(&staging);
            return raw_assets.to_path_buf();
        }
    }

    atomic_write_string(&staging.join(".soberano_overlay_sig"), &sig);
    let _ = fs::remove_dir_all(&overlay);
    if fs::rename(&staging, &overlay).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return raw_assets.to_path_buf();
    }
    overlay
}

pub fn find_workshop_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut candidates = Vec::new();

    // 1. Default & secondary Steam libraries (native + Flatpak + libraryfolders.vdf)
    for root in find_steam_library_roots() {
        candidates.push(root.join("steamapps/workshop/content/431960"));
    }

    // 2. User custom live wallpaper directory
    let user_live = home.join("wallpapers/live");
    let _ = fs::create_dir_all(&user_live);
    candidates.push(user_live);

    // 3. Wallpaper Animator custom/downloaded directories (if present)
    candidates.push(home.join(".local/share/wallpaper-animator/wallpapers"));
    candidates.push(home.join(".local/share/wallpaper-animator/downloads"));
    candidates.push(home.join(".local/share/wallpaper-animator/library"));

    dedup_existing_dirs(&candidates)
}

fn systemd_unit_needs_cleanup(unit: &str) -> bool {
    let Ok(out) = Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    let state = String::from_utf8_lossy(&out.stdout);
    let trimmed = state.trim();
    !matches!(trimmed, "inactive" | "")
}

fn batch_units_need_cleanup(units: &[&str]) -> Vec<bool> {
    let mut args = vec!["--user", "show", "--property=ActiveState", "--value"];
    args.extend_from_slice(units);
    let Ok(out) = Command::new("systemctl")
        .args(&args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return vec![false; units.len()];
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let states: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    units
        .iter()
        .enumerate()
        .map(|(i, _)| {
            states
                .get(i)
                .map(|s| !matches!(*s, "inactive" | ""))
                .unwrap_or(false)
        })
        .collect()
}

fn stop_live_units_and_procs() {
    // During a rotation tick this process belongs to the rotator unit; leave
    // the worker alive so it can continue ticking after the wallpaper swap.
    let rotation_tick = env::var("SOBERANO_ROTATION_TICK").ok().as_deref() == Some("1");
    let query_units = [
        "soberano-wallpaper-watcher",
        "soberano-livewallpaper",
        "soberano-wallpaper-rotator",
    ];
    let unit_busy = batch_units_need_cleanup(&query_units);
    let watcher_unit = unit_busy.first().copied().unwrap_or(false);
    let live_unit = unit_busy.get(1).copied().unwrap_or(false);
    let rotator_unit = unit_busy.get(2).copied().unwrap_or(false);

    if !rotation_tick && rotator_unit {
        stop_playlist_rotator_unit();
    }

    let watcher_alive = !find_matching_pids(|argv| {
        argv0_basename(argv).starts_with("soberano-wallpaper-watcher")
    })
    .is_empty();
    if watcher_alive {
        kill_watcher_procs();
    }
    if watcher_unit {
        run_quiet("systemctl", &["--user", "stop", "soberano-wallpaper-watcher"]);
        run_quiet(
            "systemctl",
            &["--user", "reset-failed", "soberano-wallpaper-watcher"],
        );
    }

    let lwe_alive = is_proc_running_by_name("linux-wallpaperengine");
    let mpv_alive = is_proc_running_by_name("mpvpaper");

    if lwe_alive || mpv_alive {
        // The supervisor freezes engines with SIGSTOP for pause rules; thaw before
        // SIGTERM so EGL/PipeWire/CEF can shut down cleanly, then bound the wait.
        if lwe_alive {
            kill_procs_by_name("linux-wallpaperengine", SIGCONT);
            kill_procs_by_name("linux-wallpaperengine", SIGTERM);
        }
        if mpv_alive {
            kill_procs_by_name("mpvpaper", SIGCONT);
            kill_procs_by_name("mpvpaper", SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_millis(300);
        while Instant::now() < deadline
            && (is_proc_running_by_name("linux-wallpaperengine")
                || is_proc_running_by_name("mpvpaper"))
        {
            thread::sleep(Duration::from_millis(25));
        }
        if is_proc_running_by_name("linux-wallpaperengine") {
            kill_procs_by_name("linux-wallpaperengine", SIGKILL);
        }
        if is_proc_running_by_name("mpvpaper") {
            kill_procs_by_name("mpvpaper", SIGKILL);
        }
    }

    if live_unit {
        run_quiet("systemctl", &["--user", "stop", "soberano-livewallpaper"]);
        run_quiet(
            "systemctl",
            &["--user", "reset-failed", "soberano-livewallpaper"],
        );
    }
}

fn refresh_adaptive_shader(dotfiles: &Path) {
    let theme_bin = dotfiles.join("scripts/soberano-theme-rs");
    if theme_bin.is_file() {
        run_quiet(&theme_bin.to_string_lossy(), &["shader", "refresh"]);
        return;
    }
    let shader_sh = dotfiles.join("config/hypr/scripts/shader-manager.sh");
    if shader_sh.is_file() {
        run_quiet("bash", &[&shader_sh.to_string_lossy(), "refresh"]);
    }
}

pub fn apply_static_wallpaper(img: &Path) -> Result<(), String> {
    if !img.is_file() {
        return Err(format!("Wallpaper não encontrado: {}", img.display()));
    }
    cancel_live_try_on();
    let dotfiles = dotfiles_dir();
    let cache = dirs_or_home_cache();
    let state_file = cache.join("soberano_wallpaper.txt");
    let live_state = cache.join("soberano_livewallpaper.state");
    let scheme_file = cache.join("soberano_matugen_scheme.txt");
    let contrast_file = cache.join("soberano_matugen_contrast.txt");

    let img_str = img.to_string_lossy().into_owned();
    atomic_write_string(&state_file, &format!("{img_str}\n"));
    // Supersede any in-flight live wallpaper transition so it does not stop awww-daemon
    atomic_write_string(&live_req_file(&cache), &format!("{}\n", next_req_token("static")));

    // Terminate any previous live wallpaper engines and matugen
    stop_live_units_and_procs();
    let _ = fs::remove_file(&live_state);
    kill_procs_by_name("matugen", SIGTERM);

    // Re-enable Wayle static wallpaper backend and ensure awww-daemon is active
    // without spawning systemctl on the 99% warm path where awww-daemon is already alive.
    let engine_re_enabled = update_wayle_engine_enabled(&dotfiles, true);
    if !is_proc_running_by_name("awww-daemon") {
        run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);
        if !is_proc_running_by_name("awww-daemon") && command_exists("awww-daemon") {
            let _ = Command::new("awww-daemon")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            thread::sleep(Duration::from_millis(120));
        }
    }
    if engine_re_enabled
        && run_quiet("systemctl", &["--user", "is-active", "--quiet", "wayle.service"])
    {
        run_quiet("systemctl", &["--user", "restart", "--no-block", "wayle.service"]);
    }

    // Persist path in Wayle config.toml
    update_wayle_config_wallpaper(&dotfiles, img);

    // Run smooth 144 FPS wallpaper transition via awww CONCURRENTLY with Matugen
    // palette extraction so visual transition starts immediately with zero serial wait.
    let awww_img = img_str.clone();
    let awww_handle = thread::spawn(move || {
        run_quiet(
            "awww",
            &[
                "img",
                &awww_img,
                "--transition-type",
                "grow",
                "--transition-fps",
                "144",
            ],
        );
    });

    // Synchronous Matugen color extraction
    let scheme = fs::read_to_string(&scheme_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "vibrant".to_string());

    let bundle_apply = env::var("SOBERANO_BUNDLE_APPLY").unwrap_or_default() == "1";
    let current_is_light = current_light_mode_active(&cache);
    // A theme bundle keeps the theme's designed light/dark polarity; a manual
    // wallpaper change follows the image brightness instead of staying white on
    // a dark wallpaper (and vice versa).
    let auto_light = if bundle_apply {
        None
    } else {
        image_prefers_light_palette(img)
    };
    let palette_is_light = auto_light.unwrap_or(current_is_light);
    let contrast = if !bundle_apply {
        atomic_write_string(&contrast_file, "0.05\n");
        "0.05".to_string()
    } else {
        fs::read_to_string(&contrast_file)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "0.05".to_string())
    };

    let scheme_arg = format!("scheme-{scheme}");
    let mode_flag = if palette_is_light { "light" } else { "dark" };
    let mut palette_applied = false;
    if let Ok(out) = Command::new("matugen")
        .args([
            "image",
            &img_str,
            "--source-color-index",
            "0",
            "-t",
            &scheme_arg,
            "-m",
            mode_flag,
            "--prefer",
            MATUGEN_PREFER,
            "--contrast",
            &contrast,
            "-j",
            "hex",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() && !out.stdout.is_empty() {
            let json_path = cache.join("wayle/matugen-colors.json");
            if let Some(parent) = json_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            atomic_write_string(&json_path, &String::from_utf8_lossy(&out.stdout));
            palette_applied = true;
        }
    }
    if palette_applied
        && !bundle_apply
        && auto_light.is_some()
        && palette_is_light != current_is_light
    {
        sync_palette_polarity(&dotfiles, &cache, palette_is_light);
    }
    let bar_bin = dotfiles.join("scripts/soberano-bar-rs");
    if bar_bin.is_file() {
        run_quiet(&bar_bin.to_string_lossy(), &["reload"]);
    }

    let _ = awww_handle.join();

    // When invoked as part of a full soberano-theme-rs bundle apply, the caller
    // writes the exact theme shader and emits the unified theme notification itself.
    if !bundle_apply {
        refresh_adaptive_shader(&dotfiles);
        let base = img
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("wallpaper");
        notify(
            "low",
            "Soberano",
            "󰸉 Wallpaper & Matugen",
            &format!("{base} ({scheme})"),
        );
    }
    Ok(())
}

pub fn list_static_wallpapers(wall_dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if !wall_dir.is_dir() {
        return files;
    }
    for entry in WalkDir::new(wall_dir)
        .max_depth(2)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                let low = ext.to_ascii_lowercase();
                if matches!(low.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                    files.push(p.to_path_buf());
                }
            }
        }
    }
    files.sort();
    files
}

fn random_index(len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let mut buf = [0u8; 8];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            return (u64::from_le_bytes(buf) as usize) % len;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mix = nanos ^ ((std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    (mix as usize) % len
}

pub fn apply_random_wallpaper() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let files = list_static_wallpapers(&wall_dir);
    if files.is_empty() {
        return Err(format!(
            "Nenhum wallpaper encontrado em {}",
            wall_dir.display()
        ));
    }
    let current = fs::read_to_string(dirs_or_home_cache().join("soberano_wallpaper.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()));

    let mut idx = random_index(files.len());
    if files.len() > 1 && current.as_ref() == Some(&files[idx]) {
        idx = (idx + 1) % files.len();
    }
    apply_static_wallpaper(&files[idx])
}

pub fn restore_static_wallpaper() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let state_file = dirs_or_home_cache().join("soberano_wallpaper.txt");
    let default_img = wall_dir.join("Anime-City-Night.webp");

    let mut saved = fs::read_to_string(&state_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_img.clone());

    // Heal stale paths after PNG/JPG -> WebP migration
    if !saved.is_file() {
        let webp_cand = saved.with_extension("webp");
        if webp_cand.is_file() {
            saved = webp_cand;
        }
    }
    if !saved.is_file() && default_img.is_file() {
        saved = default_img;
    }
    if !saved.is_file() {
        if let Some(first) = list_static_wallpapers(&wall_dir).into_iter().next() {
            saved = first;
        }
    }
    if saved.is_file() {
        apply_static_wallpaper(&saved)
    } else {
        Ok(())
    }
}

pub fn run_fuzzel_dmenu(args: &[&str], lines: &[String]) -> Option<String> {
    let launcher = dotfiles_dir().join("scripts/soberano-launcher-rs");
    let bin = if launcher.is_file() {
        launcher.to_string_lossy().into_owned()
    } else {
        "fuzzel".to_string()
    };
    let mut child = Command::new(&bin)
        .arg("--dmenu")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = lines.join("\n") + "\n";
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}

pub fn fuzzel_static_menu() -> Result<(), String> {
    let wall_dir = dotfiles_dir().join("wallpapers");
    let state_file = dirs_or_home_cache().join("soberano_wallpaper.txt");
    let current_base = fs::read_to_string(&state_file)
        .ok()
        .and_then(|s| {
            Path::new(s.trim())
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let files = list_static_wallpapers(&wall_dir);
    let mut options = vec!["󰒝  [Aleatório / Random Wallpaper]".to_string()];
    let mut file_map: HashMap<String, PathBuf> = HashMap::new();

    for f in files {
        let rel = f
            .strip_prefix(&wall_dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .into_owned();
        let is_cur = !current_base.is_empty()
            && f.file_name().and_then(|s| s.to_str()) == Some(current_base.as_str());
        if is_cur {
            options.push(format!("👉 {rel}"));
        } else {
            options.push(format!("   {rel}"));
        }
        file_map.insert(rel, f);
    }

    let Some(chosen) = run_fuzzel_dmenu(&["-p", "󰸉 Wallpaper ❯ ", "-w", "52", "-l", "14"], &options)
    else {
        return Ok(());
    };

    if chosen.contains("Aleatório") {
        return apply_random_wallpaper();
    }
    let clean_rel = chosen
        .strip_prefix("👉 ")
        .or_else(|| chosen.strip_prefix("   "))
        .unwrap_or(&chosen);
    if let Some(target) = file_map.get(clean_rel) {
        if target.is_file() {
            return apply_static_wallpaper(target);
        }
    }
    Ok(())
}

fn read_json_string_field(path: &Path, field: &str) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get(field)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn resolve_live_target(raw: &str) -> PathBuf {
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        for ws_dir in find_workshop_dirs() {
            let cand = ws_dir.join(raw);
            if cand.is_dir() {
                return cand;
            }
        }
    }
    PathBuf::from(raw)
}

fn detect_wa_video(target: &Path) -> Option<PathBuf> {
    if target.is_dir() {
        for name in ["video.mp4", "video.webm"] {
            let cand = target.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    } else if target.is_file() {
        if let Some(ext) = target.extension().and_then(|s| s.to_str()) {
            let low = ext.to_ascii_lowercase();
            let has_project_json = target
                .parent()
                .map(|p| p.join("project.json").is_file())
                .unwrap_or(false);
            if matches!(low.as_str(), "mp4" | "webm" | "mkv") && !has_project_json {
                return Some(target.to_path_buf());
            }
        }
    }
    None
}

fn is_video_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp4" | "webm" | "mkv" | "mov" | "avi"
            )
        })
        .unwrap_or(false)
}

fn is_static_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .unwrap_or(false)
}

/// Pure-CPU average Rec.709 luminance via gdk-pixbuf (no display server required).
/// Returns `None` when the image cannot be decoded or has no readable pixels.
pub(crate) fn image_mean_luminance(path: &Path) -> Option<f64> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 32, 32, true).ok()?;
    let w = pb.width().max(0) as usize;
    let h = pb.height().max(0) as usize;
    let n_ch = pb.n_channels().max(0) as usize;
    let stride = pb.rowstride().max(0) as usize;
    if w == 0 || h == 0 || n_ch < 3 || stride < w * n_ch {
        return None;
    }
    // SAFETY: gdk_pixbuf owns a contiguous buffer of at least `h * stride` readable bytes.
    let pixels = unsafe { pb.pixels() };
    let mut sum = 0.0_f64;
    let mut count = 0_u64;
    for y in 0..h {
        let row_off = y * stride;
        for x in 0..w {
            let idx = row_off + x * n_ch;
            if idx + 2 >= pixels.len() {
                break;
            }
            let r = pixels[idx] as f64 / 255.0;
            let g = pixels[idx + 1] as f64 / 255.0;
            let b = pixels[idx + 2] as f64 / 255.0;
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            count += 1;
        }
    }
    (count > 0).then_some(sum / count as f64)
}

/// Mean-luma threshold shared with the adaptive light/dark UI grammar.
/// Wallpapers brighter than this prefer a light surface; darker ones prefer a dark surface.
const LIGHT_IMAGE_LUMA_THRESHOLD: f64 = 0.45;
const FRAME_MIN_USABLE_LUMA: f64 = 0.04;

pub(crate) fn classify_image_lightness(luma: f64) -> bool {
    luma > LIGHT_IMAGE_LUMA_THRESHOLD
}

/// Auto polarity for user-initiated wallpaper changes: dark images -> dark surfaces,
/// light images -> light surfaces. `None` means decode failed; caller keeps current polarity.
pub(crate) fn image_prefers_light_palette(path: &Path) -> Option<bool> {
    image_mean_luminance(path).map(classify_image_lightness)
}

/// Rejects black fade-in frames (mean luma < 4%) that trigger Matugen's #00daf1 fallback.
pub(crate) fn is_frame_usable(path: &Path) -> bool {
    matches!(
        image_mean_luminance(path),
        Some(luma) if luma >= FRAME_MIN_USABLE_LUMA
    )
}

pub(crate) fn is_matugen_black_fallback(json_out: &str) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_out) else {
        return false;
    };
    let primary = val
        .pointer("/colors/primary/dark/color")
        .or_else(|| val.pointer("/colors/primary/default/color"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let surface = val
        .pointer("/colors/surface/dark/color")
        .or_else(|| val.pointer("/colors/surface/default/color"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    primary.eq_ignore_ascii_case("#00daf1") && surface.eq_ignore_ascii_case("#091517")
}

/// Matugen 4.x only accepts `--prefer` values `darkness | lightness | saturation |
/// less-saturation | value | closest-to-fallback`. An unsupported token (the former
/// `dominant`) makes matugen exit before rendering templates or JSON, leaving the
/// bar/GTK/HUD stuck on the previous palette for live Wallpaper Engine scenes.
const MATUGEN_PREFER: &str = "saturation";

fn current_light_mode_active(cache: &Path) -> bool {
    fs::read_to_string(cache.join("soberano_matugen_light.txt"))
        .ok()
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn gtk_theme_for_polarity(is_light: bool) -> &'static str {
    if is_light {
        if Path::new("/usr/share/themes/adw-gtk3").is_dir()
            || home_dir().join(".local/share/themes/adw-gtk3").is_dir()
        {
            "adw-gtk3"
        } else {
            "Adwaita"
        }
    } else if Path::new("/usr/share/themes/adw-gtk3-dark").is_dir()
        || home_dir().join(".local/share/themes/adw-gtk3-dark").is_dir()
    {
        "adw-gtk3-dark"
    } else {
        "Adwaita-dark"
    }
}

fn upsert_ini_key(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(ToString::to_string).collect();
    let mut found = false;
    for line in &mut lines {
        let trimmed = line.trim();
        if let Some(after) = trimmed.strip_prefix(key) {
            if after.trim_start().starts_with('=') {
                *line = format!("{key}={value}");
                found = true;
                break;
            }
        }
    }
    if !found {
        lines.push(format!("{key}={value}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn read_ini_key(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(after) = trimmed.strip_prefix(key) {
            let after = after.trim_start();
            if let Some(val) = after.strip_prefix('=') {
                return Some(val.trim().to_string());
            }
        }
    }
    None
}

/// Keeps GTK3/GTK4 chrome (adw-gtk3, settings.ini, gsettings) aligned with the
/// auto-selected Matugen polarity after a user wallpaper change.
fn ensure_gtk_polarity(is_light: bool) {
    let cfg_dir = dirs_or_home_config();
    let gtk_theme = gtk_theme_for_polarity(is_light);
    let prefer_dark = if is_light { "0" } else { "1" };
    let color_scheme = if is_light { "prefer-light" } else { "prefer-dark" };
    for sub in ["gtk-3.0", "gtk-4.0"] {
        let dir = cfg_dir.join(sub);
        let _ = fs::create_dir_all(&dir);
        let css_path = dir.join("gtk.css");
        let cur_css = fs::read_to_string(&css_path).unwrap_or_default();
        let mut next_css = cur_css.clone();
        if !next_css.contains("colors.css") {
            next_css = if next_css.trim().is_empty() {
                "@import url(\"colors.css\");\n".to_string()
            } else {
                format!("@import url(\"colors.css\");\n{next_css}")
            };
        }
        if !next_css.contains("soberano-theme.css") {
            if !next_css.ends_with('\n') && !next_css.is_empty() {
                next_css.push('\n');
            }
            next_css.push_str("@import url(\"soberano-theme.css\");\n");
        }
        if next_css != cur_css || !css_path.is_file() {
            let _ = fs::write(&css_path, next_css);
        }

        let ini_path = dir.join("settings.ini");
        let cur_ini = fs::read_to_string(&ini_path).unwrap_or_default();
        let base_ini = if cur_ini.trim().is_empty() {
            "[Settings]\n".to_string()
        } else {
            cur_ini.clone()
        };
        let next_ini = upsert_ini_key(&base_ini, "gtk-application-prefer-dark-theme", prefer_dark);
        let next_ini = upsert_ini_key(&next_ini, "gtk-theme-name", gtk_theme);
        if next_ini != cur_ini || !ini_path.is_file() {
            let _ = fs::write(&ini_path, next_ini);
        }
    }

    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "color-scheme", color_scheme],
    );
    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "gtk-theme", gtk_theme],
    );
    let has_wayland = env::var("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    if has_wayland {
        let bounce = if is_light { "Adwaita" } else { "Adwaita-dark" };
        if gtk_theme != bounce {
            run_quiet(
                "gsettings",
                &["set", "org.gnome.desktop.interface", "gtk-theme", bounce],
            );
            run_quiet(
                "gsettings",
                &["set", "org.gnome.desktop.interface", "gtk-theme", gtk_theme],
            );
        }
    }
}

fn mapped_icon_theme(current: &str, is_light: bool) -> Option<&'static str> {
    let target = match (is_light, current.trim()) {
        (true, "Papirus-Dark") => "Papirus-Light",
        (false, "Papirus-Light") => "Papirus-Dark",
        _ => return None,
    };
    let exists = Path::new("/usr/share/icons").join(target).is_dir()
        || home_dir().join(".local/share/icons").join(target).is_dir();
    exists.then_some(target)
}

fn sync_icon_theme_for_polarity(dotfiles: &Path, is_light: bool) {
    let cfg_dir = dirs_or_home_config();
    let ini_dir = cfg_dir.join("gtk-4.0");
    let cur_ini = fs::read_to_string(ini_dir.join("settings.ini")).unwrap_or_default();
    let Some(current) = read_ini_key(&cur_ini, "gtk-icon-theme-name") else {
        return;
    };
    let Some(target) = mapped_icon_theme(&current, is_light) else {
        return;
    };
    for sub in ["gtk-3.0", "gtk-4.0"] {
        let ini_path = cfg_dir.join(sub).join("settings.ini");
        let cur = fs::read_to_string(&ini_path).unwrap_or_default();
        if cur.trim().is_empty() {
            continue;
        }
        let next = upsert_ini_key(&cur, "gtk-icon-theme-name", target);
        if next != cur {
            let _ = fs::write(&ini_path, next);
        }
    }
    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "icon-theme", target],
    );
    let fuzzel_cfg = dotfiles.join("config/fuzzel/fuzzel.ini");
    if let Ok(cur) = fs::read_to_string(&fuzzel_cfg) {
        let next = upsert_ini_key(&cur, "icon-theme", target);
        if next != cur {
            let _ = fs::write(&fuzzel_cfg, next);
        }
    }
}

/// Persists the auto-selected light/dark polarity across every consumer:
/// Matugen marker (all Rust UIs), Wayle config (bar), GTK chrome and Papirus icons.
fn sync_palette_polarity(dotfiles: &Path, cache: &Path, is_light: bool) {
    atomic_write_string(
        &cache.join("soberano_matugen_light.txt"),
        if is_light { "true\n" } else { "false\n" },
    );
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(content) = fs::read_to_string(&wayle_cfg) {
        let updated = replace_wayle_matugen_light_toml(&content, is_light);
        if updated != content {
            let _ = fs::write(&wayle_cfg, updated);
        }
    }
    ensure_gtk_polarity(is_light);
    sync_icon_theme_for_polarity(dotfiles, is_light);
}

fn matugen_would_fallback_black(img: &Path, scheme_arg: &str, contrast: &str, mode_flag: &str) -> bool {
    let img_str = img.to_string_lossy().into_owned();
    let Ok(out) = Command::new("matugen")
        .args([
            "image",
            &img_str,
            "--source-color-index",
            "0",
            "-t",
            scheme_arg,
            "-m",
            mode_flag,
            "--prefer",
            MATUGEN_PREFER,
            "--contrast",
            contrast,
            "--dry-run",
            "-j",
            "hex",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    is_matugen_black_fallback(&String::from_utf8_lossy(&out.stdout))
}

pub(crate) fn find_live_video_source(target: &Path, wa_video: Option<&Path>) -> Option<PathBuf> {
    if let Some(v) = wa_video {
        if v.is_file() {
            return Some(v.to_path_buf());
        }
    }
    if target.is_file() && is_video_ext(target) {
        return Some(target.to_path_buf());
    }
    if target.is_dir() {
        if let Some(rel) = read_json_string_field(&target.join("project.json"), "file") {
            let cand = target.join(rel);
            if cand.is_file() && is_video_ext(&cand) {
                return Some(cand);
            }
        }
        if let Ok(entries) = fs::read_dir(target) {
            let mut vids: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_video_ext(p))
                .collect();
            vids.sort();
            if let Some(first) = vids.into_iter().next() {
                return Some(first);
            }
        }
    }
    None
}

fn extract_video_frame(video: &Path, out_png: &Path) -> bool {
    let vid_s = video.to_string_lossy().into_owned();
    let out_s = out_png.to_string_lossy().into_owned();
    if let Some(p) = out_png.parent() {
        let _ = fs::create_dir_all(p);
    }

    if command_exists("ffmpeg") {
        // Try representative timestamps past black fade-ins, then thumbnail filter
        let attempts: &[&[&str]] = &[
            &["-y", "-loglevel", "error", "-ss", "5", "-i", &vid_s, "-frames:v", "1", "-vf", "scale=640:-1", &out_s],
            &["-y", "-loglevel", "error", "-ss", "2", "-i", &vid_s, "-frames:v", "1", "-vf", "scale=640:-1", &out_s],
            &["-y", "-loglevel", "error", "-i", &vid_s, "-vf", "thumbnail=24,scale=640:-1", "-frames:v", "1", &out_s],
        ];
        for args in attempts {
            let _ = fs::remove_file(out_png);
            if run_quiet("timeout", &[&["8", "ffmpeg"][..], args].concat()) && is_frame_usable(out_png) {
                return true;
            }
        }
    }

    if command_exists("ffmpegthumbnailer") {
        let _ = fs::remove_file(out_png);
        if run_quiet(
            "timeout",
            &["8", "ffmpegthumbnailer", "-i", &vid_s, "-o", &out_s, "-s", "640", "-t", "25%"],
        ) && is_frame_usable(out_png)
        {
            return true;
        }
    }
    let _ = fs::remove_file(out_png);
    false
}

fn extract_gif_midframe(gif: &Path, out_png: &Path) -> bool {
    let gif_s = gif.to_string_lossy().into_owned();
    let out_s = out_png.to_string_lossy().into_owned();
    if let Some(p) = out_png.parent() {
        let _ = fs::create_dir_all(p);
    }

    if command_exists("ffmpeg") {
        let _ = fs::remove_file(out_png);
        if run_quiet(
            "timeout",
            &[
                "6",
                "ffmpeg",
                "-y",
                "-loglevel",
                "error",
                "-i",
                &gif_s,
                "-vf",
                "thumbnail=24,scale=512:-1",
                "-frames:v",
                "1",
                &out_s,
            ],
        ) && is_frame_usable(out_png)
        {
            return true;
        }
    }
    if command_exists("magick") {
        let _ = fs::remove_file(out_png);
        let gif_mid = format!("{gif_s}[50%]");
        if run_quiet("timeout", &["6", "magick", &gif_mid, &out_s]) && is_frame_usable(out_png) {
            return true;
        }
    }
    let _ = fs::remove_file(out_png);
    false
}

fn cached_palette_frame_path(cache: &Path, item_id: &str) -> PathBuf {
    let safe_id: String = item_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    cache
        .join("soberano_thumbnails")
        .join(format!("palette_{safe_id}.png"))
}

pub(crate) fn is_png_complete(path: &Path) -> bool {
    const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    const PNG_IEND: [u8; 12] = [
        0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let Ok(len) = f.metadata().map(|m| m.len()) else {
        return false;
    };
    if len < (PNG_SIG.len() + PNG_IEND.len()) as u64 {
        return false;
    }
    let mut head = [0u8; 8];
    if f.read_exact(&mut head).is_err() || head != PNG_SIG {
        return false;
    }
    let mut tail = [0u8; 12];
    if f.seek(SeekFrom::End(-(PNG_IEND.len() as i64))).is_err()
        || f.read_exact(&mut tail).is_err()
    {
        return false;
    }
    tail == PNG_IEND
}

pub(crate) fn is_live_target_current(state_file: &Path, expected_target: &str) -> bool {
    fs::read_to_string(state_file)
        .ok()
        .map(|s| s.trim() == expected_target)
        .unwrap_or(false)
}

fn find_project_static_image(target: &Path) -> Option<PathBuf> {
    if !target.is_dir() {
        return None;
    }
    let rel = read_json_string_field(&target.join("project.json"), "file")?;
    let cand = target.join(rel);
    if cand.is_file() && is_static_image_ext(&cand) && is_frame_usable(&cand) {
        Some(cand)
    } else {
        None
    }
}

/// Resolves a representative palette image for a live wallpaper WITHOUT ever spawning
/// a secondary `linux-wallpaperengine` window. Scene framebuffer screenshots are taken
/// silently by the real `--screen-root` background instance itself.
fn resolve_live_palette_image_offline(
    target: &Path,
    wa_video: Option<&Path>,
    item_id: &str,
    cache: &Path,
) -> Option<PathBuf> {
    let cached_frame = cached_palette_frame_path(cache, item_id);

    // 1. Reuse already-verified extracted real frame (from ffmpeg or background --screenshot)
    if cached_frame.is_file() && is_frame_usable(&cached_frame) {
        return Some(cached_frame);
    }

    // 2. Real frame from video source (Workshop mp4/webm or Wallpaper Animator video)
    if let Some(vid) = find_live_video_source(target, wa_video) {
        if extract_video_frame(&vid, &cached_frame) {
            return Some(cached_frame);
        }
    }

    // 3. Static full-res image declared in project.json ("file": "bg.jpg")
    if let Some(img) = find_project_static_image(target) {
        return Some(img);
    }

    // 4. High-res static preview images (skipping animated GIFs)
    let hires_preview = cache
        .join("soberano_thumbnails")
        .join(format!("hires_{item_id}.jpg"));
    if hires_preview.is_file() && is_frame_usable(&hires_preview) {
        return Some(hires_preview);
    }
    if target.is_dir() {
        for cand in [
            "thumb.jpg",
            "image.png",
            "preview.jpg",
            "preview.png",
            "preview.webp",
        ] {
            let p = target.join(cand);
            if p.is_file() && is_frame_usable(&p) {
                return Some(p);
            }
        }
        // 5. Last resort: extract representative non-black mid-frame from preview.gif (never pass raw GIF!)
        let gif = target.join("preview.gif");
        if gif.is_file() && extract_gif_midframe(&gif, &cached_frame) {
            return Some(cached_frame);
        }
    } else if target.is_file() {
        let parent = target.parent().unwrap_or_else(|| Path::new("/"));
        for cand in [
            "thumb.jpg",
            "image.png",
            "preview.jpg",
            "preview.png",
            "preview.webp",
        ] {
            let p = parent.join(cand);
            if p.is_file() && is_frame_usable(&p) {
                return Some(p);
            }
        }
        if is_static_image_ext(target) && is_frame_usable(target) {
            return Some(target.to_path_buf());
        }
    }
    None
}

fn wait_for_background_screenshot(
    cached_frame: &Path,
    state_file: &Path,
    expected_target: &str,
) -> Option<PathBuf> {
    let mut last_len: Option<u64> = None;
    let mut stable_ticks: u8 = 0;

    // Poll up to ~6 seconds for linux-wallpaperengine's detached screenshot thread to finish
    for _ in 0..40 {
        if !is_live_target_current(state_file, expected_target) {
            return None;
        }
        if let Ok(meta) = fs::metadata(cached_frame) {
            let len = meta.len();
            if len >= 32 {
                let complete = is_png_complete(cached_frame);
                if complete || last_len == Some(len) {
                    stable_ticks = stable_ticks.saturating_add(1);
                    if complete || stable_ticks >= 2 {
                        if is_frame_usable(cached_frame) {
                            return Some(cached_frame.to_path_buf());
                        }
                        // Screenshot finished cleanly but captured a black/faded frame: discard & fall back
                        let _ = fs::remove_file(cached_frame);
                        return None;
                    }
                } else {
                    stable_ticks = 0;
                }
                last_len = Some(len);
            }
        }
        thread::sleep(Duration::from_millis(150));
    }
    None
}

pub fn sync_live_palette_async(
    target_str: &str,
    cached_frame: &Path,
    wait_screenshot: bool,
) -> Result<(), String> {
    let dotfiles = dotfiles_dir();
    let cache = dirs_or_home_cache();
    let state_file = cache.join("soberano_livewallpaper.state");
    let scheme_file = cache.join("soberano_matugen_scheme.txt");
    let contrast_file = cache.join("soberano_matugen_contrast.txt");

    if !is_live_target_current(&state_file, target_str) {
        return Ok(());
    }

    let target = resolve_live_target(target_str);
    let wa_video = detect_wa_video(&target);
    let item_id = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("live");

    let mut palette_img = if wait_screenshot {
        wait_for_background_screenshot(cached_frame, &state_file, target_str)
    } else {
        None
    };

    if !is_live_target_current(&state_file, target_str) {
        return Ok(());
    }

    if palette_img.is_none() {
        palette_img =
            resolve_live_palette_image_offline(&target, wa_video.as_deref(), item_id, &cache);
    }

    let Some(prev) = palette_img else {
        return Ok(());
    };
    if !prev.is_file() || !is_live_target_current(&state_file, target_str) {
        return Ok(());
    }

    let scheme = fs::read_to_string(&scheme_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "vibrant".to_string());
    let contrast = fs::read_to_string(&contrast_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.0".to_string());
    let scheme_arg = format!("scheme-{scheme}");

    let current_is_light = current_light_mode_active(&cache);
    // Live wallpaper changes are user-initiated: follow the captured frame's
    // brightness just like a static wallpaper change.
    let auto_light = image_prefers_light_palette(&prev);
    let palette_is_light = auto_light.unwrap_or(current_is_light);
    let mode_flag = if palette_is_light { "light" } else { "dark" };
    if matugen_would_fallback_black(&prev, &scheme_arg, &contrast, mode_flag) {
        return Ok(());
    }
    if !is_live_target_current(&state_file, target_str) {
        return Ok(());
    }

    kill_procs_by_name("matugen", SIGTERM);
    let prev_str = prev.to_string_lossy().into_owned();
    let mut palette_applied = false;
    if let Ok(out) = Command::new("matugen")
        .args([
            "image",
            &prev_str,
            "--source-color-index",
            "0",
            "-t",
            &scheme_arg,
            "-m",
            mode_flag,
            "--prefer",
            MATUGEN_PREFER,
            "--contrast",
            &contrast,
            "-j",
            "hex",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() && !out.stdout.is_empty() {
            if !is_live_target_current(&state_file, target_str) {
                return Ok(());
            }
            let json_path = cache.join("wayle/matugen-colors.json");
            if let Some(parent) = json_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            atomic_write_string(&json_path, &String::from_utf8_lossy(&out.stdout));
            palette_applied = true;
        }
    }
    if palette_applied && auto_light.is_some() && palette_is_light != current_is_light {
        sync_palette_polarity(&dotfiles, &cache, palette_is_light);
    }
    update_wayle_config_wallpaper(&dotfiles, &prev);
    let bar_bin = dotfiles.join("scripts/soberano-bar-rs");
    if bar_bin.is_file() {
        run_quiet(&bar_bin.to_string_lossy(), &["reload"]);
    }
    refresh_adaptive_shader(&dotfiles);
    Ok(())
}

fn spawn_detached_palette_sync(target_str: &str, cached_frame: &Path, wait_screenshot: bool) {
    let wait_flag = if wait_screenshot { "1" } else { "0" };
    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .args([
                "--sync-live-palette",
                target_str,
                &cached_frame.to_string_lossy(),
                wait_flag,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub(crate) fn sanitize_scaling(scaling: &str) -> &str {
    match scaling.trim() {
        "fill" | "fit" | "stretch" | "default" => scaling.trim(),
        _ => "fill",
    }
}

/// Builds the `mpvpaper -o "<options>"` string so video wallpapers honor the
/// same audio, scaling and looping controls as the scene engine.
pub(crate) fn build_mpvpaper_options(cfg: &LiveWallpaperConfig) -> String {
    let mut opts: Vec<String> = vec!["loop".to_string()];
    if cfg.silent {
        opts.push("no-audio".to_string());
    } else {
        opts.push(format!("volume={}", map_perceptual_volume(cfg.volume)));
    }
    match sanitize_scaling(&cfg.scaling) {
        "fill" => opts.push("panscan=1.0".to_string()),
        "fit" => {
            opts.push("panscan=0.0".to_string());
            opts.push("keepaspect=yes".to_string());
        }
        "stretch" => opts.push("keepaspect=no".to_string()),
        _ => {}
    }
    opts.join(" ")
}

pub(crate) struct LweLaunchSpec<'a> {
    pub monitors: &'a [String],
    pub target: &'a str,
    pub cfg: &'a LiveWallpaperConfig,
    pub assets_dir: Option<&'a Path>,
    pub screenshot_out: Option<&'a Path>,
    pub screenshot_delay: u32,
    pub user_properties: &'a [(String, String)],
    /// Fastest active monitor refresh (Hz); `None` when Hyprland IPC is unavailable.
    pub max_refresh_hz: Option<u32>,
}

/// Builds canonical `linux-wallpaperengine` CLI arguments.
///
/// Key compatibility guarantees:
/// - Uses explicit `--screen-root <mon> --bg <target> --scaling <mode> --clamp border`
///   for every active monitor (no bare positional arg -> never opens a preview window).
/// - Passes `--assets-dir` (via the non-destructive shader compatibility overlay) when Steam
///   Wallpaper Engine shared assets are discovered.
/// - Emits ZERO blind global `--set-property` overrides; only explicitly saved per-wallpaper
///   `project.json` overrides from `livewallpaper_props.json` are forwarded.
/// - Uses only native engine kill-switches (`--no-audio-processing`, `--disable-mouse`,
///   `--disable-parallax`, `--disable-particles`) when the corresponding toggle is off.
pub(crate) fn build_lwe_args(spec: &LweLaunchSpec<'_>) -> Vec<String> {
    let mut args = Vec::with_capacity(28 + spec.user_properties.len() * 2);
    let scaling = sanitize_scaling(&spec.cfg.scaling);

    let fallback_mon = ["DP-1".to_string()];
    let monitors: &[String] = if spec.monitors.is_empty() {
        &fallback_mon
    } else {
        spec.monitors
    };

    for mon in monitors {
        args.push("--screen-root".to_string());
        args.push(mon.clone());
        args.push("--bg".to_string());
        args.push(spec.target.to_string());
        args.push("--scaling".to_string());
        args.push(scaling.to_string());
        args.push("--clamp".to_string());
        args.push("border".to_string());
    }

    args.push("--layer".to_string());
    args.push("background".to_string());
    args.push("--fps".to_string());
    args.push(effective_lwe_fps(spec.cfg.fps, spec.max_refresh_hz).to_string());

    if let Some(assets) = spec.assets_dir {
        args.push("--assets-dir".to_string());
        args.push(assets.to_string_lossy().into_owned());
    }

    if spec.cfg.silent {
        args.push("--silent".to_string());
    } else {
        args.push("--volume".to_string());
        args.push(map_perceptual_volume(spec.cfg.volume).to_string());
    }

    // Dynamic workspace/focus auto-mute is handled by soberano-wallpaper-watcher-rs
    // so Discord / browser / CAVA loopback never silently mute wallpaper audio.
    args.push("--noautomute".to_string());

    if !spec.cfg.audio_processing {
        args.push("--no-audio-processing".to_string());
    }

    // The Rust watcher owns fullscreen/maximized/auto-mute/app-rule pauses via
    // Hyprland IPC; LWE's built-in fullscreen detector is not used under Hyprland.
    args.push("--no-fullscreen-pause".to_string());

    if !spec.cfg.mouse_interaction {
        args.push("--disable-mouse".to_string());
    }
    if !spec.cfg.parallax {
        args.push("--disable-parallax".to_string());
    }
    if !spec.cfg.particles {
        args.push("--disable-particles".to_string());
    }

    for (key, val) in spec.user_properties {
        if !key.trim().is_empty() && !key.contains('=') {
            args.push("--set-property".to_string());
            args.push(format!("{key}={val}"));
        }
    }

    if let Some(shot) = spec.screenshot_out {
        args.push("--screenshot".to_string());
        args.push(shot.to_string_lossy().into_owned());
        args.push("--screenshot-delay".to_string());
        args.push(spec.screenshot_delay.max(5).to_string());
    }

    args
}

fn spawn_systemd_transient_unit(unit: &str, env_args: &[String], program_and_args: &[String]) -> bool {
    let mut cmd_args = Vec::with_capacity(6 + env_args.len() + program_and_args.len());
    cmd_args.push("--user".to_string());
    cmd_args.push("--collect".to_string());
    cmd_args.push("-p".to_string());
    cmd_args.push("TimeoutStopSec=2".to_string());
    cmd_args.push(format!("--unit={unit}"));
    cmd_args.extend(env_args.iter().cloned());
    cmd_args.extend(program_and_args.iter().cloned());

    let refs: Vec<&str> = cmd_args.iter().map(String::as_str).collect();
    if run_quiet("systemd-run", &refs) {
        return true;
    }
    // Recover once if a leftover transient unit existed in systemd state
    run_quiet("systemctl", &["--user", "stop", unit]);
    run_quiet("systemctl", &["--user", "reset-failed", unit]);
    run_quiet("systemd-run", &refs)
}

fn spawn_live_watcher(dotfiles: &Path, env_args: &[String]) {
    let watcher_bin = dotfiles.join("scripts/soberano-wallpaper-watcher-rs");
    if watcher_bin.is_file() {
        let watcher_prog = vec![watcher_bin.to_string_lossy().into_owned()];
        let mut watcher_env = env_args.to_vec();
        // Signals that the supervisor owns fullscreen/maximized/pause rules.
        watcher_env.push("--setenv=SOBERANO_LWE_PAUSE_OWNED=1".to_string());
        spawn_systemd_transient_unit("soberano-wallpaper-watcher", &watcher_env, &watcher_prog);
    }
}

pub fn restore_live_from_gamemode(target_opt: Option<&str>) -> Result<(), String> {
    let cache = dirs_or_home_cache();
    let live_state = cache.join("soberano_livewallpaper.state");
    let saved_file = fs::read_to_string(&live_state).ok();
    let saved = target_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| saved_file.as_deref().map(str::trim).filter(|s| !s.is_empty()));

    if let Some(target_str) = saved {
        let resolved = resolve_live_target(target_str);
        if resolved.exists() && (detect_wa_video(&resolved).is_some() || is_live_engine_installed()) {
            return apply_live_wallpaper_with_opts(target_str, true);
        }
    }
    Err("Nenhum live wallpaper válido disponível para restaurar.".to_string())
}

pub fn restore_wallpaper_smart() -> Result<(), String> {
    let cache = dirs_or_home_cache();
    let live_state = cache.join("soberano_livewallpaper.state");
    if let Ok(raw) = fs::read_to_string(&live_state) {
        let saved = raw.trim();
        if !saved.is_empty() {
            let resolved = resolve_live_target(saved);
            if resolved.exists()
                && (detect_wa_video(&resolved).is_some() || is_live_engine_installed())
            {
                return apply_live_wallpaper(saved);
            }
        }
    }
    restore_static_wallpaper()
}

pub fn apply_live_wallpaper(target_arg: &str) -> Result<(), String> {
    apply_live_wallpaper_with_opts(target_arg, false)
}

fn apply_live_wallpaper_with_opts(target_arg: &str, skip_palette_sync: bool) -> Result<(), String> {
    let target = resolve_live_target(target_arg);
    let wa_video = detect_wa_video(&target);

    if wa_video.is_none() && !is_live_engine_installed() {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Engine Ausente",
            "O linux-wallpaperengine não está instalado. Ative pelo instalador ou instale 'linux-wallpaperengine-git'.",
        );
        return Err("Aviso: linux-wallpaperengine não está instalado no sistema.".to_string());
    }

    if !target.exists() {
        notify(
            "critical",
            "Soberano Wallpapers",
            "Erro ao Carregar Wallpaper",
            &format!("Caminho ou ID inválido: {}", target.display()),
        );
        return Err(format!("Caminho ou ID inválido: {}", target.display()));
    }

    // Reloading/tweaking the wallpaper being previewed (settings changes) keeps
    // the try-on timer alive; an explicit apply confirms the new choice, and
    // applying any other live wallpaper also cancels the old timer.
    let target_canon = canonical_or_self(&target).to_string_lossy().into_owned();
    if !(skip_palette_sync && live_try_on_state_matches_target(&target_canon)) {
        cancel_live_try_on();
    }

    let dotfiles = dotfiles_dir();
    let cache = dirs_or_home_cache();
    let state_file = cache.join("soberano_livewallpaper.state");
    let req_file = live_req_file(&cache);
    let req_token = next_req_token("live");
    atomic_write_string(&req_file, &format!("{req_token}\n"));

    // Serialize overlapping clicks (A -> B -> C) so systemd unit transitions never race
    let _guard = acquire_live_transition_lock(&cache);
    if !is_live_req_current(&req_file, &req_token) {
        return Ok(());
    }

    let cfg = load_live_config();
    let monitors = detect_monitors();
    let mon_label = if monitors.len() > 1 {
        format!("{} monitores", monitors.len())
    } else {
        monitors
            .first()
            .cloned()
            .unwrap_or_else(|| "DP-1".to_string())
    };
    let env_args = collect_systemd_env_args();
    let had_awww = is_proc_running_by_name("awww-daemon");

    let item_id = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("live");
    let mut title = item_id.to_string();
    if target.is_dir() {
        if let Some(t) = read_json_string_field(&target.join("project.json"), "title")
            .or_else(|| read_json_string_field(&target.join("meta.json"), "title"))
        {
            title = t;
        }
    } else if let Some(parent) = target.parent() {
        if let Some(t) = read_json_string_field(&parent.join("meta.json"), "title") {
            title = t;
        }
    }

    let target_str = target.to_string_lossy().into_owned();
    let cached_frame = cached_palette_frame_path(&cache, item_id);

    // 1. Stop previous live wallpaper ONLY (keep awww-daemon alive during handoff to avoid black flash)
    stop_live_units_and_procs();
    if !is_live_req_current(&req_file, &req_token) {
        return Ok(());
    }

    // 2. Standalone video / Wallpaper Animator folder -> mpvpaper
    if let Some(video_file) = wa_video {
        let mut mpvpaper_cmd = "mpvpaper".to_string();
        if !command_exists("mpvpaper") {
            let bundled = home_dir()
                .join(".local/share/Steam/steamapps/common/Wallpaper Animator/usr/bin/mpvpaper");
            if bundled.is_file() && is_executable(&bundled) {
                mpvpaper_cmd = bundled.to_string_lossy().into_owned();
            }
        }
        let mpv_options = build_mpvpaper_options(&cfg);
        let mpv_output = if monitors.len() > 1 {
            "ALL".to_string()
        } else {
            monitors
                .first()
                .cloned()
                .unwrap_or_else(|| "DP-1".to_string())
        };
        let vid_str = video_file.to_string_lossy().into_owned();
        let prog = vec![
            mpvpaper_cmd,
            "-p".to_string(),
            "-o".to_string(),
            mpv_options,
            mpv_output,
            vid_str,
        ];
        spawn_systemd_transient_unit("soberano-livewallpaper", &env_args, &prog);
        spawn_live_watcher(&dotfiles, &env_args);
        start_playlist_rotator(&cfg);
        atomic_write_string(&state_file, &format!("{target_str}\n"));

        if !skip_palette_sync {
            spawn_detached_palette_sync(&target_str, &cached_frame, false);
        }

        if had_awww
            && wait_for_live_layer_ready(
                "mpvpaper",
                "mpvpaper",
                Duration::from_millis(1600),
                &req_file,
                &req_token,
            )
            && is_live_req_current(&req_file, &req_token)
        {
            stop_awww_cleanly_for_live(&dotfiles);
        } else {
            update_wayle_engine_enabled(&dotfiles, false);
        }

        notify(
            "normal",
            "Soberano Wallpapers",
            "🎬 Live Wallpaper IA Ativo",
            &format!("{title} ({mon_label} • mpvpaper • Vol: {}%)", cfg.volume),
        );
        return Ok(());
    }

    // 3. Determine whether the real background linux-wallpaperengine instance should silently
    //    capture a real framebuffer screenshot (only for scene/web items without a cached frame)
    let has_cached = cached_frame.is_file() && is_frame_usable(&cached_frame);
    let has_video = find_live_video_source(&target, None).is_some();
    let has_static_file = find_project_static_image(&target).is_some();
    let need_engine_screenshot = !skip_palette_sync && !has_cached && !has_video && !has_static_file;

    let screenshot_delay = if target.is_dir()
        && read_json_string_field(&target.join("project.json"), "type")
            .map(|t| t.eq_ignore_ascii_case("web"))
            .unwrap_or(false)
    {
        45
    } else {
        18
    };

    let screenshot_opt = if need_engine_screenshot {
        if let Some(p) = cached_frame.parent() {
            let _ = fs::create_dir_all(p);
        }
        let _ = fs::remove_file(&cached_frame);
        Some(cached_frame.as_path())
    } else {
        None
    };

    let assets_dir =
        find_steam_assets_dir().map(|raw| prepare_compatible_assets_dir(&raw, &cache));

    // Load only user-customized overrides whose keys actually exist in this wallpaper's project.json
    let scene_meta = load_wallpaper_scene_meta(&target);
    let saved_props = load_wallpaper_prop_overrides(item_id);
    let mut user_properties: Vec<(String, String)> = scene_meta
        .properties
        .iter()
        .filter_map(|prop| {
            saved_props
                .get(&prop.key)
                .map(|val| (prop.key.clone(), val.clone()))
        })
        .collect();
    user_properties.sort_by(|a, b| a.0.cmp(&b.0));

    let lwe_args = build_lwe_args(&LweLaunchSpec {
        monitors: &monitors,
        target: &target_str,
        cfg: &cfg,
        assets_dir: assets_dir.as_deref(),
        screenshot_out: screenshot_opt,
        screenshot_delay,
        user_properties: &user_properties,
        max_refresh_hz: detect_max_refresh_rate(),
    });

    let mut prog = Vec::with_capacity(1 + lwe_args.len());
    prog.push("linux-wallpaperengine".to_string());
    prog.extend(lwe_args);

    // Always attach the zero-dependency LWE shim: it forces eglSwapInterval(display, 0)
    // so NVIDIA's blocking EGL swap does not halve the refresh rate (82.5 fps on 165 Hz),
    // and on Hyprland it also supplies live cursor coordinates for interactive scenes.
    let mut lwe_env_args = env_args.clone();
    let shim = dotfiles.join("scripts/libsoberano_lwe_mouse.so");
    if shim.is_file() {
        let shim_s = shim.to_string_lossy();
        let preload_val = match env::var("LD_PRELOAD") {
            Ok(existing) if !existing.trim().is_empty() => format!("{shim_s}:{existing}"),
            _ => shim_s.into_owned(),
        };
        lwe_env_args.push(format!("--setenv=LD_PRELOAD={preload_val}"));
    }

    spawn_systemd_transient_unit("soberano-livewallpaper", &lwe_env_args, &prog);
    atomic_write_string(&state_file, &format!("{target_str}\n"));

    spawn_live_watcher(&dotfiles, &env_args);
    start_playlist_rotator(&cfg);

    // 4. Kick off Matugen + Wayle + adaptive shader sync completely off the critical path
    if !skip_palette_sync {
        spawn_detached_palette_sync(&target_str, &cached_frame, need_engine_screenshot);
    }

    // 5. Seamless Static -> Live handoff: stop awww-daemon only after linux-wallpaperengine maps
    if had_awww
        && wait_for_live_layer_ready(
            "linux-wallpaperengine",
            "linux-wallpaperengine",
            Duration::from_millis(1800),
            &req_file,
            &req_token,
        )
        && is_live_req_current(&req_file, &req_token)
    {
        stop_awww_cleanly_for_live(&dotfiles);
    } else {
        update_wayle_engine_enabled(&dotfiles, false);
    }

    notify(
        "normal",
        "Soberano Wallpapers",
        "󰸉 Live Wallpaper Ativo",
        &format!(
            "{title} ({mon_label} • {} FPS • Vol: {}%)",
            cfg.fps, cfg.volume
        ),
    );
    Ok(())
}

pub fn stop_live_wallpaper() -> Result<(), String> {
    cancel_live_try_on();
    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    stop_live_units_and_procs();
    let _ = fs::remove_file(&state_file);

    update_wayle_engine_enabled(&dotfiles_dir(), true);
    run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);

    // Restore static wallpaper asynchronously via self `--restore-static`
    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .arg("--restore-static")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let _ = restore_static_wallpaper();
    }

    notify(
        "low",
        "Soberano Wallpapers",
        "󰸉 Wallpaper Estático Restaurado",
        "Engine animado encerrado • awww 144Hz ativo",
    );
    Ok(())
}

pub fn reload_live_wallpaper() -> Result<(), String> {
    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    if let Ok(raw) = fs::read_to_string(&state_file) {
        let current = raw.trim();
        if !current.is_empty() && Path::new(current).exists() {
            return apply_live_wallpaper_with_opts(current, true);
        }
    }
    notify(
        "low",
        "Soberano Wallpapers",
        "Nenhum Live Wallpaper Ativo",
        "Inicie um wallpaper animado pela galeria antes de recarregar.",
    );
    Ok(())
}

pub fn launch_wa_studio_detached() -> Result<(), String> {
    let wa_run = home_dir().join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun");
    if !wa_run.is_file() || !is_executable(&wa_run) {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Animator Ausente",
            "O aplicativo não foi encontrado na biblioteca Steam.",
        );
        return Err("Wallpaper Animator não encontrado.".to_string());
    }

    let state_file = dirs_or_home_cache().join("soberano_livewallpaper.state");
    stop_live_units_and_procs();
    let _ = fs::remove_file(&state_file);

    notify(
        "normal",
        "Soberano Wallpapers",
        "✨ Wallpaper Animator Studio",
        "Iniciando estúdio de IA... Ao fechar, o wallpaper estático será restaurado.",
    );

    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .arg("--wa-studio-supervisor")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        return run_wa_studio_supervisor();
    }
    Ok(())
}

fn run_wa_studio_supervisor() -> Result<(), String> {
    let wa_run = home_dir().join(".local/share/Steam/steamapps/common/Wallpaper Animator/AppRun");
    if !wa_run.is_file() {
        return Err("Wallpaper Animator AppRun ausente.".to_string());
    }
    let _ = Command::new(&wa_run)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    kill_procs_by_name("mpvpaper", SIGTERM);
    run_quiet("systemctl", &["--user", "start", "awww-daemon.service"]);
    let _ = restore_static_wallpaper();
    notify(
        "low",
        "Soberano Wallpapers",
        "󰸉 Wallpaper Restaurado",
        "Wallpaper Animator encerrado • awww restaurado com sucesso.",
    );
    Ok(())
}

pub fn fuzzel_live_menu() -> Result<(), String> {
    if !is_live_engine_installed() {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Wallpaper Engine Ausente",
            "O linux-wallpaperengine não está instalado. Ative pelo instalador ou instale 'linux-wallpaperengine-git'.",
        );
        return Err("linux-wallpaperengine não está instalado.".to_string());
    }

    let mut items = vec!["⏹ [Parar Wallpaper Animado / Voltar ao Estático]".to_string()];
    let mut paths = vec!["__STOP__".to_string()];

    if is_wallpaper_animator_installed() {
        items.push("✨ [Abrir Wallpaper Animator Studio (Steam AI)]".to_string());
        paths.push("__WALLPAPER_ANIMATOR_STUDIO__".to_string());
    }

    let mut seen_items: HashSet<PathBuf> = HashSet::new();

    for ws_dir in find_workshop_dirs() {
        let Ok(entries) = fs::read_dir(&ws_dir) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();

        for item in subdirs {
            let canon = canonical_or_self(&item);
            if !seen_items.insert(canon.clone()) {
                continue;
            }
            let base = canon
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown");
            let info = inspect_workshop_item(&canon, |_| "Outros");
            let tag = match info.subtype {
                LiveSubtype::Web => "Web",
                LiveSubtype::Video => "Vídeo",
                LiveSubtype::Scene if info.caps.has_xray => "X-Ray",
                LiveSubtype::Scene if info.caps.has_mouse && info.caps.has_audio => "Mouse+Áudio",
                LiveSubtype::Scene if info.caps.has_mouse => "Mouse",
                LiveSubtype::Scene if info.caps.has_audio => "Áudio",
                LiveSubtype::Scene => "Cena",
            };

            items.push(format!("󰑋 {} [{tag} • {base}]", info.title));
            paths.push(canon.to_string_lossy().into_owned());
        }
    }

    if items.len() <= 1 {
        notify(
            "normal",
            "Soberano Wallpapers",
            "Oficina Steam Vazia",
            "Nenhum wallpaper animado encontrado no Wallpaper Engine (AppID 431960).\nBaixe na Oficina da Steam ou coloque pastas em ~/wallpapers/live/",
        );
        return Ok(());
    }

    let Some(idx_str) = run_fuzzel_dmenu(
        &[
            "--index",
            "--prompt",
            "󰑋 Live Wallpaper Engine > ",
            "--width",
            "50",
        ],
        &items,
    ) else {
        return Ok(());
    };

    let Ok(idx) = idx_str.parse::<usize>() else {
        return Ok(());
    };
    let Some(chosen) = paths.get(idx) else {
        return Ok(());
    };

    match chosen.as_str() {
        "__STOP__" => stop_live_wallpaper(),
        "__WALLPAPER_ANIMATOR_STUDIO__" => launch_wa_studio_detached(),
        target => apply_live_wallpaper(target),
    }
}

pub fn print_live_status() {
    if is_live_engine_running() {
        let state = fs::read_to_string(dirs_or_home_cache().join("soberano_livewallpaper.state"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_string());
        println!("active: {state}");
    } else {
        println!("inactive");
    }
}

fn print_help() {
    println!(
        "wallpaper-picker-rs {} — Soberano Wallpaper Studio + Motor Estático & Live\n\
         \n\
         Uso:\n\
           wallpaper-picker-rs                      Abre o Soberano Wallpaper Studio (GTK4)\n\
           wallpaper-picker-rs --apply <arquivo>    Aplica wallpaper estático (awww + Wayle + Matugen)\n\
           wallpaper-picker-rs --random             Aplica um wallpaper estático aleatório\n\
           wallpaper-picker-rs --restore            Restaura o último wallpaper salvo (live ou estático)\n\
           wallpaper-picker-rs --restore-static     Força restauração do último wallpaper estático\n\
           wallpaper-picker-rs --fuzzel             Abre seletor rápido de wallpaper estático via Fuzzel\n\
           wallpaper-picker-rs --live [caminho|id]  Aplica live wallpaper (ou abre menu Fuzzel se omitido)\n\
           wallpaper-picker-rs --live-restore [id] Restaura live wallpaper salvo sem refazer Matugen\n\
           wallpaper-picker-rs --live-stop          Encerra live wallpaper e restaura awww estático\n\
           wallpaper-picker-rs --live-reload        Recarrega o live wallpaper ativo com config atual\n\
           wallpaper-picker-rs --live-volume <0-100> Ajusta volume no livewallpaper.json + PipeWire\n\
           wallpaper-picker-rs --live-mute <0|1>    Define mudo persistente + PipeWire\n\
           wallpaper-picker-rs --live-runtime-mute <0|1> Mudo dinâmico PipeWire (usado pelo watcher)\n\
           wallpaper-picker-rs --live-status        Exibe estado (active: ... | inactive)\n\
           wallpaper-picker-rs --live-toggle        Para live wallpaper se ativo, ou abre seletor\n\
           wallpaper-picker-rs --live-menu          Abre seletor Fuzzel de live wallpapers\n\
           wallpaper-picker-rs --live-try <alvo> [s] Testa um live wallpaper por N segundos (padrão 60) e reverte\n\
           wallpaper-picker-rs --playlist-toggle <alvo> Adiciona/remove live wallpaper da playlist\n\
           wallpaper-picker-rs --playlist-next      Avança para o próximo item da playlist\n\
           wallpaper-picker-rs --workshop           Abre o painel direto na aba Oficina Steam (QR Code)\n\
           wallpaper-picker-rs --launch-wa-studio   Inicia Wallpaper Animator Studio com auto-restore\n\
           wallpaper-picker-rs --refresh-cache      Reindexa cache do catálogo (estático + Steam + IA)\n\
           wallpaper-picker-rs -h, --help           Exibe esta ajuda\n\
           wallpaper-picker-rs -V, --version        Exibe a versão",
        env!("CARGO_PKG_VERSION")
    );
}

fn finish(res: Result<(), String>) -> Option<i32> {
    match res {
        Ok(()) => Some(0),
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

/// Handles non-GUI CLI subcommands before GTK4 initializes.
/// Returns `Some(exit_code)` when handled, or `None` to proceed into GTK4 UI.
pub fn try_handle_cli(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    match first {
        "-h" | "--help" => {
            print_help();
            Some(0)
        }
        "-V" | "--version" => {
            println!("wallpaper-picker-rs {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        "--apply" => {
            let Some(path) = args.get(1) else {
                eprintln!("Uso: wallpaper-picker-rs --apply <arquivo>");
                return Some(1);
            };
            finish(apply_static_wallpaper(Path::new(path)))
        }
        "--random" => finish(apply_random_wallpaper()),
        "--restore" => finish(restore_wallpaper_smart()),
        "--restore-static" => finish(restore_static_wallpaper()),
        "--fuzzel" => finish(fuzzel_static_menu()),
        "--live" => {
            if let Some(target) = args.get(1) {
                finish(apply_live_wallpaper(target))
            } else {
                finish(fuzzel_live_menu())
            }
        }
        "--live-restore" => finish(restore_live_from_gamemode(args.get(1).map(String::as_str))),
        "--live-stop" => finish(stop_live_wallpaper()),
        "--live-reload" => finish(reload_live_wallpaper()),
        "--live-volume" => {
            let vol = args
                .get(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(50);
            set_live_volume(vol);
            Some(0)
        }
        "--live-mute" => {
            let mute = args.get(1).map(|s| s == "1" || s == "true").unwrap_or(true);
            set_live_mute(mute);
            Some(0)
        }
        "--live-runtime-mute" => {
            let mute = args.get(1).map(|s| s == "1" || s == "true").unwrap_or(true);
            set_runtime_mute(mute);
            Some(0)
        }
        "--live-status" => {
            print_live_status();
            Some(0)
        }
        "--live-toggle" => {
            if is_live_engine_running() {
                finish(stop_live_wallpaper())
            } else {
                finish(fuzzel_live_menu())
            }
        }
        "--live-menu" => finish(fuzzel_live_menu()),
        "--live-try" => {
            let Some(target) = args.get(1) else {
                eprintln!("Uso: wallpaper-picker-rs --live-try <caminho|id> [segundos]");
                return Some(1);
            };
            let secs = args
                .get(2)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(60);
            finish(start_live_try_on(target, secs))
        }
        "--live-try-worker" => {
            let (Some(secs), Some(token)) = (
                args.get(1).and_then(|s| s.parse::<u64>().ok()),
                args.get(2).map(String::as_str),
            ) else {
                return Some(1);
            };
            finish(run_live_try_worker(secs, token))
        }
        "--playlist-toggle" => {
            let Some(target) = args.get(1) else {
                eprintln!("Uso: wallpaper-picker-rs --playlist-toggle <caminho|id>");
                return Some(1);
            };
            match toggle_live_playlist(target) {
                Ok(true) => {
                    println!("Playlist: adicionado {target}");
                    Some(0)
                }
                Ok(false) => {
                    println!("Playlist: removido {target}");
                    Some(0)
                }
                Err(err) => {
                    eprintln!("{err}");
                    Some(1)
                }
            }
        }
        "--playlist-next" => finish(advance_playlist()),
        "--playlist-rotate-worker" => finish(run_playlist_rotator()),
        "--launch-wa-studio" => finish(launch_wa_studio_detached()),
        "--wa-studio-supervisor" => finish(run_wa_studio_supervisor()),
        "--sync-live-palette" => {
            let (Some(target), Some(cached_frame)) = (args.get(1), args.get(2)) else {
                return Some(1);
            };
            let wait_shot = args.get(3).map(|s| s == "1" || s == "true").unwrap_or(false);
            finish(sync_live_palette_async(target, Path::new(cached_frame), wait_shot))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perceptual_volume_curve_monotonic_and_clamped() {
        assert_eq!(map_perceptual_volume(0), 0);
        assert_eq!(map_perceptual_volume(20), 38);
        assert_eq!(map_perceptual_volume(50), 66);
        assert_eq!(map_perceptual_volume(100), 100);
        assert_eq!(map_perceptual_volume(150), 100);
    }

    #[test]
    fn pactl_parser_matches_wallpaperengine_and_mpv_only() {
        let sample = r#"
Sink Input #42
	Driver: PipeWire
	Properties:
		application.name = "Firefox"
		application.process.binary = "firefox"

Sink Input #107
	Driver: PipeWire
	Properties:
		application.name = "linux-wallpaperengine"
		application.process.binary = "linux-wallpaperengine"

Sink Input #219
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		application.process.binary = "mpvpaper"

Sink Input #300
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		application.process.binary = "mpv"
		media.name = "meu video.mp4"

Sink Input #301
	Driver: PipeWire
	Properties:
		application.name = "mpv"
"#;
        let ids = parse_pactl_sink_inputs(sample, "", &[]);
        assert_eq!(ids, vec!["107".to_string(), "219".to_string()]);
    }

    #[test]
    fn pactl_parser_uses_client_owner_for_mpv_labeled_wallpaper_stream() {
        let sinks = r#"
Sink Input #231580
	Client: 231579
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		media.name = "3715653151840396 - mpv"

Sink Input #500
	Client: 499
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		application.process.binary = "mpv"
		media.name = "meu filme.mp4"
"#;
        let clients = r#"
Client #231579
	Driver: PipeWire
	Properties:
		application.name = "linux-wallpaperengine"
		application.process.binary = "linux-wallpaperengine"
		application.process.id = "3830829"

Client #499
	Driver: PipeWire
	Properties:
		application.name = "mpv"
		application.process.binary = "mpv"
		application.process.id = "5555"
"#;
        // The scene's "mpv" stream belongs to the wallpaper client; the real mpv is excluded.
        assert_eq!(
            parse_pactl_sink_inputs(sinks, clients, &[3830829]),
            vec!["231580".to_string()]
        );
        // Plain mpv never matches, even as the only stream.
        let only_mpv = sinks.split("Sink Input #500").nth(1).unwrap();
        let only_mpv = format!("Sink Input #500{only_mpv}");
        assert!(parse_pactl_sink_inputs(&only_mpv, clients, &[3830829]).is_empty());

        // PID ownership still protects the wallpaper stream if the client name is generic.
        let generic = clients.replace("linux-wallpaperengine", "mpv");
        assert_eq!(
            parse_pactl_sink_inputs(sinks, &generic, &[3830829]),
            vec!["231580".to_string()]
        );
        assert!(parse_pactl_sink_inputs(sinks, &generic, &[]).is_empty());
    }

    #[test]
    fn wayle_wallpaper_line_replacement_preserves_other_lines() {
        let orig = "[modules.wallpaper]\nwallpaper = \"/old/path.png\"\ncycling = false\n";
        let next = replace_wayle_wallpaper_toml(orig, "/home/user/dotfiles/wallpapers/New.webp");
        assert!(next.contains("wallpaper = \"/home/user/dotfiles/wallpapers/New.webp\""));
        assert!(next.contains("cycling = false"));
        assert!(!next.contains("/old/path.png"));
    }

    #[test]
    fn wayle_engine_enabled_toggles_only_wallpaper_section() {
        let orig = "[general]\nengine-enabled = true\n[wallpaper]\nengine-enabled = true\ntransition-fps = 144\n[osd]\nenabled = true\n";
        let off = replace_wayle_engine_enabled_toml(orig, false);
        assert!(off.contains("[general]\nengine-enabled = true\n"));
        assert!(off.contains("[wallpaper]\nengine-enabled = false\ntransition-fps = 144\n"));
        let on = replace_wayle_engine_enabled_toml(&off, true);
        assert!(on.contains("[wallpaper]\nengine-enabled = true\ntransition-fps = 144\n"));
    }

    #[test]
    fn matugen_prefer_mode_is_supported_by_current_cli() {
        // Regression: "dominant" is rejected by matugen 4.x and silently broke live palette sync.
        assert!(matches!(
            MATUGEN_PREFER,
            "darkness"
                | "lightness"
                | "saturation"
                | "less-saturation"
                | "value"
                | "closest-to-fallback"
        ));
    }

    #[test]
    fn image_lightness_threshold_classifies_dark_and_light() {
        // Regression: light themes forced light mode even on a dark wallpaper.
        assert!(!classify_image_lightness(0.104)); // Dark_Nature.webp
        assert!(!classify_image_lightness(0.45)); // threshold is strict
        assert!(classify_image_lightness(0.83)); // Acrylic Studio Clean default
    }

    #[test]
    fn wayle_matugen_light_toggles_only_styling_section() {
        let orig = "[general]\nmatugen-light = true\n[styling]\ntheme-provider = \"matugen\"\nmatugen-light = true\n[styling.palette]\nmatugen-light = true\nbg = \"#111111\"\n";
        let dark = replace_wayle_matugen_light_toml(orig, false);
        assert!(dark.contains("[general]\nmatugen-light = true\n"));
        assert!(dark.contains("[styling]\ntheme-provider = \"matugen\"\nmatugen-light = false\n"));
        assert!(dark.contains("[styling.palette]\nmatugen-light = true\n"));
        let light = replace_wayle_matugen_light_toml(&dark, true);
        assert!(light.contains("[styling]\ntheme-provider = \"matugen\"\nmatugen-light = true\n"));
        assert!(light.contains("[styling.palette]\nmatugen-light = true\n"));
    }

    #[test]
    fn ini_upsert_updates_existing_key_and_appends_missing() {
        let orig = "[Settings]\ngtk-theme-name=adw-gtk3\ngtk-icon-theme-name=Papirus-Light\n";
        let next = upsert_ini_key(orig, "gtk-theme-name", "adw-gtk3-dark");
        let next = upsert_ini_key(&next, "gtk-application-prefer-dark-theme", "1");
        assert!(next.contains("gtk-theme-name=adw-gtk3-dark"));
        assert!(next.contains("gtk-icon-theme-name=Papirus-Light"));
        assert!(next.contains("gtk-application-prefer-dark-theme=1"));
        assert_eq!(read_ini_key(&next, "gtk-theme-name").as_deref(), Some("adw-gtk3-dark"));
    }

    #[test]
    fn papirus_icon_pair_follows_polarity() {
        assert_eq!(mapped_icon_theme("Papirus-Light", false), Some("Papirus-Dark"));
        assert_eq!(mapped_icon_theme("Papirus-Dark", true), Some("Papirus-Light"));
        assert_eq!(mapped_icon_theme("Tela-blue-dark", true), None);
    }

    #[test]
    fn matugen_black_fallback_detector_matches_only_fallback_signature() {
        let black_json = r##"{"colors":{"primary":{"dark":{"color":"#00daf1"}},"surface":{"dark":{"color":"#091517"}}}}"##;
        let pink_json = r##"{"colors":{"primary":{"dark":{"color":"#ffade0"}},"surface":{"dark":{"color":"#1b1017"}}}}"##;
        assert!(is_matugen_black_fallback(black_json));
        assert!(!is_matugen_black_fallback(pink_json));
        assert!(!is_matugen_black_fallback("not json"));
    }

    #[test]
    fn find_live_video_source_resolves_project_json_file() {
        let dir = env::temp_dir().join(format!("soberano-live-vid-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Comp 1_3_1.mp4"), b"dummy").unwrap();
        fs::write(
            dir.join("project.json"),
            r#"{"title":"Demo","file":"Comp 1_3_1.mp4","type":"video"}"#,
        )
        .unwrap();
        let found = find_live_video_source(&dir, None);
        assert_eq!(found, Some(dir.join("Comp 1_3_1.mp4")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_lwe_args_never_emits_blind_set_property_and_binds_all_monitors() {
        let cfg = LiveWallpaperConfig::default();
        let monitors = vec!["DP-2".to_string(), "HDMI-A-1".to_string()];
        let assets = Path::new("/mnt/games/Steam/steamapps/common/wallpaper_engine/assets");
        let shot = Path::new("/tmp/palette_2020779272.png");
        let args = build_lwe_args(&LweLaunchSpec {
            monitors: &monitors,
            target: "/steam/431960/2020779272",
            cfg: &cfg,
            assets_dir: Some(assets),
            screenshot_out: Some(shot),
            screenshot_delay: 18,
            user_properties: &[],
            max_refresh_hz: None,
        });

        assert!(
            !args.iter().any(|a| a == "--set-property" || a == "--property"),
            "must never emit blind --set-property overrides: {args:?}"
        );
        // Both monitors explicitly bound via --screen-root <m> --bg <target>
        assert_eq!(args.iter().filter(|a| a.as_str() == "--screen-root").count(), 2);
        assert_eq!(args.iter().filter(|a| a.as_str() == "--bg").count(), 2);
        assert!(args.windows(2).any(|w| w == ["--screen-root", "DP-2"]));
        assert!(args.windows(2).any(|w| w == ["--screen-root", "HDMI-A-1"]));
        assert!(args.windows(2).any(|w| w == ["--assets-dir", assets.to_str().unwrap()]));
        assert!(args.windows(2).any(|w| w == ["--screenshot", shot.to_str().unwrap()]));
        assert!(args.windows(2).any(|w| w == ["--screenshot-delay", "18"]));
        // Enabled toggles emit zero disable flags
        assert!(!args.iter().any(|a| a == "--disable-mouse"));
        assert!(!args.iter().any(|a| a == "--disable-parallax"));
        assert!(!args.iter().any(|a| a == "--disable-particles"));
        assert!(!args.iter().any(|a| a == "--no-audio-processing"));
        // No bare trailing positional target (prevents fallback preview window)
        assert_ne!(args.last().map(String::as_str), Some("/steam/431960/2020779272"));
    }

    #[test]
    fn build_lwe_args_emits_only_native_kill_switches_when_disabled() {
        let cfg = LiveWallpaperConfig {
            fps: 60,
            volume: 80,
            silent: true,
            automute: false,
            automute_pause: true,
            audio_processing: false,
            fullscreen_pause: false,
            maximized_pause: true,
            scaling: "bogus".to_string(),
            mouse_interaction: false,
            parallax: false,
            particles: false,
            rules: Vec::new(),
            rotation_minutes: 0,
            playlist: Vec::new(),
        };
        let monitors = vec!["DP-1".to_string()];
        let args = build_lwe_args(&LweLaunchSpec {
            monitors: &monitors,
            target: "/steam/431960/12345",
            cfg: &cfg,
            assets_dir: None,
            screenshot_out: None,
            screenshot_delay: 18,
            user_properties: &[],
            max_refresh_hz: None,
        });

        assert!(args.iter().any(|a| a == "--silent"));
        assert!(!args.iter().any(|a| a == "--volume"));
        assert!(args.iter().any(|a| a == "--no-audio-processing"));
        assert!(args.iter().any(|a| a == "--no-fullscreen-pause"));
        assert!(args.iter().any(|a| a == "--disable-mouse"));
        assert!(args.iter().any(|a| a == "--disable-parallax"));
        assert!(args.iter().any(|a| a == "--disable-particles"));
        assert!(!args.iter().any(|a| a == "--set-property"));
        assert!(!args.iter().any(|a| a == "--screenshot"));
        assert!(args.windows(2).any(|w| w == ["--scaling", "fill"]));
    }

    #[test]
    fn live_config_json_defaults_and_rule_roundtrip() {
        let legacy: LiveWallpaperConfig = serde_json::from_str(r#"{"fps":120}"#).unwrap();
        assert!(legacy.fullscreen_pause);
        assert!(legacy.maximized_pause);
        assert!(legacy.automute_pause);
        assert!(legacy.rules.is_empty());
        assert_eq!(legacy.rotation_minutes, 0);
        assert!(legacy.playlist.is_empty());
        assert_eq!(legacy.scaling, "fill");

        let custom: LiveWallpaperConfig = serde_json::from_str(
            r#"{"maximized_pause":false,"automute_pause":false,"rules":[{"class":"fire*","action":"keep"},{"class":"discord","action":"mute"}],"rotation_minutes":15,"playlist":["/a/one","/b/two"]}"#,
        )
        .unwrap();
        assert!(!custom.maximized_pause);
        assert!(!custom.automute_pause);
        assert_eq!(custom.rotation_minutes, 15);
        assert_eq!(custom.playlist, vec!["/a/one".to_string(), "/b/two".to_string()]);
        assert_eq!(
            custom.rules,
            vec![
                LiveAppRule { class: "fire*".into(), action: "keep".into() },
                LiveAppRule { class: "discord".into(), action: "mute".into() },
            ]
        );
        let json = serde_json::to_string(&custom).unwrap();
        let again: LiveWallpaperConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(again.rules, custom.rules);
        assert_eq!(again.rotation_minutes, 15);
        assert_eq!(again.playlist, custom.playlist);
    }

    #[test]
    fn playlist_dedups_and_next_wraps_or_falls_back_to_first() {
        let dir = env::temp_dir().join(format!(
            "soberano-playlist-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        let c = dir.join("c");
        for p in [&a, &b, &c] {
            fs::write(p, b"x").unwrap();
        }
        let sa = a.to_string_lossy().into_owned();
        let sb = b.to_string_lossy().into_owned();
        let sc = c.to_string_lossy().into_owned();
        let playlist = vec![sa.clone(), sb.clone(), sa.clone(), "  ".into(), sc.clone()];

        let entries = live_playlist_entries(&playlist);
        assert_eq!(entries.len(), 3);
        assert_eq!(next_playlist_target(&playlist, Some(&sa)), Some(sb.clone()));
        assert_eq!(next_playlist_target(&playlist, Some(&sb)), Some(sc.clone()));
        assert_eq!(next_playlist_target(&playlist, Some(&sc)), Some(sa.clone()));
        assert_eq!(
            next_playlist_target(&playlist, Some("/not/in/the/list")),
            Some(sa.clone())
        );
        assert_eq!(next_playlist_target(&playlist, None), Some(sa.clone()));
        assert_eq!(next_playlist_target(&[], Some(&sa)), None);
        assert_eq!(next_playlist_target(&["   ".to_string()], None), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_requires_interval_and_existing_playlist_entries() {
        let dir = env::temp_dir().join(format!(
            "soberano-rotation-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("live")).unwrap();
        fs::write(dir.join("live/project.json"), r#"{"title":"Test","type":"scene"}"#).unwrap();
        fs::write(dir.join("plain.txt"), b"x").unwrap();
        let existing_s = dir.join("live").to_string_lossy().into_owned();
        let plain_s = dir.join("plain.txt").to_string_lossy().into_owned();
        let missing_s = dir.join("missing").to_string_lossy().into_owned();
        assert!(is_valid_live_target(Path::new(&existing_s)));
        assert!(!is_valid_live_target(Path::new(&plain_s)));
        assert!(!is_valid_live_target(Path::new(&missing_s)));

        let mut cfg = LiveWallpaperConfig::default();
        assert!(!playlist_rotation_active(&cfg));

        cfg.rotation_minutes = 5;
        assert!(!playlist_rotation_active(&cfg));

        cfg.playlist = vec![missing_s];
        assert!(!playlist_rotation_active(&cfg));

        cfg.playlist = vec![existing_s];
        assert!(playlist_rotation_active(&cfg));

        cfg.rotation_minutes = 0;
        assert!(!playlist_rotation_active(&cfg));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_on_state_json_roundtrips() {
        let state = LiveTryOnState {
            token: "tryon:1:2".into(),
            target: "/steam/431960/1".into(),
            prev_live: Some("/steam/431960/2".into()),
            prev_static: Some("/wallpapers/a.webp".into()),
        };
        let json = serde_json::to_string(&state).unwrap();
        let again: LiveTryOnState = serde_json::from_str(&json).unwrap();
        assert_eq!(again, state);
        let none = LiveTryOnState {
            token: "t".into(),
            target: "/x".into(),
            prev_live: None,
            prev_static: None,
        };
        let json = serde_json::to_string(&none).unwrap();
        assert_eq!(serde_json::from_str::<LiveTryOnState>(&json).unwrap(), none);
    }

    #[test]
    fn lwe_always_disables_builtin_fullscreen_pause_for_watcher_ownership() {
        // The Rust supervisor pauses via Hyprland IPC; LWE's built-in detector
        // is unreliable under Hyprland, so the flag is always disabled.
        let mut cfg = LiveWallpaperConfig::default();
        let monitors = vec!["DP-2".to_string()];
        let check = |cfg: &LiveWallpaperConfig| {
            let args = build_lwe_args(&LweLaunchSpec {
                monitors: &monitors,
                target: "/steam/431960/12345",
                cfg,
                assets_dir: None,
                screenshot_out: None,
                screenshot_delay: 18,
                user_properties: &[],
                max_refresh_hz: None,
            });
            assert!(args.iter().any(|a| a == "--no-fullscreen-pause"));
            assert!(!args.iter().any(|a| a == "--fullscreen-pause-only-active"));
        };

        check(&cfg);

        cfg.rules.push(LiveAppRule { class: "firefox".into(), action: "keep".into() });
        check(&cfg);

        cfg.rules = vec![
            LiveAppRule { class: "discord".into(), action: "mute".into() },
            LiveAppRule { class: "obs".into(), action: "pause".into() },
        ];
        check(&cfg);

        cfg.fullscreen_pause = false;
        check(&cfg);
    }

    #[test]
    fn parse_hyprland_monitors_prioritizes_focused_and_skips_disabled_and_mirrored() {
        let sample = br#"[
            {"name":"HDMI-A-1","width":1920,"height":1080,"transform":0,"focused":false,"disabled":false,"mirrorOf":"none","refreshRate":60.0},
            {"name":"DP-3","width":2560,"height":1440,"transform":0,"focused":false,"disabled":true,"mirrorOf":"none","refreshRate":240.0},
            {"name":"DP-4","width":3840,"height":2160,"transform":0,"focused":false,"disabled":false,"mirrorOf":"DP-2","refreshRate":240.0},
            {"name":"DP-2","width":2560,"height":1440,"transform":1,"focused":true,"disabled":false,"mirrorOf":"none","refreshRate":165.00301}
        ]"#;
        assert_eq!(
            parse_hyprland_monitors_json(sample),
            vec!["DP-2".to_string(), "HDMI-A-1".to_string()]
        );
        assert_eq!(
            parse_primary_monitor_resolution_json(sample),
            Some((1440, 2560))
        );
        assert_eq!(parse_primary_monitor_refresh_json(sample), Some(165));
        assert_eq!(parse_max_monitor_refresh_json(sample), Some(165));
    }

    #[test]
    fn effective_fps_lifts_native_and_above_past_refresh_only() {
        // 165 Hz panel: below-refresh choices pass through untouched
        assert_eq!(effective_lwe_fps(30, Some(165)), 30);
        assert_eq!(effective_lwe_fps(120, Some(165)), 120);
        assert_eq!(effective_lwe_fps(144, Some(165)), 144);
        // Native and above are lifted so the LWE post-frame usleep never fires
        assert_eq!(effective_lwe_fps(165, Some(165)), 247);
        assert_eq!(effective_lwe_fps(240, Some(165)), 247);
        assert_eq!(effective_lwe_fps(360, Some(165)), 360);
        // 144 Hz and 60 Hz panels
        assert_eq!(effective_lwe_fps(144, Some(144)), 216);
        assert_eq!(effective_lwe_fps(60, Some(60)), 90);
        // Unknown refresh keeps the old clamped behaviour
        assert_eq!(effective_lwe_fps(240, None), 240);
        assert_eq!(effective_lwe_fps(5, None), 15);
        assert_eq!(effective_lwe_fps(5000, None), 1000);
    }

    #[test]
    fn mpvpaper_options_apply_volume_scaling_and_silent() {
        let mut cfg = LiveWallpaperConfig {
            fps: 60,
            volume: 100,
            silent: false,
            automute: false,
            automute_pause: true,
            audio_processing: true,
            fullscreen_pause: true,
            maximized_pause: true,
            scaling: "fill".to_string(),
            mouse_interaction: true,
            parallax: true,
            particles: true,
            rules: Vec::new(),
            rotation_minutes: 0,
            playlist: Vec::new(),
        };
        assert_eq!(build_mpvpaper_options(&cfg), "loop volume=100 panscan=1.0");

        cfg.scaling = "fit".to_string();
        assert_eq!(
            build_mpvpaper_options(&cfg),
            "loop volume=100 panscan=0.0 keepaspect=yes"
        );

        cfg.scaling = "stretch".to_string();
        cfg.volume = 50;
        assert_eq!(
            build_mpvpaper_options(&cfg),
            format!("loop volume={} keepaspect=no", map_perceptual_volume(50))
        );

        cfg.silent = true;
        assert_eq!(build_mpvpaper_options(&cfg), "loop no-audio keepaspect=no");
    }

    #[test]
    fn parse_hyprland_layers_detects_live_engine_namespace() {
        let sample = br#"{
            "DP-2": {
                "levels": {
                    "0": [{"namespace": "linux-wallpaperengine", "pid": 4242}],
                    "2": [{"namespace": "wayle-bar-DP-2", "pid": 1111}]
                }
            }
        }"#;
        assert!(parse_hyprland_layers_has_namespace(sample, "linux-wallpaperengine"));
        assert!(!parse_hyprland_layers_has_namespace(sample, "mpvpaper"));
    }

    #[test]
    fn parse_libraryfolders_vdf_extracts_secondary_steam_roots() {
        let vdf = r#"
        "libraryfolders"
        {
            "0"
            {
                "path"		"/home/u/.local/share/Steam"
                "label"		""
            }
            "1" { "path" "/mnt/nvme/SteamLibrary" }
        }
        "#;
        let roots = parse_libraryfolders_vdf_paths(vdf);
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/home/u/.local/share/Steam"),
                PathBuf::from("/mnt/nvme/SteamLibrary"),
            ]
        );
    }

    #[test]
    fn live_restore_fails_cleanly_on_nonexistent_target() {
        let res = restore_live_from_gamemode(Some("/nonexistent/soberano/workshop/999999999"));
        assert!(res.is_err());
    }

    #[test]
    fn png_complete_and_stale_target_guard_work_reliably() {
        let dir = env::temp_dir().join(format!("soberano-png-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let partial = dir.join("partial.png");
        fs::write(&partial, b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR").unwrap();
        assert!(!is_png_complete(&partial));

        let complete = dir.join("complete.png");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        bytes.extend_from_slice(&[0u8; 16]);
        bytes.extend_from_slice(&[
            0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
        ]);
        fs::write(&complete, &bytes).unwrap();
        assert!(is_png_complete(&complete));

        let state = dir.join("state");
        fs::write(&state, "/steam/431960/2020779272\n").unwrap();
        assert!(is_live_target_current(&state, "/steam/431960/2020779272"));
        assert!(!is_live_target_current(&state, "/steam/431960/1858651714"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn patch_common_softblending_and_pbr_guard_hoisted_includes_idempotently() {
        let sb = "#include \"common_depth.h\"\nfloat ComputeSoftBlend(vec4 screenCoord)\n{\n\tfloat s = texSample2D(SOFTBLEND_DEPTH_SAMPLER, vec2(0.5)).r;\n\treturn s;\n}\n";
        let patched = patch_common_softblending_h(sb);
        assert!(patched.contains("#if defined(SOFTBLEND_DEPTH_SAMPLER)"));
        assert!(patched.contains("return 1.0;"));
        assert_eq!(patch_common_softblending_h(&patched), patched);

        let pbr = "#if RIMLIGHTING\n\tfloat r = pow(x, RIM_LIGHTING_EXPONENT) * RIM_LIGHTING_AMOUNT;\n#endif\n";
        let patched_pbr = patch_common_pbr_h(pbr);
        assert!(patched_pbr.contains(
            "#if RIMLIGHTING && defined(RIM_LIGHTING_EXPONENT) && defined(RIM_LIGHTING_AMOUNT)"
        ));
        assert_eq!(patch_common_pbr_h(&patched_pbr), patched_pbr);

        // Verify hardlink overlay keeps canonical paths strictly inside overlay and never mutates source
        let base = env::temp_dir().join(format!("soberano-overlay-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let raw_assets = base.join("steam_assets");
        let cache = base.join("cache");
        fs::create_dir_all(raw_assets.join("shaders")).unwrap();
        fs::create_dir_all(raw_assets.join("models/util")).unwrap();
        fs::write(raw_assets.join("shaders/common_softblending.h"), sb).unwrap();
        fs::write(raw_assets.join("models/util/fullscreenlayer.json"), "{}").unwrap();

        let overlay = prepare_compatible_assets_dir(&raw_assets, &cache);
        let canon_root = fs::canonicalize(&overlay).unwrap();
        let canon_model =
            fs::canonicalize(overlay.join("models/util/fullscreenlayer.json")).unwrap();
        assert!(canon_model.starts_with(&canon_root));
        assert!(fs::read_to_string(overlay.join("shaders/common_softblending.h"))
            .unwrap()
            .contains("defined(SOFTBLEND_DEPTH_SAMPLER)"));
        assert!(!fs::read_to_string(raw_assets.join("shaders/common_softblending.h"))
            .unwrap()
            .contains("defined(SOFTBLEND_DEPTH_SAMPLER)"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_wallpaper_scene_meta_handles_bool_slider_combo_color_and_strips_html() {
        let json = r#"{
            "general": {
                "supportsaudioprocessing": true,
                "properties": {
                    "schemecolor": {"type": "color", "value": "0 0 0"},
                    "spam_link": {"type": "textinput", "text": "<a href='x'>ad</a>", "value": ""},
                    "xrayversion": {"order": 100, "text": "<h2>X-Ray &amp; Mode</h2>", "type": "bool", "value": true},
                    "x_ray_size": {"order": 101, "text": "X-Ray Size", "type": "slider", "min": 0, "max": 1, "step": 0.1, "fraction": true, "value": 0.5},
                    "audiobars1": {"order": 102, "text": "Audio Bars", "type": "combo", "value": "0", "options": [{"label": "Hide", "value": "0"}, {"label": "Bars", "value": "1"}]},
                    "trail_color": {"order": 103, "text": "Trail Color", "type": "color", "value": "1 0.5 0"}
                }
            }
        }"#;
        let meta = parse_wallpaper_scene_meta(json);
        assert!(meta.supports_audio_processing);
        assert_eq!(meta.properties.len(), 4);
        assert_eq!(meta.properties[0].key, "xrayversion");
        assert_eq!(meta.properties[0].label, "X-Ray & Mode");
        assert_eq!(
            meta.properties[0].kind,
            WallpaperPropertyKind::Bool { default: true }
        );
        assert_eq!(meta.properties[1].key, "x_ray_size");
        assert_eq!(meta.properties[2].key, "audiobars1");
        assert_eq!(meta.properties[3].key, "trail_color");
        assert_eq!(
            meta.properties[3].kind,
            WallpaperPropertyKind::Color {
                default: "1.000 0.500 0.000".to_string()
            }
        );

        let cfg = LiveWallpaperConfig::default();
        let monitors = vec!["DP-2".to_string()];
        let user_props = vec![
            ("audiobars1".to_string(), "1".to_string()),
            ("xrayversion".to_string(), "1".to_string()),
        ];
        let args = build_lwe_args(&LweLaunchSpec {
            monitors: &monitors,
            target: "/steam/431960/2020779272",
            cfg: &cfg,
            assets_dir: None,
            screenshot_out: None,
            screenshot_delay: 18,
            user_properties: &user_props,
            max_refresh_hz: None,
        });
        assert!(args.windows(2).any(|w| w == ["--set-property", "audiobars1=1"]));
        assert!(args.windows(2).any(|w| w == ["--set-property", "xrayversion=1"]));
    }

    #[test]
    fn dedup_existing_dirs_collapses_steam_symlink_to_single_canonical_root() {
        use std::os::unix::fs::symlink;

        let base = env::temp_dir().join(format!("soberano-dedup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let real_steam = base.join("local_share_steam");
        let link_steam = base.join("dot_steam_link");
        fs::create_dir_all(&real_steam).unwrap();
        symlink(&real_steam, &link_steam).unwrap();

        let deduped = dedup_existing_dirs(&[real_steam.clone(), link_steam.clone()]);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0], fs::canonicalize(&real_steam).unwrap());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn patch_depth_buffer_sampler_replaces_only_unsupported_rt_default() {
        let src = r#"#if SOFTBLENDING
uniform sampler2D g_Texture2; // {"default":"_rt_FullDepthBuffer","hidden":true}
#endif
uniform sampler2D g_Texture3; // {"default":"_rt_FullFrameBuffer","hidden":true}
"#;
        let patched = patch_depth_buffer_sampler(src);
        assert!(!patched.contains("_rt_FullDepthBuffer"));
        assert!(patched.contains(r#""default":"util/white""#));
        assert!(patched.contains("_rt_FullFrameBuffer"));
        assert_eq!(patch_depth_buffer_sampler(&patched), patched);
    }

    fn build_test_pkgv(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let ver = b"PKGV0021";
        out.extend_from_slice(&(ver.len() as u32).to_le_bytes());
        out.extend_from_slice(ver);
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        let mut offset = 0u32;
        for (name, data) in entries {
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in entries {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn inspect_workshop_item_classifies_xray_audio_passive_video_and_web_accurately() {
        let base = env::temp_dir().join(format!("soberano-inspect-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // 1. Interactive X-Ray + mouse particle + audio scene inside PKGV
        let xray_dir = base.join("1001");
        fs::create_dir_all(&xray_dir).unwrap();
        fs::write(
            xray_dir.join("project.json"),
            r#"{"title":"XRay Hero","type":"scene","general":{"supportsaudioprocessing":true,"properties":{"xray":{"type":"bool","value":true}}}}"#,
        )
        .unwrap();
        let pkg_bytes = build_test_pkgv(&[
            ("effects/xray/effect.json", b"{}"),
            (
                "scene.json",
                br#"{"general":{"cameraparallax":true,"cameraparallaxamount":0.5,"cameraparallaxmouseinfluence":0.5}}"#,
            ),
            (
                "particles/trail.json",
                br#"{"controlpoint":[{"id":0,"flags":0},{"id":1,"flags":1}]}"#,
            ),
        ]);
        fs::write(xray_dir.join("scene.pkg"), pkg_bytes).unwrap();
        let res = inspect_workshop_item(&xray_dir, |_| "Outros");
        assert_eq!(res.subtype, LiveSubtype::Scene);
        assert!(res.caps.has_xray);
        assert!(res.caps.has_mouse);
        assert!(res.caps.has_parallax);
        assert!(res.caps.has_mouse_particles);
        assert!(res.caps.has_audio);
        assert_eq!(res.caps.prop_count, 1);

        // 2. Passive animated scene (no mouse, no audio)
        let passive_dir = base.join("1002");
        fs::create_dir_all(&passive_dir).unwrap();
        fs::write(
            passive_dir.join("project.json"),
            r#"{"title":"Sharks","type":"scene"}"#,
        )
        .unwrap();
        let passive_pkg = build_test_pkgv(&[(
            "scene.json",
            br#"{"general":{"cameraparallax":false}}"#,
        )]);
        fs::write(passive_dir.join("scene.pkg"), passive_pkg).unwrap();
        let res_p = inspect_workshop_item(&passive_dir, |_| "Outros");
        assert_eq!(res_p.subtype, LiveSubtype::Scene);
        assert!(!res_p.caps.has_mouse);
        assert!(!res_p.caps.has_audio);

        // 3. Web wallpaper (must NOT be mislabeled as Scene)
        let web_dir = base.join("1003");
        fs::create_dir_all(&web_dir).unwrap();
        fs::write(
            web_dir.join("project.json"),
            r#"{"title":"Rainy Day","type":"web","file":"index.html"}"#,
        )
        .unwrap();
        fs::write(web_dir.join("index.html"), b"<html></html>").unwrap();
        let res_w = inspect_workshop_item(&web_dir, |_| "Outros");
        assert_eq!(res_w.subtype, LiveSubtype::Web);

        // 4. Video wallpaper
        let vid_dir = base.join("1004");
        fs::create_dir_all(&vid_dir).unwrap();
        fs::write(
            vid_dir.join("project.json"),
            r#"{"title":"Clip","type":"video","file":"loop.mp4"}"#,
        )
        .unwrap();
        fs::write(vid_dir.join("loop.mp4"), b"mp4").unwrap();
        let res_v = inspect_workshop_item(&vid_dir, |_| "Outros");
        assert_eq!(res_v.subtype, LiveSubtype::Video);

        let _ = fs::remove_dir_all(&base);
    }
}
