//! Declarative external theme packages (`~/.local/share/soberano/themes/<slug>/theme.toml`)
//! and GitHub Theme Store client (registry.json + SHA-256 verified `.tar.zst` bundles).

use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::engine::{cache_dir, config_dir, data_dir, write_file_ensuring_dir};

pub const DEFAULT_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main/registry.json";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreRegistry {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub themes: Vec<StoreEntry>,
}

fn default_schema() -> u32 {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreEntry {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub min_soberano: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub preview_url: String,
    pub archive_url: String,
    pub sha256: String,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

/// Optional alternate-polarity variant declared in `[dark]` (light-first Store
/// themes) or `[light]` (dark-first Store themes). Compatible with older
/// clients: unknown sections are ignored and the base wallpaper/preview remain
/// the default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalVariant {
    pub wallpaper_rel: String,
    pub preview_rel: Option<String>,
    pub shader: Option<String>,
    pub icon_theme: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ExternalTheme {
    pub slug: String,
    pub dir: PathBuf,
    pub name: String,
    pub tagline: String,
    pub author: String,
    pub version: String,
    pub min_soberano: Option<String>,
    pub tags: Vec<String>,
    pub base_theme_id: u8,
    pub base_preset: u8,
    pub matugen_scheme: String,
    pub matugen_contrast: String,
    pub matugen_light: bool,
    pub anim_profile: String,
    pub sound_slug: String,
    pub icon_theme: String,
    pub cursor_theme: String,
    pub kitty_opacity: String,
    pub dash_icon: String,
    pub wallpaper_rel: String,
    pub preview_rel: Option<String>,
    pub shader: String,
    pub bar_scss_rel: Option<String>,
    pub replace_base_scss: bool,
    pub hud_mode: Option<String>,
    pub wayle_location: Option<String>,
    pub wayle_layout: Option<String>,
    pub wayle_bar_overrides: Vec<(String, String)>,
    pub wayle_module_overrides: Vec<(String, Vec<(String, String)>)>,
    pub border_size: Option<u8>,
    pub rounding: Option<u8>,
    pub gaps_in: Option<u8>,
    pub gaps_out: Option<u8>,
    pub blur: Option<bool>,
    pub anim_bezier: Option<[f64; 4]>,
    pub anim_speed: Option<f64>,
    pub anim_win_style: Option<String>,
    pub anim_ws_style: Option<String>,
    pub studio_title: Option<String>,
    pub launcher_layout: Option<String>,
    pub launcher_material: Option<String>,
    pub ui_toml: String,
    pub dark: Option<ExternalVariant>,
    pub light: Option<ExternalVariant>,
}

impl ExternalTheme {
    pub fn wallpaper_path(&self) -> PathBuf {
        self.dir.join(&self.wallpaper_rel)
    }

    pub fn preview_path(&self) -> PathBuf {
        if let Some(ref p) = self.preview_rel {
            let cand = self.dir.join(p);
            if cand.is_file() {
                return cand;
            }
        }
        self.wallpaper_path()
    }

    /// Alternate-polarity variant (`[dark]` on light-first themes, `[light]`
    /// on dark-first themes), only when its wallpaper exists on disk.
    fn alternate_variant(&self) -> Option<&ExternalVariant> {
        let v = if self.matugen_light {
            self.dark.as_ref()
        } else {
            self.light.as_ref()
        }?;
        if self.dir.join(&v.wallpaper_rel).is_file() {
            Some(v)
        } else {
            None
        }
    }

    /// True when the theme ships a usable variant of the opposite polarity.
    pub fn has_variant(&self) -> bool {
        self.alternate_variant().is_some()
    }

    /// Compatibility helper: true when a light-first theme ships `[dark]`.
    #[allow(dead_code)]
    pub fn has_dark_variant(&self) -> bool {
        self.matugen_light && self.has_variant()
    }

    /// Opposite-polarity variant applies only when the requested polarity is
    /// not the theme's baked base polarity.
    fn variant_for(&self, dark: bool) -> Option<&ExternalVariant> {
        if dark != self.matugen_light {
            return None;
        }
        if self.matugen_light {
            self.dark.as_ref()
        } else {
            self.light.as_ref()
        }
    }

    pub fn wallpaper_path_for(&self, dark: bool) -> PathBuf {
        if let Some(v) = self.variant_for(dark) {
            let cand = self.dir.join(&v.wallpaper_rel);
            if cand.is_file() {
                return cand;
            }
        }
        self.wallpaper_path()
    }

    pub fn preview_path_for(&self, dark: bool) -> PathBuf {
        if let Some(v) = self.variant_for(dark) {
            if let Some(ref p) = v.preview_rel {
                let cand = self.dir.join(p);
                if cand.is_file() {
                    return cand;
                }
            }
            let wp = self.wallpaper_path_for(dark);
            if wp.is_file() {
                return wp;
            }
        }
        self.preview_path()
    }

    /// Theme shader suggestion (metadata only). The engine applies themes with
    /// shaders disabled by default; activation is an explicit `shader` command.
    #[allow(dead_code)]
    pub fn shader_for(&self, dark: bool) -> &str {
        if let Some(v) = self.variant_for(dark) {
            if let Some(ref sh) = v.shader {
                return sh.as_str();
            }
        }
        &self.shader
    }

    pub fn icon_theme_for(&self, dark: bool) -> &str {
        if let Some(v) = self.variant_for(dark) {
            if let Some(ref it) = v.icon_theme {
                return it.as_str();
            }
        }
        &self.icon_theme
    }
}

/// Cache marker recording whether the active theme is running its light or
/// dark variant (`"dark"` / `"light"`).
pub const ACTIVE_VARIANT_FILE: &str = "soberano_active_variant.txt";

pub fn active_variant_dark() -> bool {
    let marker_dark = fs::read_to_string(cache_dir().join(ACTIVE_VARIANT_FILE))
        .ok()
        .map(|s| s.trim().eq_ignore_ascii_case("dark"))
        .unwrap_or(false);
    // The Matugen polarity marker written by the engine is authoritative; keep
    // the variant marker as a fallback for caches written before this change.
    match fs::read_to_string(cache_dir().join(soberano_theme_style::MATUGEN_LIGHT_FILE)) {
        Ok(raw) => {
            let t = raw.trim();
            if t.eq_ignore_ascii_case("true") {
                false
            } else if t.eq_ignore_ascii_case("false") {
                true
            } else {
                marker_dark
            }
        }
        Err(_) => marker_dark,
    }
}

pub fn write_active_variant(dark: bool) -> Result<(), String> {
    write_file_ensuring_dir(
        &cache_dir().join(ACTIVE_VARIANT_FILE),
        if dark { "dark\n" } else { "light\n" },
    )
}

pub fn clear_active_variant() {
    let _ = fs::remove_file(cache_dir().join(ACTIVE_VARIANT_FILE));
}

pub fn external_themes_dir() -> PathBuf {
    data_dir().join("soberano/themes")
}

pub fn store_thumbs_dir() -> PathBuf {
    cache_dir().join("soberano_store_thumbs")
}

pub fn store_emblems_dir() -> PathBuf {
    cache_dir().join("soberano_emblems")
}

pub fn sanitize_symbolic_svg(raw: &str) -> Option<String> {
    let low = raw.to_ascii_lowercase();
    if !low.contains("<svg") || low.contains("<script") || raw.len() > 65_536 {
        return None;
    }
    Some(
        raw.replace("fill='rgb(0,0,0)'", "fill='currentColor'")
            .replace("fill=\"rgb(0,0,0)\"", "fill=\"currentColor\""),
    )
}

/// Ensures an arbitrary SVG file (such as `emblem.svg` from a Store package) is cached with
/// GTK4's `-symbolic.svg` filename suffix so librsvg/GTK4 automatically recolors `currentColor`
/// to match the active theme instead of rendering black-on-dark.
pub fn cache_symbolic_svg(slug: &str, svg_path: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(svg_path).ok()?;
    let clean = sanitize_symbolic_svg(&raw)?;
    let dir = store_emblems_dir();
    let dst = dir.join(format!("{slug}-symbolic.svg"));
    if dst.is_file() {
        if let Ok(existing) = fs::read_to_string(&dst) {
            if existing == clean {
                return Some(dst);
            }
        }
    }
    write_file_ensuring_dir(&dst, &clean).ok()?;
    Some(dst)
}

pub fn resolve_store_emblem_url(entry: &StoreEntry) -> Option<String> {
    let prev_suffix = format!("/previews/{}.webp", entry.slug);
    if let Some(base) = entry.preview_url.strip_suffix(&prev_suffix) {
        return Some(format!("{base}/themes/{}/emblem.svg", entry.slug));
    }
    let pkg_suffix = format!("/packages/{}.tar.zst", entry.slug);
    if let Some(base) = entry.archive_url.strip_suffix(&pkg_suffix) {
        return Some(format!("{base}/themes/{}/emblem.svg", entry.slug));
    }
    None
}

pub fn download_store_emblem(entry: &StoreEntry, allow_localhost: bool) -> Option<PathBuf> {
    if !is_valid_slug(&entry.slug) {
        return None;
    }
    let installed_emblem = external_themes_dir().join(&entry.slug).join("emblem.svg");
    if installed_emblem.is_file() {
        return cache_symbolic_svg(&entry.slug, &installed_emblem);
    }
    let dst = store_emblems_dir().join(format!("{}-symbolic.svg", entry.slug));
    if dst.is_file() && fs::metadata(&dst).map(|m| m.len() > 32).unwrap_or(false) {
        return Some(dst);
    }
    let url = resolve_store_emblem_url(entry)?;
    if !is_allowed_url(&url, allow_localhost) {
        return None;
    }
    let dir = store_emblems_dir();
    let _ = fs::create_dir_all(&dir);
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "5",
            "--max-time",
            "10",
            "--max-filesize",
            "65536",
            &url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8(out.stdout).ok()?;
    let clean = sanitize_symbolic_svg(&raw)?;
    write_file_ensuring_dir(&dst, &clean).ok()?;
    Some(dst)
}

pub fn store_registry_cache_path() -> PathBuf {
    cache_dir().join("soberano_store_registry.json")
}

/// Returns `(url, is_custom)` where `is_custom` is true when overridden via env or `store.conf`.
pub fn resolve_registry_url() -> (String, bool) {
    if let Ok(v) = env::var("SOBERANO_STORE_URL") {
        let t = v.trim();
        if !t.is_empty() {
            return (t.to_string(), true);
        }
    }
    let conf = config_dir().join("soberano/store.conf");
    if let Ok(raw) = fs::read_to_string(conf) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == "registry_url" {
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if !val.is_empty() {
                        return (val.to_string(), true);
                    }
                }
            }
        }
    }
    (DEFAULT_REGISTRY_URL.to_string(), false)
}

pub fn is_valid_slug(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    if bytes.len() < 2 || bytes.len() > 48 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit() {
        return false;
    }
    if *bytes.last().unwrap() == b'-' {
        return false;
    }
    if slug.contains("--") {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

pub fn is_safe_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    let p = Path::new(rel);
    for comp in p.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return false,
        }
    }
    true
}

pub fn is_valid_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_allowed_url(url: &str, allow_localhost_http: bool) -> bool {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if url.starts_with("https://") {
        return true;
    }
    if allow_localhost_http
        && (url.starts_with("http://127.0.0.1:")
            || url.starts_with("http://localhost:")
            || url.starts_with("http://[::1]:"))
    {
        return true;
    }
    false
}

/// Rejects absolute paths, parent traversals (`..`), backslashes, and any symlinks/hardlinks
/// in `tar --zstd -tvf` output so untrusted Store archives cannot escape staging.
pub fn validate_tar_verbose_listing(listing: &str) -> Result<usize, String> {
    let mut count = 0usize;
    for line in listing.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first = trimmed.as_bytes()[0];
        if first == b'l' || first == b'h' || first == b'c' || first == b'b' {
            return Err(format!(
                "Arquivo tar bloqueado: link simbólico/dispositivo não permitido ({trimmed})"
            ));
        }
        // Standard GNU/BSD tar -tvf has 5 metadata columns before path: perms owner size date time path...
        let mut parts = trimmed.splitn(6, char::is_whitespace);
        for _ in 0..5 {
            let _ = parts.next();
        }
        let raw_path = parts.next().unwrap_or("").trim();
        let clean = raw_path.trim_start_matches("./").trim_end_matches('/');
        if clean.is_empty() || clean == "." {
            continue;
        }
        if raw_path.starts_with('/') || !is_safe_rel_path(clean) {
            return Err(format!(
                "Arquivo tar bloqueado: caminho fora da raiz ({raw_path})"
            ));
        }
        count += 1;
    }
    if count == 0 {
        return Err("Pacote .tar.zst vazio".to_string());
    }
    Ok(count)
}

/// Validates that a custom Wayle `[[bar.layout]]` TOML snippet never places `"systray"`
/// inside a bar group's `modules = [...]` array (Wayle 0.7.1 blank-bar invariant).
pub fn validate_wayle_layout_no_systray(layout: &str) -> Result<(), String> {
    let mut pos = 0usize;
    while let Some(rel) = layout[pos..].find("modules") {
        let start = pos + rel;
        let after = &layout[start + "modules".len()..];
        let trimmed = after.trim_start();
        if let Some(rest) = trimmed.strip_prefix('=') {
            if let Some(open) = rest.find('[') {
                let mut depth = 0usize;
                let mut end_idx = None;
                for (i, ch) in rest[open..].char_indices() {
                    match ch {
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                end_idx = Some(open + i + 1);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(end) = end_idx {
                    let block = &rest[open..end];
                    if block.contains("\"systray\"") {
                        // Soberano native Atrium renders `island-status` itself in Cairo; the
                        // upstream Wayle 0.7.1 blank-bar rule does not apply to that group.
                        let prefix = &layout[..start];
                        let enclosing = prefix
                            .rfind('{')
                            .map(|brace| &prefix[brace..])
                            .unwrap_or("");
                        let is_atrium_island = enclosing.contains("\"island-status\"");
                        if !is_atrium_island {
                            return Err(
                                "wayle_layout inválido: \"systray\" dentro de modules=[...] viola a regra Wayle 0.7.1"
                                    .to_string(),
                            );
                        }
                    }
                    pos = start + "modules".len() + (after.len() - trimmed.len()) + 1 + end;
                    continue;
                }
            }
        }
        pos = start + "modules".len();
    }
    Ok(())
}

/// Validates that a custom GLSL shader uses strict GLES `#version 300 es`.
pub fn validate_shader_glsl(src: &str) -> Result<(), String> {
    let first = src
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if first != "#version 300 es" {
        return Err(format!(
            "Shader GLSL inválido: primeira linha deve ser '#version 300 es' (encontrado: '{first}')"
        ));
    }
    Ok(())
}

/// Enforces 100% Matugen wallpaper-adaptiveness: rejects raw `#rrggbb` hex literals
/// outside comments in custom external Wayle `bar.scss`.
pub fn validate_scss_no_hardcoded_hex(scss: &str) -> Result<(), String> {
    let mut in_block_comment = false;
    for (lineno, raw_line) in scss.lines().enumerate() {
        let mut line = raw_line;
        if in_block_comment {
            if let Some(end) = line.find("*/") {
                in_block_comment = false;
                line = &line[end + 2..];
            } else {
                continue;
            }
        }
        let mut cleaned = String::new();
        let mut rest = line;
        while !rest.is_empty() {
            if let Some(bs) = rest.find("/*") {
                cleaned.push_str(&rest[..bs]);
                let after = &rest[bs + 2..];
                if let Some(be) = after.find("*/") {
                    rest = &after[be + 2..];
                } else {
                    in_block_comment = true;
                    break;
                }
            } else {
                cleaned.push_str(rest);
                break;
            }
        }
        let code = cleaned.split("//").next().unwrap_or("");
        let bytes = code.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'#' {
                let mut hex_len = 0;
                while i + 1 + hex_len < bytes.len()
                    && bytes[i + 1 + hex_len].is_ascii_hexdigit()
                {
                    hex_len += 1;
                }
                if matches!(hex_len, 3 | 4 | 6 | 8) {
                    return Err(format!(
                        "bar.scss linha {}: cor hex fixa '{}' não permitida (use variáveis Matugen)",
                        lineno + 1,
                        &code[i..i + 1 + hex_len]
                    ));
                }
            }
            i += 1;
        }
    }
    Ok(())
}

pub fn is_valid_hud_mode(s: &str) -> bool {
    matches!(
        s,
        "none"
            | "off"
            | "cockpit"
            | "ruler"
            | "viewfinder"
            | "telemetry-tower"
            | "lframe-rail"
            | "bezel-pill"
            | "editorial-ticker"
            | "yamanote-station"
            | "ruled-marginalia"
            | "op1-scope"
            | "eink-folio"
            | "celadon-seal"
            | "alpine-compass"
            | "combine-citadel"
            | "aperture-overgrown"
            | "hev-biosuit"
            | "cs-tactical"
            | "ancient-battle"
            | "mannco-brass"
            | "cassette-deck"
            | "cad-schematic"
            | "vfd-spectrum"
            | "copper-astrolabe"
            | "acrylic-rings"
            | "phosphor-matrix"
            | "terracotta-sundial"
            | "hydrophone-strip"
            | "cyberpunk"
            | "swiss"
            | "retro"
            | "crimson"
            | "stealth"
            | "zen"
            | "aurora"
            | "portal"
            | "baphomet"
            | "chronos"
            | "sonar"
            | "origami"
            | "tape"
            | "biolum"
    )
}

fn is_safe_wayle_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 48
        && k.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Blocks shell-execution keys inside external `[wayle.modules.*]` tables so community
/// themes can customize any visual/display property with zero command-injection surface.
fn is_safe_wayle_module_key(k: &str) -> bool {
    if !is_safe_wayle_key(k) {
        return false;
    }
    if k.starts_with("on-") {
        return false;
    }
    let blocked = [
        "click",
        "command",
        "exec",
        "script",
        "action",
        "scroll-up",
        "scroll-down",
    ];
    !blocked.iter().any(|b| k.contains(b))
}

fn is_safe_toml_value(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 384
        && !v.contains('\n')
        && !v.contains('\r')
        && !v.contains("$(")
        && !v.contains('`')
}

/// Parses an external `theme.toml` manifest with support for `[ui]`, `[wayle.bar]`,
/// `[wayle.modules.<name>]`, string arrays, and triple-quoted multiline `wayle_layout`.
pub fn parse_theme_toml(
    expected_slug: &str,
    dir: &Path,
    raw: &str,
) -> Result<ExternalTheme, String> {
    let mut section = String::new();
    let mut name = String::new();
    let mut slug = expected_slug.to_string();
    let mut tagline = String::new();
    let mut author = String::from("Comunidade");
    let mut version = String::from("1.0.0");
    let mut min_soberano: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut base_theme_id: u8 = 1;
    let mut base_preset: u8 = 2;
    let mut matugen_scheme = String::from("tonal-spot");
    let mut matugen_contrast = String::from("0.0");
    let mut matugen_light = false;
    let mut anim_profile = String::from("2. Smooth-Fluid");
    let mut sound_slug = String::from("nordic");
    let mut icon_theme = String::from("Papirus-Dark");
    let mut cursor_theme = String::from("Soberano-Nordic");
    let mut kitty_opacity = String::from("0.92");
    let mut dash_icon = String::from("soberano-beastie-symbolic");
    let mut wallpaper_rel = String::from("wallpaper.webp");
    let mut preview_rel: Option<String> = None;
    let mut shader = String::from("off");
    let mut bar_scss_rel: Option<String> = None;
    let mut replace_base_scss = false;
    let mut hud_mode: Option<String> = None;
    let mut wayle_location: Option<String> = None;
    let mut wayle_layout: Option<String> = None;
    let mut wayle_bar_overrides: Vec<(String, String)> = Vec::new();
    let mut wayle_module_overrides: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut border_size: Option<u8> = None;
    let mut rounding: Option<u8> = None;
    let mut gaps_in: Option<u8> = None;
    let mut gaps_out: Option<u8> = None;
    let mut blur: Option<bool> = None;
    let mut anim_bezier: Option<[f64; 4]> = None;
    let mut anim_speed: Option<f64> = None;
    let mut anim_win_style: Option<String> = None;
    let mut anim_ws_style: Option<String> = None;
    let mut studio_title: Option<String> = None;
    let mut launcher_layout: Option<String> = None;
    let mut launcher_material: Option<String> = None;
    let mut ui_lines: Vec<String> = Vec::new();
    let mut dark_wallpaper_rel: Option<String> = None;
    let mut dark_preview_rel: Option<String> = None;
    let mut dark_shader_rel: Option<String> = None;
    let mut dark_icon_theme: Option<String> = None;
    let mut light_wallpaper_rel: Option<String> = None;
    let mut light_preview_rel: Option<String> = None;
    let mut light_shader_rel: Option<String> = None;
    let mut light_icon_theme: Option<String> = None;

    let lines: Vec<&str> = raw.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        idx += 1;
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let v_trim = v_raw.trim();

        // Multiline triple-quoted string support (used for `wayle_layout = """..."""`)
        if let Some(after_open) = v_trim.strip_prefix("\"\"\"") {
            let mut buf = String::new();
            if let Some(end) = after_open.find("\"\"\"") {
                buf.push_str(&after_open[..end]);
            } else {
                if !after_open.is_empty() {
                    buf.push_str(after_open);
                    buf.push('\n');
                }
                while idx < lines.len() {
                    let l = lines[idx];
                    idx += 1;
                    if let Some(end) = l.find("\"\"\"") {
                        buf.push_str(&l[..end]);
                        break;
                    }
                    buf.push_str(l);
                    buf.push('\n');
                }
            }
            if section.is_empty() && key == "wayle_layout" {
                wayle_layout = Some(buf);
            }
            continue;
        }

        if section == "ui" {
            let clean_val = strip_inline_comment(v_trim)
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            if key == "studio_title" {
                if !clean_val.is_empty() {
                    studio_title = Some(clean_val.to_string());
                }
            } else {
                ui_lines.push(format!("{key} = \"{clean_val}\""));
            }
            continue;
        }

        if section == "animation" {
            let clean_val = strip_inline_comment(v_trim)
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            match key {
                "bezier" => {
                    let inner = v_trim.trim_start_matches('[').trim_end_matches(']');
                    let nums: Vec<f64> = inner
                        .split(',')
                        .filter_map(|p| p.trim().parse::<f64>().ok())
                        .collect();
                    if nums.len() == 4
                        && nums.iter().all(|v| v.is_finite() && (-1.0..=2.0).contains(v))
                    {
                        anim_bezier = Some([nums[0], nums[1], nums[2], nums[3]]);
                    }
                }
                "speed" => {
                    if let Ok(sp) = clean_val.parse::<f64>() {
                        if sp.is_finite() && (0.5..=12.0).contains(&sp) {
                            anim_speed = Some(sp);
                        }
                    }
                }
                "win_style" => {
                    if matches!(
                        clean_val,
                        "popin 75%"
                            | "popin 80%"
                            | "popin 84%"
                            | "popin 88%"
                            | "popin 92%"
                            | "slide"
                            | "slide top"
                            | "slide bottom"
                            | "slide left"
                            | "slide right"
                            | "gnomed"
                    ) {
                        anim_win_style = Some(clean_val.to_string());
                    }
                }
                "ws_style" => {
                    if matches!(
                        clean_val,
                        "slide" | "slidevert" | "slidefade 15%" | "slidefadevert 15%" | "fade"
                    ) {
                        anim_ws_style = Some(clean_val.to_string());
                    }
                }
                _ => {}
            }
            continue;
        }

        if section == "dark" || section == "light" {
            let clean_val = strip_inline_comment(v_trim)
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            let is_dark = section == "dark";
            match key {
                "wallpaper" if !clean_val.is_empty() => {
                    if is_dark {
                        dark_wallpaper_rel = Some(clean_val.to_string());
                    } else {
                        light_wallpaper_rel = Some(clean_val.to_string());
                    }
                }
                "preview" if !clean_val.is_empty() => {
                    if is_dark {
                        dark_preview_rel = Some(clean_val.to_string());
                    } else {
                        light_preview_rel = Some(clean_val.to_string());
                    }
                }
                "shader" if !clean_val.is_empty() => {
                    if is_dark {
                        dark_shader_rel = Some(clean_val.to_string());
                    } else {
                        light_shader_rel = Some(clean_val.to_string());
                    }
                }
                "icon_theme" if !clean_val.is_empty() => {
                    if is_dark {
                        dark_icon_theme = Some(clean_val.to_string());
                    } else {
                        light_icon_theme = Some(clean_val.to_string());
                    }
                }
                _ => {}
            }
            continue;
        }

        if section == "wayle.bar" {
            let clean_val = strip_inline_comment(v_trim).trim();
            if !is_safe_wayle_key(key) || !is_safe_toml_value(clean_val) {
                return Err(format!(
                    "Override inválido em [wayle.bar]: '{key} = {clean_val}'"
                ));
            }
            if let Some(slot) = wayle_bar_overrides.iter_mut().find(|(k, _)| k == key) {
                slot.1 = clean_val.to_string();
            } else {
                wayle_bar_overrides.push((key.to_string(), clean_val.to_string()));
            }
            continue;
        }

        if let Some(mod_name) = section.strip_prefix("wayle.modules.") {
            let clean_val = strip_inline_comment(v_trim).trim();
            if !is_safe_wayle_key(mod_name) {
                return Err(format!("Módulo Wayle inválido em theme.toml: '{mod_name}'"));
            }
            if !is_safe_wayle_module_key(key) || !is_safe_toml_value(clean_val) {
                return Err(format!(
                    "Chave bloqueada ou inválida em [wayle.modules.{mod_name}]: '{key}'"
                ));
            }
            if let Some((_, kvs)) = wayle_module_overrides.iter_mut().find(|(m, _)| m == mod_name) {
                if let Some(slot) = kvs.iter_mut().find(|(k, _)| k == key) {
                    slot.1 = clean_val.to_string();
                } else {
                    kvs.push((key.to_string(), clean_val.to_string()));
                }
            } else {
                wayle_module_overrides.push((
                    mod_name.to_string(),
                    vec![(key.to_string(), clean_val.to_string())],
                ));
            }
            continue;
        }

        if !section.is_empty() {
            continue;
        }

        if key == "tags" && v_trim.starts_with('[') {
            let inner = v_trim.trim_start_matches('[').trim_end_matches(']');
            tags = inner
                .split(',')
                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            continue;
        }

        let val = strip_inline_comment(v_trim)
            .trim()
            .trim_matches('"')
            .trim_matches('\'');

        match key {
            "slug" => slug = val.to_string(),
            "name" => name = val.to_string(),
            "tagline" | "subtitle" => tagline = val.to_string(),
            "author" => author = val.to_string(),
            "version" => version = val.to_string(),
            "min_soberano" => {
                if !val.is_empty() {
                    min_soberano = Some(val.to_string());
                }
            }
            "base_theme_id" => {
                if let Ok(id) = val.parse::<u8>() {
                    if (1..=23).contains(&id) {
                        base_theme_id = id;
                    }
                }
            }
            "base_preset" => {
                if let Ok(p) = val.parse::<u8>() {
                    if (1..=26).contains(&p) {
                        base_preset = p;
                    }
                }
            }
            "matugen_scheme" => {
                let normalized = val.strip_prefix("scheme-").unwrap_or(val);
                if !normalized.is_empty() {
                    matugen_scheme = normalized.to_string();
                }
            }
            "matugen_contrast" => matugen_contrast = val.to_string(),
            "matugen_light" => {
                if let Ok(b) = val.parse::<bool>() {
                    matugen_light = b;
                }
            }
            "anim_profile" => anim_profile = val.to_string(),
            "sound_slug" => sound_slug = val.to_string(),
            "icon_theme" => icon_theme = val.to_string(),
            "cursor_theme" => cursor_theme = val.to_string(),
            "kitty_opacity" => kitty_opacity = val.to_string(),
            "dash_icon" => dash_icon = val.to_string(),
            "wallpaper" => wallpaper_rel = val.to_string(),
            "preview" => {
                if !val.is_empty() {
                    preview_rel = Some(val.to_string());
                }
            }
            "shader" => shader = val.to_string(),
            "bar_scss" => {
                if !val.is_empty() {
                    bar_scss_rel = Some(val.to_string());
                }
            }
            "replace_base_scss" => {
                if let Ok(b) = val.parse::<bool>() {
                    replace_base_scss = b;
                }
            }
            "hud_mode" => {
                let low = val.to_ascii_lowercase();
                if !low.is_empty() {
                    if !is_valid_hud_mode(&low) {
                        return Err(format!("hud_mode desconhecido em theme.toml: '{val}'"));
                    }
                    hud_mode = Some(low);
                }
            }
            "wayle_location" => {
                if matches!(val, "top" | "bottom" | "left" | "right") {
                    wayle_location = Some(val.to_string());
                }
            }
            "border_size" => border_size = val.parse::<u8>().ok().map(|v| v.min(6)),
            "rounding" => rounding = val.parse::<u8>().ok().map(|v| v.min(28)),
            "gaps_in" => gaps_in = val.parse::<u8>().ok().map(|v| v.min(32)),
            "gaps_out" => gaps_out = val.parse::<u8>().ok().map(|v| v.min(48)),
            "blur" => blur = val.parse::<bool>().ok(),
            "launcher_layout" => {
                if let Some(l) = soberano_theme_style::LauncherLayout::from_slug(val) {
                    launcher_layout = Some(l.slug().to_string());
                }
            }
            "launcher_material" => {
                if let Some(m) = soberano_theme_style::LauncherMaterial::from_slug(val) {
                    launcher_material = Some(m.slug().to_string());
                }
            }
            _ => {}
        }
    }

    if !is_valid_slug(&slug) {
        return Err(format!("Slug inválido em theme.toml: '{slug}'"));
    }
    if name.trim().is_empty() {
        return Err("Campo 'name' obrigatório ausente em theme.toml".to_string());
    }
    if !is_safe_rel_path(&wallpaper_rel) {
        return Err(format!(
            "Caminho de wallpaper inseguro em theme.toml: '{wallpaper_rel}'"
        ));
    }
    if let Some(ref p) = preview_rel {
        if !is_safe_rel_path(p) {
            return Err(format!("Caminho de preview inseguro: '{p}'"));
        }
    }
    if let Some(ref scss) = bar_scss_rel {
        if !is_safe_rel_path(scss) {
            return Err(format!("Caminho de bar_scss inseguro: '{scss}'"));
        }
    }
    if shader.ends_with(".glsl") && !is_safe_rel_path(&shader) {
        return Err(format!("Caminho de shader inseguro: '{shader}'"));
    }
    if dash_icon.ends_with(".svg") && !is_safe_rel_path(&dash_icon) {
        return Err(format!("Caminho de emblema SVG inseguro: '{dash_icon}'"));
    }
    if let Some(ref layout) = wayle_layout {
        validate_wayle_layout_no_systray(layout)?;
    }
    let dark = build_variant_section(
        "dark",
        dark_wallpaper_rel,
        dark_preview_rel,
        dark_shader_rel,
        dark_icon_theme,
    )?;
    let light = build_variant_section(
        "light",
        light_wallpaper_rel,
        light_preview_rel,
        light_shader_rel,
        light_icon_theme,
    )?;

    let ui_toml = if ui_lines.is_empty() {
        String::new()
    } else {
        format!("[ui]\n{}\n", ui_lines.join("\n"))
    };

    Ok(ExternalTheme {
        slug,
        dir: dir.to_path_buf(),
        name,
        tagline,
        author,
        version,
        min_soberano,
        tags,
        base_theme_id,
        base_preset,
        matugen_scheme,
        matugen_contrast,
        matugen_light,
        anim_profile,
        sound_slug,
        icon_theme,
        cursor_theme,
        kitty_opacity,
        dash_icon,
        wallpaper_rel,
        preview_rel,
        shader,
        bar_scss_rel,
        replace_base_scss,
        hud_mode,
        wayle_location,
        wayle_layout,
        wayle_bar_overrides,
        wayle_module_overrides,
        border_size,
        rounding,
        gaps_in,
        gaps_out,
        blur,
        anim_bezier,
        anim_speed,
        anim_win_style,
        anim_ws_style,
        studio_title,
        launcher_layout,
        launcher_material,
        ui_toml,
        dark,
        light,
    })
}

fn build_variant_section(
    section_name: &str,
    wallpaper_rel: Option<String>,
    preview_rel: Option<String>,
    shader_rel: Option<String>,
    icon_theme: Option<String>,
) -> Result<Option<ExternalVariant>, String> {
    let wp = match wallpaper_rel {
        Some(wp) => wp,
        None => {
            if preview_rel.is_some() || shader_rel.is_some() || icon_theme.is_some() {
                return Err(format!(
                    "Seção [{section_name}] exige 'wallpaper' em theme.toml"
                ));
            }
            return Ok(None);
        }
    };
    if !is_safe_rel_path(&wp) {
        return Err(format!(
            "Caminho de wallpaper da variante {section_name} inseguro: '{wp}'"
        ));
    }
    if let Some(ref p) = preview_rel {
        if !is_safe_rel_path(p) {
            return Err(format!("Caminho de preview {section_name} inseguro: '{p}'"));
        }
    }
    if let Some(ref sh) = shader_rel {
        if !sh.ends_with(".glsl") || !is_safe_rel_path(sh) {
            return Err(format!("Caminho de shader {section_name} inválido: '{sh}'"));
        }
    }
    if let Some(ref it) = icon_theme {
        if !is_safe_icon_theme_name(it) {
            return Err(format!("icon_theme {section_name} inválido: '{it}'"));
        }
    }
    Ok(Some(ExternalVariant {
        wallpaper_rel: wp,
        preview_rel,
        shader: shader_rel,
        icon_theme,
    }))
}

fn is_safe_icon_theme_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b' ' | b'.')
        })
}

fn strip_inline_comment(s: &str) -> &str {
    let mut in_quotes = false;
    for (i, ch) in s.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &s[..i],
            _ => {}
        }
    }
    s
}

pub fn load_external_theme_dir(dir: &Path) -> Result<ExternalTheme, String> {
    let slug = dir
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Diretório de tema inválido".to_string())?;
    let manifest = dir.join("theme.toml");
    let raw = fs::read_to_string(&manifest)
        .map_err(|e| format!("Falha ao ler {}: {e}", manifest.display()))?;
    let ext = parse_theme_toml(slug, dir, &raw)?;
    if !ext.wallpaper_path().is_file() {
        return Err(format!(
            "Wallpaper '{}' ausente em {}",
            ext.wallpaper_rel,
            dir.display()
        ));
    }
    for (label, variant) in [("escura", ext.dark.as_ref()), ("clara", ext.light.as_ref())] {
        let Some(v) = variant else { continue };
        let vwp = dir.join(&v.wallpaper_rel);
        if !vwp.is_file() {
            return Err(format!(
                "Wallpaper da variante {label} '{}' ausente em {}",
                v.wallpaper_rel,
                dir.display()
            ));
        }
        if let Some(ref prev) = v.preview_rel {
            let p = dir.join(prev);
            if !p.is_file() {
                return Err(format!(
                    "Preview da variante {label} '{}' ausente em {}",
                    prev,
                    dir.display()
                ));
            }
        }
        if let Some(ref sh) = v.shader {
            let sh_path = dir.join(sh);
            let sh_raw = fs::read_to_string(&sh_path)
                .map_err(|e| format!("Falha ao ler {}: {e}", sh_path.display()))?;
            validate_shader_glsl(&sh_raw)?;
        }
    }
    if let Some(ref scss_rel) = ext.bar_scss_rel {
        let scss_path = dir.join(scss_rel);
        let scss_raw = fs::read_to_string(&scss_path)
            .map_err(|e| format!("Falha ao ler {}: {e}", scss_path.display()))?;
        validate_scss_no_hardcoded_hex(&scss_raw)?;
    }
    if ext.shader.ends_with(".glsl") {
        let sh_path = dir.join(&ext.shader);
        let sh_raw = fs::read_to_string(&sh_path)
            .map_err(|e| format!("Falha ao ler {}: {e}", sh_path.display()))?;
        validate_shader_glsl(&sh_raw)?;
    }
    if let Some(ref req) = ext.min_soberano {
        let cur = env!("CARGO_PKG_VERSION");
        if semver_lt(cur, req) {
            eprintln!(
                "Aviso: tema '{}' recomenda Soberano v{} ou superior (instalado: v{}). Rode soberano-update para todos os recursos.",
                ext.slug, req, cur
            );
        }
    }
    Ok(ext)
}

pub fn semver_lt(current: &str, required: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32, u32) {
        let clean = s.trim().trim_start_matches('v');
        let mut parts = clean.split('.').map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        });
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(current) < parse(required)
}

/// Returns true when the remote Store package version is strictly newer than the installed local one.
pub fn is_version_newer(remote: &str, local: &str) -> bool {
    semver_lt(local, remote)
}

#[derive(Clone, Debug, Default)]
pub struct StoreUpgradeReport {
    pub checked: usize,
    pub updated: Vec<(String, String, String)>,
    pub active_updated: Option<String>,
    pub failed: Vec<(String, String)>,
}

/// Checks installed external Store themes against the remote registry and atomically upgrades any
/// theme whose remote `version` is strictly newer than the locally installed manifest version.
/// Never removes or mutates an installed theme if fetching, SHA-256 verification, or extraction fails.
pub fn upgrade_installed_store_themes(
    force_fetch: bool,
    slug_filter: Option<&str>,
) -> Result<StoreUpgradeReport, String> {
    let installed = list_installed_external_themes();
    let mut report = StoreUpgradeReport {
        checked: installed.len(),
        ..Default::default()
    };
    if installed.is_empty() {
        return Ok(report);
    }
    if let Some(target) = slug_filter {
        if !installed.iter().any(|t| t.slug == target) {
            return Err(format!("Tema '{target}' não está instalado na Loja."));
        }
    }

    let (reg, is_custom) = fetch_registry(force_fetch)?;
    let active_slug = soberano_theme_style::active_external_slug();

    for local in &installed {
        if let Some(target) = slug_filter {
            if local.slug != target {
                continue;
            }
        }
        let Some(entry) = reg.themes.iter().find(|e| e.slug == local.slug) else {
            continue;
        };
        if !is_version_newer(&entry.version, &local.version) {
            continue;
        }
        match install_store_theme(entry, is_custom) {
            Ok(ext) => {
                if active_slug.as_deref() == Some(ext.slug.as_str()) {
                    report.active_updated = Some(ext.slug.clone());
                }
                report.updated.push((ext.slug, ext.name, ext.version));
            }
            Err(e) => {
                report.failed.push((local.slug.clone(), e));
            }
        }
    }

    Ok(report)
}

pub fn list_installed_external_themes() -> Vec<ExternalTheme> {
    let root = external_themes_dir();
    let Ok(rd) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || !is_valid_slug(fname) {
            continue;
        }
        if let Ok(ext) = load_external_theme_dir(&path) {
            out.push(ext);
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn find_installed_external_theme(query: &str) -> Option<ExternalTheme> {
    let q = query.trim();
    let stripped = q.strip_prefix("ext:").unwrap_or(q).to_lowercase();
    if stripped.is_empty() {
        return None;
    }
    list_installed_external_themes()
        .into_iter()
        .find(|t| t.slug == stripped || t.name.to_lowercase() == stripped)
}

pub fn fetch_registry(force_refresh: bool) -> Result<(StoreRegistry, bool), String> {
    let (url, is_custom) = resolve_registry_url();
    if !is_allowed_url(&url, is_custom) {
        return Err(format!("URL de catálogo bloqueada por segurança: {url}"));
    }
    let cache_path = store_registry_cache_path();

    let curl_out = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "6",
            "--max-time",
            "20",
            "--max-filesize",
            "2097152",
            &url,
        ])
        .stdin(Stdio::null())
        .output();

    match curl_out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            let reg: StoreRegistry = serde_json::from_str(&text)
                .map_err(|e| format!("registry.json inválido: {e}"))?;
            let _ = write_file_ensuring_dir(&cache_path, &text);
            Ok((reg, is_custom))
        }
        other => {
            if !force_refresh {
                if let Ok(cached) = fs::read_to_string(&cache_path) {
                    if let Ok(reg) = serde_json::from_str::<StoreRegistry>(&cached) {
                        return Ok((reg, is_custom));
                    }
                }
            }
            let detail = match other {
                Ok(o) => String::from_utf8_lossy(&o.stderr).trim().to_string(),
                Err(e) => e.to_string(),
            };
            Err(format!("Não foi possível baixar o catálogo ({url}): {detail}"))
        }
    }
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("sha256sum falhou: {e}"))?;
    if !out.status.success() {
        return Err("sha256sum retornou erro".to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let hex = stdout
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !is_valid_sha256(&hex) {
        return Err(format!("Saída SHA-256 inválida: '{hex}'"));
    }
    Ok(hex)
}

pub fn download_store_preview(entry: &StoreEntry, allow_localhost: bool) -> Option<PathBuf> {
    if !is_valid_slug(&entry.slug) || !is_allowed_url(&entry.preview_url, allow_localhost) {
        return None;
    }
    let dir = store_thumbs_dir();
    let _ = fs::create_dir_all(&dir);
    let dst = dir.join(format!("{}-{}.webp", entry.slug, entry.version));
    if dst.is_file() && fs::metadata(&dst).map(|m| m.len() > 256).unwrap_or(false) {
        return Some(dst);
    }
    let tmp = dir.join(format!(".{}.{}.tmp", entry.slug, std::process::id()));
    let ok = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "5",
            "--max-time",
            "15",
            "--max-filesize",
            "2097152",
            "-o",
            &tmp.to_string_lossy(),
            &entry.preview_url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && fs::rename(&tmp, &dst).is_ok() {
        return Some(dst);
    }
    let _ = fs::remove_file(&tmp);
    None
}

/// Downloads, SHA-256 verifies, inspects tar entries, validates `theme.toml`/assets,
/// and atomically installs a Store theme into `~/.local/share/soberano/themes/<slug>/`.
pub fn install_store_theme(
    entry: &StoreEntry,
    allow_localhost: bool,
) -> Result<ExternalTheme, String> {
    if !is_valid_slug(&entry.slug) {
        return Err(format!("Slug inválido: '{}'", entry.slug));
    }
    if !is_valid_sha256(&entry.sha256) {
        return Err(format!("SHA-256 inválido no catálogo para '{}'", entry.slug));
    }
    if !is_allowed_url(&entry.archive_url, allow_localhost) {
        return Err(format!("URL de download não permitida: {}", entry.archive_url));
    }

    let themes_root = external_themes_dir();
    fs::create_dir_all(&themes_root)
        .map_err(|e| format!("Falha ao criar {}: {e}", themes_root.display()))?;

    let pid = std::process::id();
    let archive_tmp = themes_root.join(format!(".dl-{}-{pid}.tar.zst", entry.slug));
    let stage_dir = themes_root.join(format!(".stage-{}-{pid}", entry.slug));
    let _ = fs::remove_file(&archive_tmp);
    let _ = fs::remove_dir_all(&stage_dir);

    let cleanup = |a: &Path, s: &Path| {
        let _ = fs::remove_file(a);
        let _ = fs::remove_dir_all(s);
    };

    // 1. Download archive with strict 50 MB size limit
    let dl = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "8",
            "--max-time",
            "60",
            "--max-filesize",
            "52428800",
            "-o",
            &archive_tmp.to_string_lossy(),
            &entry.archive_url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl falhou: {e}"))?;
    if !dl.status.success() {
        cleanup(&archive_tmp, &stage_dir);
        return Err(format!(
            "Falha ao baixar {}: {}",
            entry.slug,
            String::from_utf8_lossy(&dl.stderr).trim()
        ));
    }

    // 2. Verify exact SHA-256 digest before touching tar
    let actual_sha = match compute_file_sha256(&archive_tmp) {
        Ok(h) => h,
        Err(e) => {
            cleanup(&archive_tmp, &stage_dir);
            return Err(e);
        }
    };
    let expected_sha = entry.sha256.to_ascii_lowercase();
    if actual_sha != expected_sha {
        cleanup(&archive_tmp, &stage_dir);
        return Err(format!(
            "SHA-256 não confere para '{}' (esperado {}, obtido {})",
            entry.slug, expected_sha, actual_sha
        ));
    }

    // 3. Inspect tar listing BEFORE extraction (blocks path traversal & symlinks)
    let list_out = Command::new("tar")
        .args(["--zstd", "-tvf", &archive_tmp.to_string_lossy()])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            cleanup(&archive_tmp, &stage_dir);
            format!("tar --zstd falhou: {e}")
        })?;
    if !list_out.status.success() {
        cleanup(&archive_tmp, &stage_dir);
        return Err(format!(
            "Pacote .tar.zst corrompido: {}",
            String::from_utf8_lossy(&list_out.stderr).trim()
        ));
    }
    if let Err(e) = validate_tar_verbose_listing(&String::from_utf8_lossy(&list_out.stdout)) {
        cleanup(&archive_tmp, &stage_dir);
        return Err(e);
    }

    // 4. Extract safely into staging dir
    fs::create_dir_all(&stage_dir).map_err(|e| {
        cleanup(&archive_tmp, &stage_dir);
        format!("Falha ao criar staging: {e}")
    })?;
    let extract = Command::new("tar")
        .args([
            "--zstd",
            "-xf",
            &archive_tmp.to_string_lossy(),
            "-C",
            &stage_dir.to_string_lossy(),
            "--no-same-owner",
            "--no-same-permissions",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            cleanup(&archive_tmp, &stage_dir);
            format!("Extração falhou: {e}")
        })?;
    let _ = fs::remove_file(&archive_tmp);
    if !extract.status.success() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!(
            "Falha ao extrair pacote: {}",
            String::from_utf8_lossy(&extract.stderr).trim()
        ));
    }

    // Support both flat archives (`theme.toml` at root) and single-wrapper archives (`<slug>/theme.toml`)
    let content_dir = if stage_dir.join("theme.toml").is_file() {
        stage_dir.clone()
    } else {
        let subdirs: Vec<PathBuf> = fs::read_dir(&stage_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if subdirs.len() == 1 && subdirs[0].join("theme.toml").is_file() {
            subdirs[0].clone()
        } else {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err("Pacote inválido: theme.toml não encontrado na raiz do pacote".to_string());
        }
    };

    // 5. Validate manifest, wallpaper, optional GLSL 300 es, optional Matugen-only SCSS, Wayle 0.7.1 layout
    let manifest_raw = fs::read_to_string(content_dir.join("theme.toml")).map_err(|e| {
        let _ = fs::remove_dir_all(&stage_dir);
        format!("Falha ao ler theme.toml: {e}")
    })?;
    let parsed = match parse_theme_toml(&entry.slug, &content_dir, &manifest_raw) {
        Ok(ext) if ext.slug == entry.slug => ext,
        Ok(ext) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!(
                "Slug divergente: catálogo '{}' vs theme.toml '{}'",
                entry.slug, ext.slug
            ));
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    };
    if !parsed.wallpaper_path().is_file() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Wallpaper '{}' ausente no pacote", parsed.wallpaper_rel));
    }
    if let Some(ref scss_rel) = parsed.bar_scss_rel {
        let scss_raw = fs::read_to_string(content_dir.join(scss_rel)).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("bar_scss ausente: {e}")
        })?;
        if let Err(e) = validate_scss_no_hardcoded_hex(&scss_raw) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    }
    if parsed.shader.ends_with(".glsl") {
        let sh_raw = fs::read_to_string(content_dir.join(&parsed.shader)).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("shader.glsl ausente: {e}")
        })?;
        if let Err(e) = validate_shader_glsl(&sh_raw) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    }

    // 6. Commit atomically into ~/.local/share/soberano/themes/<slug>
    let final_dir = themes_root.join(&entry.slug);
    let backup_dir = themes_root.join(format!(".bak-{}-{pid}", entry.slug));
    let _ = fs::remove_dir_all(&backup_dir);
    let had_prev = final_dir.exists();
    if had_prev {
        fs::rename(&final_dir, &backup_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("Falha ao preparar atualização: {e}")
        })?;
    }
    if let Err(e) = fs::rename(&content_dir, &final_dir) {
        if had_prev {
            let _ = fs::rename(&backup_dir, &final_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Falha ao instalar tema: {e}"));
    }
    let _ = fs::remove_dir_all(&backup_dir);
    let _ = fs::remove_dir_all(&stage_dir);

    let loaded = load_external_theme_dir(&final_dir)?;
    if loaded.dash_icon.ends_with(".svg") {
        let svg_src = loaded.dir.join(&loaded.dash_icon);
        if let Some(sym) = cache_symbolic_svg(&loaded.slug, &svg_src) {
            if let Ok(body) = fs::read_to_string(&sym) {
                let wayle_dst = data_dir()
                    .join("wayle/icons/hicolor/scalable/actions")
                    .join(format!("cm-store-{}-symbolic.svg", loaded.slug));
                let _ = write_file_ensuring_dir(&wayle_dst, &body);
            }
        }
    }
    Ok(loaded)
}

/// Removes an installed external theme safely. Returns `true` if it was the currently active theme.
pub fn remove_external_theme(slug: &str) -> Result<bool, String> {
    if !is_valid_slug(slug) {
        return Err(format!("Slug inválido: '{slug}'"));
    }
    let dir = external_themes_dir().join(slug);
    if !dir.is_dir() {
        return Err(format!("Tema externo '{slug}' não está instalado"));
    }
    fs::remove_dir_all(&dir).map_err(|e| format!("Falha ao remover '{slug}': {e}"))?;

    let active_slug = soberano_theme_style::active_external_slug();
    let was_active = active_slug.as_deref() == Some(slug);
    if was_active {
        let cache = cache_dir();
        let _ = fs::remove_file(cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE));
        let _ = fs::remove_file(cache.join(soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE));
        clear_active_variant();
    }
    Ok(was_active)
}

pub fn format_size_mb(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    if bytes < 1024 * 1024 {
        format!("{} KB", (bytes / 1024).max(1))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_and_path_validators_block_traversal_and_junk() {
        assert!(is_valid_slug("dual-obsidian"));
        assert!(is_valid_slug("cyber-2077"));
        assert!(!is_valid_slug("a"));
        assert!(!is_valid_slug("../evil"));
        assert!(!is_valid_slug("UpperCase"));
        assert!(!is_valid_slug("bad--slug"));
        assert!(!is_valid_slug("trailing-"));

        assert!(is_safe_rel_path("wallpaper.webp"));
        assert!(is_safe_rel_path("assets/preview.webp"));
        assert!(!is_safe_rel_path("/etc/passwd"));
        assert!(!is_safe_rel_path("../escape.webp"));
        assert!(!is_safe_rel_path("a/../b.webp"));
    }

    #[test]
    fn url_validator_enforces_https_and_optional_localhost() {
        assert!(is_allowed_url("https://github.com/a/b.tar.zst", false));
        assert!(!is_allowed_url("http://evil.example/a.tar.zst", false));
        assert!(!is_allowed_url("http://127.0.0.1:8080/a.tar.zst", false));
        assert!(is_allowed_url("http://127.0.0.1:8080/a.tar.zst", true));
        assert!(!is_allowed_url("http://evil.example/a.tar.zst", true));
        assert!(!is_allowed_url("file:///etc/passwd", true));
    }

    #[test]
    fn tar_listing_blocks_traversal_absolute_and_symlinks() {
        let ok = "-rw-r--r-- user/user 123 2026-12-08 10:00 theme.toml\n\
                  -rw-r--r-- user/user 456 2026-12-08 10:00 ./wallpaper.webp\n";
        assert_eq!(validate_tar_verbose_listing(ok).unwrap(), 2);

        let evil_dotdot = "-rw-r--r-- user/user 10 2026-12-08 10:00 ../pwned\n";
        assert!(validate_tar_verbose_listing(evil_dotdot).is_err());

        let evil_abs = "-rw-r--r-- user/user 10 2026-12-08 10:00 /etc/cron.d/pwn\n";
        assert!(validate_tar_verbose_listing(evil_abs).is_err());

        let evil_symlink = "lrwxrwxrwx user/user 0 2026-12-08 10:00 link -> /etc/passwd\n";
        assert!(validate_tar_verbose_listing(evil_symlink).is_err());
    }

    #[test]
    fn external_validators_enforce_wayle_071_glsl_300_es_and_matugen_scss() {
        assert!(validate_wayle_layout_no_systray(
            "[[bar.layout]]\nright = [\"systray\", { name = \"sys\", modules = [\"volume\"] }]"
        )
        .is_ok());
        assert!(validate_wayle_layout_no_systray(
            "[[bar.layout]]\nright = [{ name = \"sys\", modules = [\"systray\", \"volume\"] }]"
        )
        .is_err());
        assert!(validate_wayle_layout_no_systray(
            "[[bar.layout]]\nright = [{ name = \"island-status\", modules = [\"weather\", \"systray\", \"control-center\"] }]"
        )
        .is_ok());
        assert!(validate_wayle_layout_no_systray(
            "[[bar.layout]]\nleft = [{ name = \"island-brand\", modules = [\"dashboard\", \"systray\"] }]"
        )
        .is_err());

        assert!(validate_shader_glsl("#version 300 es\nprecision mediump float;\n").is_ok());
        assert!(validate_shader_glsl("#version 330 core\n").is_err());

        assert!(validate_scss_no_hardcoded_hex(
            "/* #ff0000 in comment is fine */\n.bar { border-color: var(--accent); // #123456\n}"
        )
        .is_ok());
        assert!(validate_scss_no_hardcoded_hex(".bar { color: #ff0055; }").is_err());
    }

    #[test]
    fn parse_theme_toml_reads_multiline_layout_and_ui_section() {
        let raw = r#"
            schema = 1
            slug = "dual-obsidian"
            name = "Dual Obsidian"
            tagline = "Trilho Esquerdo + Fita Direita"
            author = "Soberano"
            version = "1.0.0"
            tags = ["dual-edge", "vertical"]
            base_theme_id = 21
            base_preset = 24
            matugen_scheme = "scheme-fidelity"
            wallpaper = "wallpaper.webp"
            bar_scss = "bar.scss"
            wayle_location = "left"
            rounding = 0
            border_size = 2
            wayle_layout = """
[[bar.layout]]
monitor = "*"
left = ["dashboard", "workspaces"]
center = ["clock"]
right = ["volume", "systray"]
"""
            [ui]
            texture_preset = 21
            shell_radius = 0
            card_radius = 0
            font_preset = "mono"
            title_transform = "uppercase"
            studio_title = "DUAL OBSIDIAN // STUDIO"
        "#;
        let ext = parse_theme_toml("dual-obsidian", Path::new("/tmp/dual-obsidian"), raw)
            .expect("valid manifest");
        assert_eq!(ext.slug, "dual-obsidian");
        assert_eq!(ext.base_theme_id, 21);
        assert_eq!(ext.base_preset, 24);
        assert_eq!(ext.tags, vec!["dual-edge", "vertical"]);
        assert!(ext.wayle_layout.as_deref().unwrap().contains("[[bar.layout]]"));
        assert_eq!(ext.studio_title.as_deref(), Some("DUAL OBSIDIAN // STUDIO"));
        assert!(ext.ui_toml.contains("texture_preset = \"21\""));
    }

    #[test]
    fn parse_theme_toml_reads_dark_variant_and_rejects_unsafe_paths() {
        let raw = r#"
slug = "acrylic-studio-clean"
name = "Acrylic Studio Clean"
matugen_light = true
wallpaper = "wallpaper.webp"
preview = "preview.webp"
shader = "shader.glsl"
icon_theme = "Papirus-Light"
[dark]
wallpaper = "wallpaper-dark.webp"
preview = "preview-dark.webp"
shader = "shader-dark.glsl"
icon_theme = "Papirus-Dark"
"#;
        let ext =
            parse_theme_toml("acrylic-studio-clean", Path::new("/tmp/nonexistent"), raw).unwrap();
        let d = ext.dark.as_ref().expect("dark section");
        assert_eq!(d.wallpaper_rel, "wallpaper-dark.webp");
        assert_eq!(d.preview_rel.as_deref(), Some("preview-dark.webp"));
        assert_eq!(ext.shader_for(false), "shader.glsl");
        assert_eq!(ext.shader_for(true), "shader-dark.glsl");
        assert_eq!(ext.icon_theme_for(false), "Papirus-Light");
        assert_eq!(ext.icon_theme_for(true), "Papirus-Dark");
        assert!(!ext.has_dark_variant(), "missing file on disk => unavailable");

        let legacy = "slug = \"legacy\"\nname = \"Legacy\"\nwallpaper = \"wallpaper.webp\"\n";
        let old = parse_theme_toml("legacy", Path::new("/tmp/legacy"), legacy).unwrap();
        assert!(old.dark.is_none());
        assert!(!old.has_dark_variant());
        assert_eq!(old.icon_theme_for(true), "Papirus-Dark");

        let evil = "slug = \"evil\"\nname = \"Evil\"\nwallpaper = \"w.webp\"\n[dark]\nwallpaper = \"../escape.webp\"\n";
        assert!(parse_theme_toml("evil", Path::new("/tmp/evil"), evil).is_err());

        let bad_icon = "slug = \"badicon\"\nname = \"Bad\"\nwallpaper = \"w.webp\"\n[dark]\nwallpaper = \"w2.webp\"\nicon_theme = \"Papirus; rm -rf ~\"\n";
        assert!(parse_theme_toml("badicon", Path::new("/tmp/badicon"), bad_icon).is_err());

        let missing_wp = "slug = \"missing\"\nname = \"Missing\"\nwallpaper = \"w.webp\"\n[dark]\npreview = \"p.webp\"\n";
        assert!(parse_theme_toml("missing", Path::new("/tmp/missing"), missing_wp).is_err());

        let light_raw = r#"
slug = "dark-first"
name = "Dark First"
matugen_light = false
wallpaper = "wallpaper.webp"
icon_theme = "Papirus-Dark"
[light]
wallpaper = "wallpaper-light.webp"
icon_theme = "Papirus-Light"
"#;
        let dark_first =
            parse_theme_toml("dark-first", Path::new("/tmp/nonexistent"), light_raw).unwrap();
        assert!(dark_first.light.is_some());
        assert_eq!(dark_first.icon_theme_for(true), "Papirus-Dark");
        assert_eq!(dark_first.icon_theme_for(false), "Papirus-Light");
        assert!(!dark_first.has_variant(), "missing file on disk => unavailable");

        let bad_light =
            "slug = \"badlight\"\nname = \"Bad\"\nwallpaper = \"w.webp\"\n[light]\npreview = \"p.webp\"\n";
        assert!(parse_theme_toml("badlight", Path::new("/tmp/badlight"), bad_light).is_err());
    }

    #[test]
    fn dark_variant_validates_declared_assets_on_load() {
        let root = std::env::temp_dir().join(format!(
            "soberano-theme-dark-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("theme.toml"),
            r#"
slug = "soberano-theme-dark-test"
name = "Dark Test"
matugen_light = true
wallpaper = "wallpaper.webp"
preview = "preview.webp"
shader = "shader.glsl"
[dark]
wallpaper = "wallpaper-dark.webp"
preview = "preview-dark.webp"
shader = "shader-dark.glsl"
"#,
        )
        .unwrap();
        for f in [
            "wallpaper.webp",
            "preview.webp",
            "wallpaper-dark.webp",
            "preview-dark.webp",
        ] {
            fs::write(root.join(f), b"x").unwrap();
        }
        fs::write(root.join("shader.glsl"), "#version 300 es\n").unwrap();
        fs::write(root.join("shader-dark.glsl"), "#version 300 es\n").unwrap();

        let ext = load_external_theme_dir(&root).expect("valid dark theme");
        assert!(ext.has_dark_variant());
        assert_eq!(ext.wallpaper_path_for(true), root.join("wallpaper-dark.webp"));
        assert_eq!(ext.preview_path_for(true), root.join("preview-dark.webp"));
        assert_eq!(ext.shader_for(true), "shader-dark.glsl");

        fs::remove_file(root.join("wallpaper-dark.webp")).unwrap();
        assert!(load_external_theme_dir(&root).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_theme_toml_supports_hud_mode_wayle_tables_and_blocks_exec_keys() {
        let raw = r#"
            schema = 1
            slug = "quad-test"
            name = "Quad Test"
            wallpaper = "wallpaper.webp"
            hud_mode = "viewfinder"
            replace_base_scss = true
            [wayle.bar]
            bg = "transparent"
            background-opacity = 0
            scale = 0.92
            [wayle.modules.hyprland-workspaces]
            numbering = "roman"
            min-workspace-count = 5
            [wayle.modules.clock]
            icon-show = true
            format = "%H:%M"
        "#;
        let ext = parse_theme_toml("quad-test", Path::new("/tmp/quad-test"), raw)
            .expect("valid v1.9 manifest");
        assert_eq!(ext.hud_mode.as_deref(), Some("viewfinder"));
        assert!(ext.replace_base_scss);
        assert_eq!(ext.wayle_bar_overrides.len(), 3);
        assert_eq!(ext.wayle_module_overrides.len(), 2);
        assert_eq!(ext.wayle_module_overrides[0].0, "hyprland-workspaces");

        let evil = r#"
            slug = "evil-test"
            name = "Evil"
            wallpaper = "wallpaper.webp"
            [wayle.modules.clock]
            left-click = "rm -rf ~"
        "#;
        assert!(parse_theme_toml("evil-test", Path::new("/tmp/evil-test"), evil).is_err());

        let bad_hud = r#"
            slug = "bad-hud"
            name = "Bad"
            wallpaper = "wallpaper.webp"
            hud_mode = "$(whoami)"
        "#;
        assert!(parse_theme_toml("bad-hud", Path::new("/tmp/bad-hud"), bad_hud).is_err());
        for mode in [
            "yamanote-station",
            "ruled-marginalia",
            "op1-scope",
            "eink-folio",
            "celadon-seal",
            "alpine-compass",
            "combine-citadel",
            "aperture-overgrown",
            "hev-biosuit",
            "cs-tactical",
            "ancient-battle",
            "mannco-brass",
            "cassette-deck",
            "cad-schematic",
            "vfd-spectrum",
            "copper-astrolabe",
            "acrylic-rings",
            "phosphor-matrix",
            "terracotta-sundial",
            "hydrophone-strip",
        ] {
            assert!(is_valid_hud_mode(mode), "missing hud_mode {mode}");
        }
    }

    #[test]
    fn min_soberano_parses_and_compares_semver() {
        let raw = r#"
            slug = "future-test"
            name = "Future"
            wallpaper = "wallpaper.webp"
            min_soberano = "2.1.0"
        "#;
        let ext = parse_theme_toml("future-test", Path::new("/tmp/future-test"), raw)
            .expect("valid manifest with min_soberano");
        assert_eq!(ext.min_soberano.as_deref(), Some("2.1.0"));
        assert!(semver_lt("1.9.2", "2.0.0"));
        assert!(semver_lt("2.0.1", "2.1.0"));
        assert!(!semver_lt("2.0.1", "2.0.0"));
        assert!(!semver_lt("v2.0.1", "2.0.1"));
        assert!(is_version_newer("3.2.1", "1.0.0"));
        assert!(is_version_newer("3.2.1.1", "3.2.1"));
        assert!(!is_version_newer("3.2.1", "3.2.1"));
        assert!(!is_version_newer("3.2.0", "3.2.1"));
    }

    #[test]
    fn store_emblem_url_and_svg_sanitization_preserve_symbolic_semantics() {
        let entry = StoreEntry {
            slug: "solaris-frame".to_string(),
            name: "Solaris Frame".to_string(),
            tagline: String::new(),
            author: String::new(),
            version: "3.0.1".to_string(),
            min_soberano: None,
            size_bytes: 1024,
            tags: Vec::new(),
            preview_url: "https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main/previews/solaris-frame.webp".to_string(),
            archive_url: "https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main/packages/solaris-frame.tar.zst".to_string(),
            sha256: "a".repeat(64),
        };
        assert_eq!(
            resolve_store_emblem_url(&entry).as_deref(),
            Some("https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main/themes/solaris-frame/emblem.svg")
        );
        let cleaned = sanitize_symbolic_svg("<svg><path fill=\"rgb(0,0,0)\"/></svg>").unwrap();
        assert!(cleaned.contains("currentColor"));
        assert!(sanitize_symbolic_svg("<svg><script>alert(1)</script></svg>").is_none());
    }
}
