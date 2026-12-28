//! Shared 23-theme adaptive visual grammar for the Soberano GTK4 Rust suite.
//!
//! Zero external crate dependencies. Every style is 100% wallpaper-adaptive via
//! Matugen tokens (zero hardcoded theme `#rrggbb` hex colors in generated CSS).

use std::env;
use std::fs;
use std::path::PathBuf;

pub const THEME_COUNT: u8 = 23;
pub const MATERIAL_COUNT: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeUiStyle {
    pub theme_id: u8,
    pub slug: &'static str,
    pub display_name: &'static str,
    pub shell_bg_alpha: f32,
    pub shell_border_alpha: f32,
    pub neutral_shell_border: bool,
    pub shell_bw: u8,
    pub shell_radius: u16,
    pub card_radius: u16,
    pub control_radius: u16,
    pub pill_radius: u16,
    pub thumb_radius: u16,
    pub font_family: &'static str,
    pub title_transform: &'static str,
    pub letter_spacing: &'static str,
}

pub const ACTIVE_THEME_FILE: &str = "soberano_active_theme.txt";
pub const ACTIVE_EXT_SLUG_FILE: &str = "soberano_active_ext_theme.txt";
pub const ACTIVE_UI_OVERRIDE_FILE: &str = "soberano_active_theme_ui.toml";
pub const ACTIVE_FONT_FILE: &str = "soberano_active_font.txt";
pub const MATUGEN_LIGHT_FILE: &str = "soberano_matugen_light.txt";
pub const LAUNCHER_LAYOUT_FILE: &str = "soberano_launcher_layout.txt";
pub const LAUNCHER_MATERIAL_FILE: &str = "soberano_launcher_material.txt";
pub const LAUNCHER_SOUND_FILE: &str = "soberano_launcher_sound.txt";
pub const LAUNCHER_EXT_DEFAULTS_FILE: &str = "soberano_launcher_ext_defaults.txt";
pub const STEAM_LAYOUT_FILE: &str = "soberano_steam_layout.txt";
pub const STEAM_MATERIAL_FILE: &str = "soberano_steam_material.txt";
pub const STEAM_SCALE_FILE: &str = "soberano_steam_scale.txt";
pub const STEAM_OPACITY_FILE: &str = "soberano_steam_opacity.txt";
pub const APP_THEMES_FILE: &str = "soberano_app_themes.toml";

/// Configures GTK4/GDK4 for instant bare-metal cold-start latency on Wayland:
/// skips GPU Vulkan/EGL/GL context creation, disables synchronous AT-SPI D-Bus
/// handshakes, and caps librsvg Rayon worker pools to 2 threads. Hyprland still
/// composites window animations, blur, and GLSL screen shaders on GPU at full
/// refresh rate.
pub fn init_fast_gtk_env() {
    init_fast_gtk_env_inner(true);
}

/// Same as `init_fast_gtk_env`, but keeps `__GLX_VENDOR_LIBRARY_NAME` intact
/// for tools that may spawn external OpenGL/Vulkan user apps or games.
pub fn init_fast_gtk_env_preserving_glx() {
    init_fast_gtk_env_inner(false);
}

fn init_fast_gtk_env_inner(clear_glx: bool) {
    if env::var_os("GSK_RENDERER").is_none() {
        env::set_var("GSK_RENDERER", "cairo");
    }
    if env::var_os("GDK_DISABLE").is_none() {
        env::set_var("GDK_DISABLE", "vulkan,gl,dmabuf");
    }
    if env::var_os("GTK_A11Y").is_none() {
        env::set_var("GTK_A11Y", "none");
    }
    if env::var_os("RAYON_NUM_THREADS").is_none() {
        env::set_var("RAYON_NUM_THREADS", "2");
    }
    if clear_glx {
        env::remove_var("__GLX_VENDOR_LIBRARY_NAME");
    }
}

/// Returns `true` when the currently applied theme uses Matugen light mode.
///
/// The cache marker written by `soberano-theme-rs` is authoritative; when it is
/// missing (e.g. `~/.cache` was cleared), fall back to the luminance of the
/// applied GTK palette so light themes keep light-adaptive surfaces.
pub fn is_light_theme_active() -> bool {
    if let Ok(raw) = fs::read_to_string(cache_dir().join(MATUGEN_LIGHT_FILE)) {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("true") {
            return true;
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return false;
        }
    }
    let config_dir = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config"));
    let css = match fs::read_to_string(config_dir.join("gtk-4.0/colors.css")) {
        Ok(css) => css,
        Err(_) => return false,
    };
    css_window_bg_is_light(&css).unwrap_or(false)
}

/// Parses `@define-color window_bg_color #rrggbb;` and classifies its perceived
/// luminance using the same 0.45 threshold as the dashboard and cockpit.
fn css_window_bg_is_light(css: &str) -> Option<bool> {
    for line in css.lines() {
        let rest = match line.trim().strip_prefix("@define-color window_bg_color ") {
            Some(rest) => rest,
            None => continue,
        };
        let hex = rest.trim().trim_end_matches(';');
        let hex = match hex.strip_prefix('#') {
            Some(hex) if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) => hex,
            _ => return None,
        };
        let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok();
        let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
        let luminance = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) / 255.0;
        return Some(luminance > 0.45);
    }
    None
}

/// Reads the active Soberano theme ID (`1..=23`) from `~/.cache/soberano_active_theme.txt`.
pub fn active_theme_id() -> u8 {
    let cache = cache_dir();
    fs::read_to_string(cache.join(ACTIVE_THEME_FILE))
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .filter(|&id| (1..=THEME_COUNT).contains(&id))
        .unwrap_or(1)
}

/// Returns the active external store theme slug if an external theme is currently active.
pub fn active_external_slug() -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join(ACTIVE_EXT_SLUG_FILE)).ok()?;
    let slug = raw.trim();
    if slug.len() >= 2
        && slug.len() <= 48
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        Some(slug.to_string())
    } else {
        None
    }
}

fn cache_dir() -> PathBuf {
    env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".cache"))
}

pub fn map_font_preset(preset: &str) -> Option<&'static str> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "sans" | "inter" => Some("'Inter Variable', 'Inter', 'Noto Sans', sans-serif"),
        "mono" | "jetbrains" => Some("'JetBrainsMono Nerd Font', monospace"),
        "serif" | "source-serif" => Some("'Source Serif 4', 'Noto Serif', serif"),
        "editorial" | "liberation" => Some("'Liberation Sans', 'Noto Sans', sans-serif"),
        "space-mono" => Some("'SpaceMono Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "nunito" => Some("'Nunito', 'Noto Sans', sans-serif"),
        "atkinson" => Some("'Atkinson Hyperlegible', 'Noto Sans', sans-serif"),
        "montserrat" => Some("'Montserrat', 'Noto Sans', sans-serif"),
        "lato" => Some("'Lato', 'Noto Sans', sans-serif"),
        "eurofurence" => Some("'eurofurence', 'Noto Sans', sans-serif"),
        "source-sans" => Some("'Source Sans 3', 'Noto Sans', sans-serif"),
        "cascadia" => Some("'Cascadia Code', 'JetBrainsMono Nerd Font', monospace"),
        "terminess" | "terminus" => Some("'Terminess Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "open-sans" => Some("'Open Sans', 'Noto Sans', sans-serif"),
        "roboto" => Some("'Roboto', 'Noto Sans', sans-serif"),
        "fira-mono" => Some("'Fira Mono', 'JetBrainsMono Nerd Font', monospace"),
        "inconsolata" => Some("'Inconsolata', 'JetBrainsMono Nerd Font', monospace"),
        "fantasque" => Some("'Fantasque Sans Mono', 'JetBrainsMono Nerd Font', monospace"),
        "cormorant" => Some("'Cormorant Garamond', 'Noto Serif', serif"),
        "libertine" => Some("'Linux Libertine', 'Noto Serif', serif"),
        "anonymous" => Some("'Anonymous Pro', 'JetBrainsMono Nerd Font', monospace"),
        "fira-sans" => Some("'Fira Sans', 'Noto Sans', sans-serif"),
        "mononoki" => Some("'Mononoki Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "ubuntu" => Some("'Ubuntu', 'Noto Sans', sans-serif"),
        "source-code-pro" => Some("'Source Code Pro', 'JetBrainsMono Nerd Font', monospace"),
        "fira-code" => Some("'Fira Code', 'JetBrainsMono Nerd Font', monospace"),
        "crimson-pro" => Some("'Crimson Pro', 'Noto Serif', serif"),
        "gentium" => Some("'Gentium Plus', 'Noto Serif', serif"),
        "hack" => Some("'Hack', 'JetBrainsMono Nerd Font', monospace"),
        // Store exclusive typography (49/49 total distinct Arch extra families)
        "ipaex" | "ipaexgothic" => Some("'IPAexGothic', 'Noto Sans CJK JP', sans-serif"),
        "iawriter" | "iawriter-duo" => Some("'iMWritingDuo Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "geist-mono" | "geist" => Some("'GeistMono Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "caladea" => Some("'Caladea', 'Noto Serif', serif"),
        "junicode" => Some("'Junicode', 'Noto Serif', serif"),
        "overpass" => Some("'Overpass', 'Noto Sans', sans-serif"),
        "ibm-plex" | "plex-mono" => Some("'IBM Plex Mono', 'JetBrainsMono Nerd Font', monospace"),
        "arimo" => Some("'Arimo Nerd Font', 'Noto Sans', sans-serif"),
        "3270" | "ibm3270" => Some("'3270 Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "charis" => Some("'Charis', 'Noto Serif', serif"),
        "carlito" => Some("'Carlito', 'Noto Sans', sans-serif"),
        "0xproto" => Some("'0xProto Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "bigblue" | "bigblue437" => Some("'BigBlueTerm437 Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "commit-mono" => Some("'CommitMono Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "hasklig" | "hasklug" => Some("'Hasklug Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "hermit" | "hurmit" => Some("'Hurmit Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "victor-mono" => Some("'VictorMono Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "d2coding" => Some("'D2KodingLigature Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "monaspace" | "monaspace-argon" => Some("'Monaspace Argon', 'JetBrainsMono Nerd Font', monospace"),
        "gomono" | "go-mono" => Some("'GoMono Nerd Font', 'JetBrainsMono Nerd Font', monospace"),
        "libertinus" | "libertinus-serif" => Some("'Libertinus Serif', 'Noto Serif', serif"),
        _ => None,
    }
}

/// Extracts the primary unquoted font family name from a CSS `font_family` stack
/// (e.g., `"'Crimson Pro', 'Noto Serif', serif"` -> `"Crimson Pro"`).
pub fn primary_font_name(font_stack: &str) -> &str {
    font_stack
        .split(',')
        .next()
        .unwrap_or("JetBrainsMono Nerd Font")
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
}

fn map_letter_spacing(val: &str) -> Option<&'static str> {
    match val.trim() {
        "0.2px" => Some("0.2px"),
        "0.3px" => Some("0.3px"),
        "0.35px" => Some("0.35px"),
        "0.4px" => Some("0.4px"),
        "0.6px" => Some("0.6px"),
        "0.75px" => Some("0.75px"),
        "0.8px" | "0.85px" => Some("0.85px"),
        "0.9px" | "0.95px" => Some("0.95px"),
        "1.0px" | "1.1px" => Some("1.1px"),
        _ => None,
    }
}

/// Loads Matugen `@define-color` lines from `~/.config/gtk-4.0/colors.css`
/// (with fallback to `gtk.css` and a dark neutral slate palette if missing).
pub fn load_matugen_gtk_css() -> String {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let base = PathBuf::from(home).join(".config/gtk-4.0");
    for filename in ["colors.css", "gtk.css"] {
        if let Ok(content) = fs::read_to_string(base.join(filename)) {
            let defines: Vec<&str> = content
                .lines()
                .filter(|l| l.trim_start().starts_with("@define-color"))
                .collect();
            if !defines.is_empty() {
                let mut out = defines.join("\n");
                out.push('\n');
                if !out.contains("destructive_color") {
                    out.push_str("@define-color destructive_color #ffb4ab;\n");
                }
                if !out.contains("accent_fg_color") {
                    out.push_str("@define-color accent_fg_color #0c1016;\n");
                }
                if !out.contains("headerbar_bg_color") {
                    out.push_str("@define-color headerbar_bg_color #1c2026;\n");
                }
                return out;
            }
        }
    }
    String::from(
        "@define-color accent_color #8cb4e8;\n\
         @define-color accent_fg_color #0c1016;\n\
         @define-color window_bg_color #12151a;\n\
         @define-color window_fg_color #e4e8f0;\n\
         @define-color card_bg_color #1d222b;\n\
         @define-color headerbar_bg_color #1a1f27;\n\
         @define-color destructive_color #ffb4ab;\n",
    )
}

impl ThemeUiStyle {
    /// Returns the active theme's visual grammar, applying validated overrides
    /// from `~/.cache/soberano_active_theme_ui.toml` when an external Store theme is active.
    pub fn active() -> Self {
        let base = Self::for_theme(active_theme_id());
        if let Ok(raw) = fs::read_to_string(cache_dir().join(ACTIVE_UI_OVERRIDE_FILE)) {
            if !raw.trim().is_empty() {
                return base.with_override_toml(&raw);
            }
        }
        base
    }

    /// Applies validated `[ui]` key=value overrides from an external theme manifest.
    /// Rejects arbitrary CSS strings to prevent injection from untrusted themes.
    pub fn with_override_toml(mut self, raw: &str) -> Self {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match key {
                "texture_preset" => {
                    if let Ok(id) = val.parse::<u8>() {
                        if (1..=MATERIAL_COUNT).contains(&id) {
                            self.theme_id = id;
                        }
                    }
                }
                "shell_bg_alpha" => {
                    if let Ok(a) = val.parse::<f32>() {
                        if (0.72..=0.99).contains(&a) {
                            self.shell_bg_alpha = a;
                        }
                    }
                }
                "shell_border_alpha" => {
                    if let Ok(a) = val.parse::<f32>() {
                        if (0.15..=0.98).contains(&a) {
                            self.shell_border_alpha = a;
                        }
                    }
                }
                "neutral_shell_border" => {
                    if let Ok(b) = val.parse::<bool>() {
                        self.neutral_shell_border = b;
                    }
                }
                "shell_bw" => {
                    if let Ok(bw) = val.parse::<u8>() {
                        if (1..=3).contains(&bw) {
                            self.shell_bw = bw;
                        }
                    }
                }
                "shell_radius" => {
                    if let Ok(r) = val.parse::<u16>() {
                        self.shell_radius = r.min(28);
                    }
                }
                "card_radius" => {
                    if let Ok(r) = val.parse::<u16>() {
                        self.card_radius = r.min(24);
                    }
                }
                "control_radius" => {
                    if let Ok(r) = val.parse::<u16>() {
                        self.control_radius = r.min(999);
                    }
                }
                "pill_radius" => {
                    if let Ok(r) = val.parse::<u16>() {
                        self.pill_radius = r.min(999);
                    }
                }
                "thumb_radius" => {
                    if let Ok(r) = val.parse::<u16>() {
                        self.thumb_radius = r.min(20);
                    }
                }
                "font_preset" => {
                    if let Some(ff) = map_font_preset(val) {
                        self.font_family = ff;
                    }
                }
                "title_transform" => match val {
                    "uppercase" => self.title_transform = "uppercase",
                    "none" => self.title_transform = "none",
                    _ => {}
                },
                "letter_spacing" => {
                    if let Some(ls) = map_letter_spacing(val) {
                        self.letter_spacing = ls;
                    }
                }
                _ => {}
            }
        }
        self
    }

    /// Returns the visual grammar for a specific theme ID (`1..=23`).
    pub fn for_theme(theme_id: u8) -> Self {
        match theme_id {
            1 => Self {
                theme_id: 1,
                slug: "nordic",
                display_name: "Nordic Slate",
                shell_bg_alpha: 0.95,
                shell_border_alpha: 0.44,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 14,
                card_radius: 10,
                control_radius: 10,
                pill_radius: 8,
                thumb_radius: 8,
                font_family: "'Inter Variable', 'Inter', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.35px",
            },
            2 => Self {
                theme_id: 2,
                slug: "cyberpunk",
                display_name: "Cyberpunk Glow",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.85,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'SpaceMono Nerd Font', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.95px",
            },
            3 => Self {
                theme_id: 3,
                slug: "catppuccin",
                display_name: "Catppuccin Velvet",
                shell_bg_alpha: 0.95,
                shell_border_alpha: 0.50,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 18,
                card_radius: 14,
                control_radius: 14,
                pill_radius: 999,
                thumb_radius: 10,
                font_family: "'Nunito', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.3px",
            },
            4 => Self {
                theme_id: 4,
                slug: "japanese",
                display_name: "Japanese Minimalist",
                shell_bg_alpha: 0.95,
                shell_border_alpha: 0.48,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 6,
                card_radius: 4,
                control_radius: 4,
                pill_radius: 3,
                thumb_radius: 3,
                font_family: "'Source Serif 4', 'Noto Serif', serif",
                title_transform: "none",
                letter_spacing: "0.6px",
            },
            5 => Self {
                theme_id: 5,
                slug: "everforest",
                display_name: "Everforest Mist",
                shell_bg_alpha: 0.95,
                shell_border_alpha: 0.48,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 14,
                card_radius: 11,
                control_radius: 10,
                pill_radius: 8,
                thumb_radius: 9,
                font_family: "'Atkinson Hyperlegible', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.3px",
            },
            6 => Self {
                theme_id: 6,
                slug: "crimson",
                display_name: "Crimson Eclipse",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.72,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 8,
                card_radius: 6,
                control_radius: 6,
                pill_radius: 4,
                thumb_radius: 4,
                font_family: "'Montserrat', 'Noto Sans', sans-serif",
                title_transform: "uppercase",
                letter_spacing: "0.75px",
            },
            7 => Self {
                theme_id: 7,
                slug: "aurora",
                display_name: "Aurora Soundstage",
                shell_bg_alpha: 0.93,
                shell_border_alpha: 0.62,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 20,
                card_radius: 15,
                control_radius: 999,
                pill_radius: 999,
                thumb_radius: 12,
                font_family: "'Lato', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.35px",
            },
            8 => Self {
                theme_id: 8,
                slug: "sakura",
                display_name: "Tokyo Sakura",
                shell_bg_alpha: 0.94,
                shell_border_alpha: 0.56,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 18,
                card_radius: 13,
                control_radius: 999,
                pill_radius: 999,
                thumb_radius: 10,
                font_family: "'eurofurence', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.4px",
            },
            9 => Self {
                theme_id: 9,
                slug: "glass",
                display_name: "Glassmorphism Frost",
                shell_bg_alpha: 0.84,
                shell_border_alpha: 0.52,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 20,
                card_radius: 14,
                control_radius: 14,
                pill_radius: 999,
                thumb_radius: 11,
                font_family: "'Source Sans 3', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.35px",
            },
            10 => Self {
                theme_id: 10,
                slug: "rog",
                display_name: "ROG Cyber-HUD",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.82,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 4,
                card_radius: 3,
                control_radius: 3,
                pill_radius: 2,
                thumb_radius: 2,
                font_family: "'Cascadia Code', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.9px",
            },
            11 => Self {
                theme_id: 11,
                slug: "swiss",
                display_name: "Swiss Editorial",
                shell_bg_alpha: 0.97,
                shell_border_alpha: 0.72,
                neutral_shell_border: true,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Liberation Sans', 'Noto Sans', sans-serif",
                title_transform: "uppercase",
                letter_spacing: "1.1px",
            },
            12 => Self {
                theme_id: 12,
                slug: "retro",
                display_name: "Retro Terminal",
                shell_bg_alpha: 0.97,
                shell_border_alpha: 0.84,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Terminess Nerd Font', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "1.0px",
            },
            13 => Self {
                theme_id: 13,
                slug: "archipelago",
                display_name: "Archipelago Float",
                shell_bg_alpha: 0.94,
                shell_border_alpha: 0.56,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 20,
                card_radius: 14,
                control_radius: 999,
                pill_radius: 999,
                thumb_radius: 12,
                font_family: "'Open Sans', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.3px",
            },
            14 => Self {
                theme_id: 14,
                slug: "macos",
                display_name: "macOS Dock",
                shell_bg_alpha: 0.91,
                shell_border_alpha: 0.42,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 18,
                card_radius: 13,
                control_radius: 12,
                pill_radius: 999,
                thumb_radius: 10,
                font_family: "'Roboto', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.2px",
            },
            15 => Self {
                theme_id: 15,
                slug: "stealth",
                display_name: "Stealth Dark",
                shell_bg_alpha: 0.97,
                shell_border_alpha: 0.28,
                neutral_shell_border: true,
                shell_bw: 1,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Fira Mono', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.85px",
            },
            16 => Self {
                theme_id: 16,
                slug: "blueprint",
                display_name: "Blueprint Cyanotype",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.80,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Inconsolata', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.9px",
            },
            17 => Self {
                theme_id: 17,
                slug: "portal",
                display_name: "Portal C-137",
                shell_bg_alpha: 0.95,
                shell_border_alpha: 0.80,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 16,
                card_radius: 12,
                control_radius: 12,
                pill_radius: 999,
                thumb_radius: 9,
                font_family: "'Fantasque Sans Mono', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.7px",
            },
            18 => Self {
                theme_id: 18,
                slug: "baphomet",
                display_name: "Baphomet Sigil",
                shell_bg_alpha: 0.97,
                shell_border_alpha: 0.78,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 4,
                card_radius: 3,
                control_radius: 3,
                pill_radius: 2,
                thumb_radius: 2,
                font_family: "'Cormorant Garamond', 'Noto Serif', serif",
                title_transform: "uppercase",
                letter_spacing: "1.1px",
            },
            19 => Self {
                theme_id: 19,
                slug: "chronos",
                display_name: "Chronos Astrolabe",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.74,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 8,
                card_radius: 6,
                control_radius: 6,
                pill_radius: 4,
                thumb_radius: 5,
                font_family: "'Linux Libertine', 'Noto Serif', serif",
                title_transform: "uppercase",
                letter_spacing: "0.85px",
            },
            20 => Self {
                theme_id: 20,
                slug: "sonar",
                display_name: "Radar Sonar",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.76,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Anonymous Pro', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.95px",
            },
            21 => Self {
                theme_id: 21,
                slug: "origami",
                display_name: "Origami Paper",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.74,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 0,
                card_radius: 0,
                control_radius: 0,
                pill_radius: 0,
                thumb_radius: 0,
                font_family: "'Fira Sans', 'Noto Sans', sans-serif",
                title_transform: "uppercase",
                letter_spacing: "0.8px",
            },
            22 => Self {
                theme_id: 22,
                slug: "tape",
                display_name: "Synthwave Tape",
                shell_bg_alpha: 0.96,
                shell_border_alpha: 0.78,
                neutral_shell_border: false,
                shell_bw: 2,
                shell_radius: 6,
                card_radius: 4,
                control_radius: 4,
                pill_radius: 3,
                thumb_radius: 3,
                font_family: "'Mononoki Nerd Font', 'JetBrainsMono Nerd Font', monospace",
                title_transform: "uppercase",
                letter_spacing: "0.85px",
            },
            23 => Self {
                theme_id: 23,
                slug: "biolum",
                display_name: "Biolum Reef",
                shell_bg_alpha: 0.92,
                shell_border_alpha: 0.68,
                neutral_shell_border: false,
                shell_bw: 1,
                shell_radius: 22,
                card_radius: 16,
                control_radius: 999,
                pill_radius: 999,
                thumb_radius: 12,
                font_family: "'Ubuntu', 'Noto Sans', sans-serif",
                title_transform: "none",
                letter_spacing: "0.4px",
            },
            _ => Self::for_theme(1),
        }
    }

    pub fn shell_bg_css(&self, bg_token: &str) -> String {
        format!("alpha({bg_token}, {:.2})", self.shell_bg_alpha)
    }

    pub fn shell_border_css(&self, accent_token: &str, fg_token: &str) -> String {
        let tok = if self.neutral_shell_border {
            fg_token
        } else {
            accent_token
        };
        format!("alpha({tok}, {:.2})", self.shell_border_alpha)
    }

    /// Generates theme-specific shell & card textures, bevels, and ambient glows
    /// using standard GTK4 `@accent_color` / `@window_fg_color` named tokens.
    pub fn texture_css(&self, shell_sel: &str, card_sel: &str) -> String {
        self.texture_css_with_tokens(shell_sel, card_sel, "@accent_color", "@window_fg_color")
    }

    /// Generates theme-specific shell & card textures parameterized by arbitrary
    /// Matugen color tokens (either `@accent_color` or resolved `#rrggbb` hex).
    pub fn texture_css_with_tokens(
        &self,
        shell_sel: &str,
        card_sel: &str,
        accent: &str,
        fg: &str,
    ) -> String {
        match self.theme_id {
            1 => format!(
                "{shell_sel} {{ box-shadow: 0 22px 54px rgba(0, 0, 0, 0.58), inset 0 1px 0 alpha(white, 0.08); }}"
            ),
            2 => format!(
                "{shell_sel} {{ \
                    background-image: repeating-linear-gradient(135deg, alpha({accent}, 0.07) 0px, alpha({accent}, 0.07) 1px, transparent 1px, transparent 16px); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.74), 0 0 22px alpha({accent}, 0.24), inset 0 2px 0 alpha({accent}, 0.60); \
                }}\n\
                {card_sel} {{ border-left: 3px solid alpha({accent}, 0.80); }}"
            ),
            3 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 18% 8%, alpha({accent}, 0.14), transparent 52%); \
                    box-shadow: 0 22px 58px rgba(0, 0, 0, 0.56), inset 0 1px 0 alpha(white, 0.09); \
                }}"
            ),
            4 => format!(
                "{shell_sel} {{ \
                    background-image: repeating-linear-gradient(90deg, alpha({fg}, 0.025) 0px, alpha({fg}, 0.025) 1px, transparent 1px, transparent 22px); \
                    box-shadow: 0 20px 52px rgba(0, 0, 0, 0.62), inset 0 0 0 1px alpha({accent}, 0.18); \
                }}\n\
                {card_sel} {{ border-left: 2px solid alpha({accent}, 0.52); }}"
            ),
            5 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 14% 12%, alpha({accent}, 0.12), transparent 54%); \
                    box-shadow: 0 22px 56px rgba(0, 0, 0, 0.58), inset 0 1px 0 alpha({accent}, 0.18); \
                }}"
            ),
            6 => format!(
                "{shell_sel} {{ \
                    border-top: 3px solid alpha({accent}, 0.90); \
                    border-bottom: 2px solid alpha({accent}, 0.65); \
                    background-image: radial-gradient(circle at 50% 0%, alpha({accent}, 0.20), transparent 46%); \
                    box-shadow: 0 24px 62px rgba(0, 0, 0, 0.74), 0 0 24px alpha({accent}, 0.18); \
                }}"
            ),
            7 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 14% 0%, alpha({accent}, 0.20), transparent 52%), \
                                      radial-gradient(circle at 86% 100%, alpha({accent}, 0.14), transparent 48%); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.62), inset 0 1px 0 alpha({accent}, 0.30); \
                }}"
            ),
            8 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(148deg, alpha({accent}, 0.14), transparent 50%); \
                    box-shadow: 0 22px 58px rgba(0, 0, 0, 0.58), inset 0 1px 0 alpha(white, 0.10); \
                }}"
            ),
            9 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(135deg, alpha(white, 0.12), alpha({accent}, 0.08) 45%, alpha(white, 0.03)); \
                    box-shadow: 0 26px 68px rgba(0, 0, 0, 0.58), inset 0 1px 0 alpha(white, 0.24); \
                }}\n\
                {card_sel} {{ background-image: linear-gradient(145deg, alpha(white, 0.08), alpha(white, 0.02)); }}"
            ),
            10 => format!(
                "{shell_sel} {{ \
                    border-top: 3px solid {accent}; \
                    background-image: repeating-linear-gradient(135deg, alpha({accent}, 0.05) 0px, alpha({accent}, 0.05) 1px, transparent 1px, transparent 20px); \
                    box-shadow: 0 24px 62px rgba(0, 0, 0, 0.76), 0 0 18px alpha({accent}, 0.22); \
                }}\n\
                {card_sel} {{ border-left: 2px solid alpha({accent}, 0.78); }}"
            ),
            11 => format!(
                "{shell_sel} {{ \
                    border-top: 4px solid {accent}; \
                    box-shadow: 0 20px 54px rgba(0, 0, 0, 0.66); \
                }}\n\
                {card_sel} {{ border-top: 2px solid alpha({fg}, 0.28); }}"
            ),
            12 => format!(
                "{shell_sel} {{ \
                    background-image: repeating-linear-gradient(0deg, alpha({accent}, 0.05) 0px, alpha({accent}, 0.05) 1px, transparent 1px, transparent 4px); \
                    box-shadow: 0 22px 60px rgba(0, 0, 0, 0.80), 0 0 20px alpha({accent}, 0.18), inset 0 0 0 1px alpha({accent}, 0.30); \
                }}"
            ),
            13 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 50% 0%, alpha({accent}, 0.15), transparent 54%); \
                    box-shadow: 0 26px 64px rgba(0, 0, 0, 0.60), inset 0 1px 0 alpha(white, 0.14); \
                }}"
            ),
            14 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(180deg, alpha(white, 0.08), transparent 28%); \
                    box-shadow: 0 26px 66px rgba(0, 0, 0, 0.60), inset 0 1px 0 alpha(white, 0.18); \
                }}"
            ),
            15 => format!(
                "{shell_sel} {{ \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.82), inset 0 1px 0 alpha({fg}, 0.08); \
                }}"
            ),
            16 => format!(
                "{shell_sel} {{ \
                    background-image: \
                        repeating-linear-gradient(90deg, alpha({accent}, 0.07) 0px, alpha({accent}, 0.07) 1px, transparent 1px, transparent 28px), \
                        repeating-linear-gradient(0deg, alpha({accent}, 0.07) 0px, alpha({accent}, 0.07) 1px, transparent 1px, transparent 28px); \
                    box-shadow: 0 22px 60px rgba(0, 0, 0, 0.72), inset 0 0 0 2px alpha({accent}, 0.20); \
                }}\n\
                {card_sel} {{ border-left: 2px solid alpha({accent}, 0.70); }}"
            ),
            17 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 86% 10%, alpha({accent}, 0.24), transparent 44%); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.72), 0 0 26px alpha({accent}, 0.22), inset 0 0 0 1px alpha({accent}, 0.30); \
                }}"
            ),
            18 => format!(
                "{shell_sel} {{ \
                    border-top: 3px solid alpha({accent}, 0.90); \
                    background-image: radial-gradient(circle at 50% 0%, alpha({accent}, 0.18), transparent 48%); \
                    box-shadow: 0 26px 68px rgba(0, 0, 0, 0.82), inset 0 0 0 2px rgba(0, 0, 0, 0.48), inset 0 0 0 3px alpha({accent}, 0.34); \
                }}\n\
                {card_sel} {{ border-top: 2px solid alpha({accent}, 0.56); }}"
            ),
            19 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 50% 6%, alpha({accent}, 0.16), transparent 50%); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.74), inset 0 0 0 2px rgba(0, 0, 0, 0.40), inset 0 0 0 3px alpha({accent}, 0.28); \
                }}\n\
                {card_sel} {{ border-top: 1px solid alpha({accent}, 0.48); }}"
            ),
            20 => format!(
                "{shell_sel} {{ \
                    background-image: \
                        repeating-linear-gradient(90deg, alpha({accent}, 0.05) 0px, alpha({accent}, 0.05) 1px, transparent 1px, transparent 36px), \
                        repeating-linear-gradient(0deg, alpha({accent}, 0.05) 0px, alpha({accent}, 0.05) 1px, transparent 1px, transparent 36px); \
                    box-shadow: 0 22px 62px rgba(0, 0, 0, 0.78), 0 0 18px alpha({accent}, 0.18), inset 0 1px 0 alpha({accent}, 0.35); \
                }}\n\
                {card_sel} {{ border-left: 2px solid alpha({accent}, 0.72); }}"
            ),
            21 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(128deg, alpha({accent}, 0.10) 0%, transparent 46%, alpha({fg}, 0.03) 46.1%, transparent 100%); \
                    box-shadow: 0 22px 58px rgba(0, 0, 0, 0.70), inset 0 1px 0 alpha({accent}, 0.28); \
                }}\n\
                {card_sel} {{ border-left: 3px solid alpha({accent}, 0.76); }}"
            ),
            22 => format!(
                "{shell_sel} {{ \
                    border-top: 3px solid alpha({accent}, 0.88); \
                    border-bottom: 3px solid alpha({accent}, 0.64); \
                    background-image: repeating-linear-gradient(180deg, alpha({fg}, 0.025) 0px, alpha({fg}, 0.025) 2px, transparent 2px, transparent 6px); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.76), 0 0 20px alpha({accent}, 0.20); \
                }}"
            ),
            23 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 82% 14%, alpha({accent}, 0.22), transparent 56%); \
                    box-shadow: 0 26px 68px rgba(0, 0, 0, 0.66), inset 0 1px 0 alpha({accent}, 0.36); \
                }}\n\
                {card_sel} {{ background-image: linear-gradient(155deg, alpha({accent}, 0.10), alpha({fg}, 0.02) 72%); }}"
            ),
            // 24: Japanese Railway Enamel Signage (hard ink edge, solid zero-blur offset shadow)
            24 => format!(
                "{shell_sel} {{ \
                    border-top: 4px solid {accent}; \
                    box-shadow: 6px 6px 0 alpha({fg}, 0.88), inset 0 -2px 0 alpha({fg}, 0.18); \
                }}\n\
                {card_sel} {{ \
                    border: 2px solid alpha({fg}, 0.85); \
                    box-shadow: 3px 3px 0 alpha({accent}, 0.82); \
                }}"
            ),
            // 25: Ruled Notebook Paper (light ruled horizontal lines + left margin ink rule)
            25 => format!(
                "{shell_sel} {{ \
                    background-image: \
                        linear-gradient(90deg, transparent 34px, alpha({accent}, 0.32) 34px, alpha({accent}, 0.32) 35px, transparent 35px), \
                        repeating-linear-gradient(0deg, alpha({fg}, 0.10) 0px, alpha({fg}, 0.10) 1px, transparent 1px, transparent 22px); \
                    box-shadow: 5px 5px 0 alpha({fg}, 0.82); \
                }}\n\
                {card_sel} {{ border: 2px solid alpha({fg}, 0.82); box-shadow: 3px 3px 0 alpha({fg}, 0.25); }}"
            ),
            // 26: OP-1 / Dieter Rams Matte Anodized Hardware
            26 => format!(
                "{shell_sel} {{ \
                    box-shadow: 0 18px 42px rgba(0, 0, 0, 0.18), inset 0 2px 0 alpha(white, 0.65), inset 0 -2px 0 alpha({fg}, 0.10); \
                }}\n\
                {card_sel} {{ \
                    border: 1px solid alpha({fg}, 0.20); \
                    box-shadow: inset 0 1px 0 alpha(white, 0.55), 0 2px 4px rgba(0, 0, 0, 0.06); \
                }}"
            ),
            // 27: E-Ink Broadsheet Paper (zero blur, hairline newsprint column rules)
            27 => format!(
                "{shell_sel} {{ \
                    border-top: 3px solid {fg}; \
                    border-bottom: 1px solid alpha({fg}, 0.72); \
                    box-shadow: none; \
                }}\n\
                {card_sel} {{ border: none; border-bottom: 1px solid alpha({fg}, 0.35); box-shadow: none; }}"
            ),
            // 28: Celadon Porcelain Glaze (double ceramic inset rim + subtle celadon lustre)
            28 => format!(
                "{shell_sel} {{ \
                    background-image: radial-gradient(circle at 18% 12%, alpha(white, 0.45), transparent 52%); \
                    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.14), inset 0 0 0 3px alpha({accent}, 0.22), inset 0 1px 0 alpha(white, 0.70); \
                }}\n\
                {card_sel} {{ border: 1px solid alpha({accent}, 0.45); }}"
            ),
            // 29: Frosted Alabaster Acrylic (bright airy daylight refraction)
            29 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(142deg, alpha(white, 0.45), alpha({accent}, 0.08) 55%, alpha(white, 0.18)); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.14), inset 0 1px 0 alpha(white, 0.85); \
                }}\n\
                {card_sel} {{ background-image: linear-gradient(155deg, alpha(white, 0.36), alpha({accent}, 0.05)); }}"
            ),
            // 30: CRT P39 Vector Phosphor (pure black housing, crisp phosphor raster beam)
            30 => format!(
                "{shell_sel} {{ \
                    background-image: repeating-linear-gradient(0deg, alpha({accent}, 0.07) 0px, alpha({accent}, 0.07) 1px, transparent 1px, transparent 3px); \
                    box-shadow: 0 20px 58px rgba(0, 0, 0, 0.90), 0 0 24px alpha({accent}, 0.24), inset 0 0 0 1px alpha({accent}, 0.48); \
                }}\n\
                {card_sel} {{ border: 1px solid alpha({accent}, 0.56); }}"
            ),
            // 31: Oxidized Copper & Brass (double engraved metallic bezel)
            31 => format!(
                "{shell_sel} {{ \
                    background-image: linear-gradient(160deg, alpha({accent}, 0.12), transparent 44%, alpha({fg}, 0.03) 100%); \
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.72), inset 0 0 0 1px alpha({accent}, 0.46), inset 0 0 0 4px alpha({fg}, 0.08); \
                }}\n\
                {card_sel} {{ border-left: 3px solid alpha({accent}, 0.82); }}"
            ),
            // 32: Matte Warm Clay / Sandstone (zero gloss architectural matte)
            32 => format!(
                "{shell_sel} {{ \
                    box-shadow: 0 22px 54px rgba(0, 0, 0, 0.58), inset 0 2px 0 alpha({accent}, 0.24); \
                }}\n\
                {card_sel} {{ border-bottom: 2px solid alpha({accent}, 0.55); }}"
            ),
            _ => String::new(),
        }
    }

    /// Standardized dark-mode resets for GTK4 entries (eliminating default Adwaita
    /// blue focus outlines) and themed scrollbar sliders.
    pub fn entry_and_scrollbar_css(&self, accent: &str, fg: &str) -> String {
        let sb_radius = self.pill_radius.min(999);
        format!(
            "entry:focus-within {{ \
                outline-style: none; \
                outline-width: 0px; \
                outline-color: transparent; \
            }}\n\
            entry > text {{ caret-color: {accent}; }}\n\
            entry > text > selection {{ background-color: alpha({accent}, 0.35); color: {fg}; }}\n\
            button:focus {{ outline-color: alpha({accent}, 0.72); }}\n\
            scrolledwindow scrollbar.vertical {{ background-color: transparent; min-width: 6px; }}\n\
            scrolledwindow scrollbar.vertical slider {{ \
                background-color: alpha({accent}, 0.38); \
                border-radius: {sb_radius}px; \
                min-width: 6px; \
            }}\n\
            scrolledwindow scrollbar.vertical slider:hover {{ background-color: alpha({accent}, 0.78); }}\n"
        )
    }
}

// ============================================================================
// Launcher Structural Layouts & Surface Materials (shared by launcher + Studio)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LauncherLayout {
    Spotlight,
    GnomeGrid,
    StartTray,
    AndroidDrawer,
    SplitInspector,
    DockRail,
    CommandBar,
    BentoDeck,
    TerminalDeck,
    CornerPad,
    RightSheet,
    HaloSearch,
    StageHero,
    CategoryHub,
    DualShelf,
    DynamicIsland,
    ArcadeStrip,
    RadialOrbit,
    TacticalHud,
    BottomStrip,
}

#[derive(Clone, Copy, Debug)]
pub struct LauncherLayoutMeta {
    pub layout: LauncherLayout,
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub chips: [&'static str; 3],
}

pub const LAUNCHER_LAYOUTS: &[LauncherLayoutMeta] = &[
    LauncherLayoutMeta {
        layout: LauncherLayout::Spotlight,
        slug: "spotlight",
        title: "Spotlight",
        summary: "Card central flutuante de busca rápida em lista",
        chips: ["Lista", "Centro", "Teclado"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::GnomeGrid,
        slug: "gnome-grid",
        title: "Gnome Grid",
        summary: "Grade em tela cheia 6×3 com ícones grandes e busca em cápsula",
        chips: ["Grade 6×3", "Tela Cheia", "Ícones 52px"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::StartTray,
        slug: "start-tray",
        title: "Bandeja Start",
        summary: "Menu estilo KDE Kickoff ancorado no canto com sidebar e ações rápidas",
        chips: ["Canto", "Sidebar", "Sistema"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::AndroidDrawer,
        slug: "android-drawer",
        title: "Android Drawer",
        summary: "Gaveta na base da tela com grade densa e barra de busca inferior",
        chips: ["Base", "Grade 5×", "Busca Baixa"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::SplitInspector,
        slug: "split-inspector",
        title: "Split Inspector",
        summary: "Duas colunas estilo Raycast com painel lateral de detalhes e preview",
        chips: ["2 Colunas", "Preview", "Detalhes"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::DockRail,
        slug: "dock-rail",
        title: "Dock Rail",
        summary: "Faixa lateral vertical de altura total ancorada na borda esquerda",
        chips: ["Lateral", "Altura Total", "Tático"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::CommandBar,
        slug: "command-bar",
        title: "Command Bar",
        summary: "Tira horizontal compacta no topo estilo dropdown / dmenu",
        chips: ["Topo", "Compacto", "Dropdown"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::BentoDeck,
        slug: "bento-deck",
        title: "Bento Deck",
        summary: "Mosaico modular em 2 colunas com mais usados destacados no topo",
        chips: ["Bento 2×", "Frecency", "Cards"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::TerminalDeck,
        slug: "terminal-deck",
        title: "Terminal Deck",
        summary: "Console central com barra de título, fonte mono e resultados numerados",
        chips: ["Console", "Mono", "Numerado"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::CornerPad,
        slug: "corner-pad",
        title: "Canto Rápido",
        summary: "Pad compacto no canto superior direito com grade 2× de acesso veloz",
        chips: ["Canto", "Compacto", "Grade 2×"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::RightSheet,
        slug: "right-sheet",
        title: "Painel Direito",
        summary: "Folha lateral de altura total na borda direita estilo central de controle",
        chips: ["Direita", "Altura Total", "Lista"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::HaloSearch,
        slug: "halo-search",
        title: "Halo Search",
        summary: "Busca gigante em tela cheia com véu translúcido e resultados flutuantes",
        chips: ["Tela Cheia", "Busca Grande", "Véu"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::StageHero,
        slug: "stage-hero",
        title: "Palco Hero",
        summary: "Cartão largo com palco de preview do item selecionado e grade 2× rica",
        chips: ["Palco", "Preview", "Grade 2×"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::CategoryHub,
        slug: "category-hub",
        title: "Catálogo Categorias",
        summary: "Menu com barra lateral de categorias reais (.desktop) e grade 4× à direita",
        chips: ["Categorias", "Sidebar", "Grade 4×"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::DualShelf,
        slug: "dual-shelf",
        title: "Estante Dupla",
        summary: "Menu na base central com fixados no topo, lista 2× e barra de sessão/energia",
        chips: ["Base Centro", "Fixados", "Energia"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::DynamicIsland,
        slug: "dynamic-island",
        title: "Ilha Dinâmica",
        summary: "Cápsula central no topo que expande em faixa horizontal 5× de ícones",
        chips: ["Topo Centro", "Cápsula", "Faixa 5×"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::ArcadeStrip,
        slug: "arcade-strip",
        title: "Vitrine Arcade",
        summary: "Faixa panorâmica de console com destaque central ampliado e barras cinema",
        chips: ["Panorâmico", "Console", "Destaque"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::RadialOrbit,
        slug: "radial-orbit",
        title: "Anel Radial",
        summary: "Núcleo orbital em Cairo cercado por medalhões circulares em grade 4×",
        chips: ["Orbital", "Radial", "Medalhões"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::TacticalHud,
        slug: "tactical-hud",
        title: "Visor Tático",
        summary: "Painel técnico com telemetria ao vivo (/proc CPU/RAM/hora) e grade 2× numerada",
        chips: ["Telemetria", "Tático", "Grade 2×"],
    },
    LauncherLayoutMeta {
        layout: LauncherLayout::BottomStrip,
        slug: "bottom-strip",
        title: "Barra Inferior",
        summary: "Tira horizontal enxuta ancorada na base da tela com chips e busca rápida",
        chips: ["Base", "Compacto", "Chips"],
    },
];

impl LauncherLayout {
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "spotlight" | "card" | "list" => Some(Self::Spotlight),
            "gnome-grid" | "gnome" | "grid" | "fullscreen" => Some(Self::GnomeGrid),
            "start-tray" | "start" | "kickoff" | "bandeja" | "tray" => Some(Self::StartTray),
            "android-drawer" | "android" | "drawer" | "bottom" => Some(Self::AndroidDrawer),
            "split-inspector" | "split" | "raycast" | "inspector" => Some(Self::SplitInspector),
            "dock-rail" | "dock" | "rail" | "sidebar" => Some(Self::DockRail),
            "command-bar" | "command" | "topbar" | "dropdown" => Some(Self::CommandBar),
            "bento-deck" | "bento" | "deck" | "mosaic" => Some(Self::BentoDeck),
            "terminal-deck" | "terminal" | "console" | "tui" | "cli" => Some(Self::TerminalDeck),
            "corner-pad" | "corner" | "pad" | "quick-pad" | "canto" => Some(Self::CornerPad),
            "right-sheet" | "right" | "sheet" | "control-center" | "painel" => Some(Self::RightSheet),
            "halo-search" | "halo" | "big-search" | "veil" => Some(Self::HaloSearch),
            "stage-hero" | "stage" | "hero" | "palco" => Some(Self::StageHero),
            "category-hub" | "categories" | "catalogo" | "cat" | "kde-hub" => Some(Self::CategoryHub),
            "dual-shelf" | "shelf" | "win11" | "estante" | "steamos" => Some(Self::DualShelf),
            "dynamic-island" | "island" | "ilha" | "notch" => Some(Self::DynamicIsland),
            "arcade-strip" | "arcade" | "vitrine" | "console-strip" | "coverflow" => Some(Self::ArcadeStrip),
            "radial-orbit" | "radial" | "orbit" | "anel" | "wheel" => Some(Self::RadialOrbit),
            "tactical-hud" | "tactical" | "hud" | "visor" | "telemetry" => Some(Self::TacticalHud),
            "bottom-strip" | "bottom-bar" | "footer-bar" | "barra-base" => Some(Self::BottomStrip),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        LAUNCHER_LAYOUTS
            .iter()
            .find(|m| m.layout == self)
            .map(|m| m.slug)
            .unwrap_or("spotlight")
    }

    pub fn meta(self) -> &'static LauncherLayoutMeta {
        LAUNCHER_LAYOUTS
            .iter()
            .find(|m| m.layout == self)
            .unwrap_or(&LAUNCHER_LAYOUTS[0])
    }

    pub fn default_for_theme(theme_id: u8) -> Self {
        match theme_id {
            1 | 4 | 15 | 21 => Self::Spotlight,
            2 | 10 | 16 => Self::SplitInspector,
            3 | 12 | 20 => Self::BentoDeck,
            5 | 13 | 19 | 23 => Self::StartTray,
            6 => Self::DockRail,
            7 | 9 | 18 => Self::GnomeGrid,
            8 | 17 | 22 => Self::AndroidDrawer,
            11 | 14 => Self::CommandBar,
            _ => Self::Spotlight,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LauncherMaterial {
    Glass,
    Matte,
    Brutalist,
    Neon,
    Paper,
    Oled,
    Acrylic,
    Wireframe,
    Clay,
    Phosphor,
}

#[derive(Clone, Copy, Debug)]
pub struct LauncherMaterialMeta {
    pub material: LauncherMaterial,
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub badge: &'static str,
}

pub const LAUNCHER_MATERIALS: &[LauncherMaterialMeta] = &[
    LauncherMaterialMeta {
        material: LauncherMaterial::Glass,
        slug: "glass",
        title: "Vidro Fosco",
        summary: "Translucidez suave com blur do compositor e brilho especular",
        badge: "GLASS",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Matte,
        slug: "matte",
        title: "Fosco Sólido",
        summary: "Superfície opaca limpa com leitura máxima e baixo ruído",
        badge: "MATTE",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Brutalist,
        slug: "brutalist",
        title: "Brutalista / CAD",
        summary: "Cantos 0px, bordas técnicas, micro-grade e tipografia mono",
        badge: "CAD 0PX",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Neon,
        slug: "neon",
        title: "Neon / Cyber",
        summary: "Glow energético na borda e filete lateral no acento do tema",
        badge: "NEON",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Paper,
        slug: "paper",
        title: "Papel Editorial",
        summary: "Bordas hairline neutras e cartões táteis com contraste suave",
        badge: "PAPER",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Oled,
        slug: "oled",
        title: "OLED Pitch",
        summary: "Superfície preta pura com acento fino de alto contraste",
        badge: "OLED",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Acrylic,
        slug: "acrylic",
        title: "Acrílico",
        summary: "Camadas translúcidas estilo Mica com brilho especular fino na borda superior",
        badge: "ACRYLIC",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Wireframe,
        slug: "wireframe",
        title: "Wireframe",
        summary: "Moldura arquitetônica minimalista de alta transparência com linhas finas técnicas",
        badge: "WIRE",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Clay,
        slug: "clay",
        title: "Cerâmica / Clay",
        summary: "Cartões táteis suaves com relevo interno duplo e profundidade quente",
        badge: "CLAY",
    },
    LauncherMaterialMeta {
        material: LauncherMaterial::Phosphor,
        slug: "phosphor",
        title: "Fósforo / CRT",
        summary: "Painel recuado com scanlines sutis, tipografia mono e brilho de fósforo no acento",
        badge: "CRT",
    },
];

impl LauncherMaterial {
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "glass" | "vidro" | "frost" => Some(Self::Glass),
            "matte" | "fosco" | "solid" => Some(Self::Matte),
            "brutalist" | "cad" | "sharp" => Some(Self::Brutalist),
            "neon" | "cyber" | "glow" => Some(Self::Neon),
            "paper" | "editorial" | "origami" => Some(Self::Paper),
            "oled" | "pitch" | "amoled" => Some(Self::Oled),
            "acrylic" | "acrilico" | "mica" => Some(Self::Acrylic),
            "wireframe" | "wire" | "fio" | "outline" => Some(Self::Wireframe),
            "clay" | "ceramica" | "tactile" | "soft" => Some(Self::Clay),
            "phosphor" | "crt" | "fosforo" | "scanline" => Some(Self::Phosphor),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        LAUNCHER_MATERIALS
            .iter()
            .find(|m| m.material == self)
            .map(|m| m.slug)
            .unwrap_or("matte")
    }

    pub fn meta(self) -> &'static LauncherMaterialMeta {
        LAUNCHER_MATERIALS
            .iter()
            .find(|m| m.material == self)
            .unwrap_or(&LAUNCHER_MATERIALS[0])
    }

    /// Morphs surface parameters and produces pure Matugen-tokenized material CSS
    /// (zero hardcoded theme `#rrggbb` hex values). Adapts automatically to the
    /// active Matugen light/dark mode.
    pub fn apply_to_style(
        self,
        st: ThemeUiStyle,
        shell_sel: &str,
        card_sel: &str,
    ) -> (ThemeUiStyle, String) {
        self.apply_to_style_with_mode(st, shell_sel, card_sel, is_light_theme_active())
    }

    /// Explicit light/dark variant of [`Self::apply_to_style`] used by tests and
    /// callers that already resolved the active color scheme.
    pub fn apply_to_style_with_mode(
        self,
        mut st: ThemeUiStyle,
        shell_sel: &str,
        card_sel: &str,
        is_light: bool,
    ) -> (ThemeUiStyle, String) {
        match self {
            Self::Glass => {
                st.shell_bg_alpha = 0.78;
                st.shell_border_alpha = 0.34;
                st.neutral_shell_border = true;
                st.shell_bw = 1;
                st.shell_radius = st.shell_radius.max(18);
                st.card_radius = st.card_radius.max(12);
                st.control_radius = st.control_radius.max(12);
                st.pill_radius = 999;
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: linear-gradient(155deg, alpha(@window_fg_color, 0.08) 0%, transparent 45%, alpha(@accent_color, 0.06) 100%); \
                        box-shadow: 0 28px 72px rgba(0, 0, 0, 0.62), inset 0 1px 0 alpha(@window_fg_color, 0.24); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.34); \
                        border-color: alpha(@window_fg_color, 0.14); \
                    }}"
                );
                (st, css)
            }
            Self::Matte => {
                st.shell_bg_alpha = 0.98;
                st.shell_border_alpha = 0.24;
                st.neutral_shell_border = true;
                st.shell_bw = 1;
                st.shell_radius = st.shell_radius.clamp(8, 16);
                st.card_radius = st.card_radius.clamp(6, 12);
                st.control_radius = st.control_radius.clamp(6, 12);
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: none; \
                        box-shadow: 0 18px 46px rgba(0, 0, 0, 0.56); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.78); \
                        border-color: alpha(@window_fg_color, 0.08); \
                    }}"
                );
                (st, css)
            }
            Self::Brutalist => {
                st.shell_bg_alpha = 0.97;
                st.shell_border_alpha = 0.88;
                st.neutral_shell_border = false;
                st.shell_bw = 2;
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 0;
                st.pill_radius = 0;
                st.thumb_radius = 0;
                st.font_family = "'JetBrainsMono Nerd Font', 'Fira Mono', monospace";
                st.letter_spacing = "0.75px";
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: \
                            repeating-linear-gradient(90deg, alpha(@accent_color, 0.06) 0px, alpha(@accent_color, 0.06) 1px, transparent 1px, transparent 24px), \
                            repeating-linear-gradient(0deg, alpha(@accent_color, 0.06) 0px, alpha(@accent_color, 0.06) 1px, transparent 1px, transparent 24px); \
                        box-shadow: 8px 8px 0px alpha(@accent_color, 0.34); \
                    }}\n\
                    {card_sel} {{ \
                        border-left: 3px solid alpha(@accent_color, 0.72); \
                    }}"
                );
                (st, css)
            }
            Self::Neon => {
                st.shell_bg_alpha = 0.90;
                st.shell_border_alpha = 0.92;
                st.neutral_shell_border = false;
                st.shell_bw = 2;
                st.shell_radius = st.shell_radius.clamp(6, 14);
                st.card_radius = st.card_radius.clamp(4, 10);
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: radial-gradient(circle at 18% 0%, alpha(@accent_color, 0.22), transparent 52%), \
                                          repeating-linear-gradient(135deg, alpha(@accent_color, 0.05) 0px, alpha(@accent_color, 0.05) 1px, transparent 1px, transparent 14px); \
                        box-shadow: 0 24px 66px rgba(0, 0, 0, 0.78), 0 0 28px alpha(@accent_color, 0.34), inset 0 1px 0 alpha(@accent_color, 0.70); \
                    }}\n\
                    {card_sel} {{ \
                        border-left: 3px solid alpha(@accent_color, 0.85); \
                        background-color: alpha(@card_bg_color, 0.56); \
                    }}"
                );
                (st, css)
            }
            Self::Paper => {
                st.shell_bg_alpha = 0.99;
                st.shell_border_alpha = 0.22;
                st.neutral_shell_border = true;
                st.shell_bw = 1;
                st.shell_radius = 4;
                st.card_radius = 3;
                st.control_radius = 3;
                st.pill_radius = 4;
                st.thumb_radius = 2;
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: repeating-linear-gradient(0deg, alpha(@window_fg_color, 0.025) 0px, alpha(@window_fg_color, 0.025) 1px, transparent 1px, transparent 28px); \
                        box-shadow: 0 14px 36px rgba(0, 0, 0, 0.24), inset 0 0 0 4px alpha(@window_fg_color, 0.04); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.52); \
                        border: 1px solid alpha(@window_fg_color, 0.14); \
                    }}"
                );
                (st, css)
            }
            Self::Oled => {
                st.shell_bg_alpha = 0.99;
                st.shell_border_alpha = 0.72;
                st.neutral_shell_border = false;
                st.shell_bw = 1;
                st.shell_radius = st.shell_radius.clamp(6, 14);
                st.card_radius = st.card_radius.clamp(4, 10);
                let css = if is_light {
                    // Pure-black OLED surfaces would leave dark `@window_fg_color`
                    // text unreadable on a light Matugen palette; keep the crisp
                    // high-contrast silhouette but derive every surface from the
                    // active light tokens instead.
                    format!(
                        "{shell_sel} {{ \
                            background-color: alpha(@window_bg_color, 0.99); \
                            background-image: none; \
                            box-shadow: 0 20px 54px rgba(0, 0, 0, 0.24), 0 0 0 1px alpha(@accent_color, 0.40); \
                        }}\n\
                        {card_sel} {{ \
                            background-color: alpha(@card_bg_color, 0.94); \
                            border-color: alpha(@window_fg_color, 0.14); \
                        }}"
                    )
                } else {
                    format!(
                        "{shell_sel} {{ \
                            background-color: rgba(0, 0, 0, 0.97); \
                            background-image: none; \
                            box-shadow: 0 24px 70px rgba(0, 0, 0, 0.92), 0 0 0 1px alpha(@accent_color, 0.45); \
                        }}\n\
                        {card_sel} {{ \
                            background-color: rgba(12, 12, 14, 0.94); \
                            border-color: alpha(@window_fg_color, 0.12); \
                        }}"
                    )
                };
                (st, css)
            }
            Self::Acrylic => {
                st.shell_bg_alpha = if is_light { 0.84 } else { 0.74 };
                st.shell_border_alpha = 0.42;
                st.neutral_shell_border = true;
                st.shell_bw = 1;
                st.shell_radius = st.shell_radius.max(20);
                st.card_radius = st.card_radius.max(14);
                st.control_radius = st.control_radius.max(12);
                st.pill_radius = 999;
                let shadow = if is_light {
                    "0 22px 58px rgba(0, 0, 0, 0.18)"
                } else {
                    "0 28px 72px rgba(0, 0, 0, 0.58)"
                };
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: linear-gradient(168deg, alpha(@window_fg_color, 0.13) 0%, alpha(@accent_color, 0.08) 38%, transparent 72%, alpha(@window_fg_color, 0.05) 100%); \
                        box-shadow: {shadow}, inset 0 1px 0 alpha(@window_fg_color, 0.36), inset 0 -1px 0 alpha(@accent_color, 0.16); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.44); \
                        background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.06) 0%, transparent 60%); \
                        border-color: alpha(@window_fg_color, 0.18); \
                        box-shadow: inset 0 1px 0 alpha(@window_fg_color, 0.18); \
                    }}"
                );
                (st, css)
            }
            Self::Wireframe => {
                st.shell_bg_alpha = if is_light { 0.76 } else { 0.62 };
                st.shell_border_alpha = 0.86;
                st.neutral_shell_border = false;
                st.shell_bw = 1;
                st.shell_radius = 2;
                st.card_radius = 2;
                st.control_radius = 2;
                st.pill_radius = 2;
                st.thumb_radius = 2;
                st.font_family = "'JetBrainsMono Nerd Font', 'Fira Mono', monospace";
                st.letter_spacing = "0.55px";
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: linear-gradient(90deg, alpha(@accent_color, 0.08) 0%, transparent 10%, transparent 90%, alpha(@accent_color, 0.08) 100%); \
                        box-shadow: 0 0 0 1px alpha(@accent_color, 0.24), inset 0 0 0 4px alpha(@window_bg_color, 0.32); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.16); \
                        border: 1px solid alpha(@accent_color, 0.32); \
                    }}"
                );
                (st, css)
            }
            Self::Clay => {
                st.shell_bg_alpha = 0.96;
                st.shell_border_alpha = 0.20;
                st.neutral_shell_border = true;
                st.shell_bw = 1;
                st.shell_radius = st.shell_radius.max(24);
                st.card_radius = st.card_radius.max(16);
                st.control_radius = st.control_radius.max(16);
                st.pill_radius = 999;
                let outer_shadow = if is_light {
                    "0 20px 44px rgba(0, 0, 0, 0.16)"
                } else {
                    "0 24px 56px rgba(0, 0, 0, 0.62)"
                };
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: linear-gradient(160deg, alpha(@window_fg_color, 0.07) 0%, transparent 46%, rgba(0, 0, 0, 0.10) 100%); \
                        box-shadow: {outer_shadow}, inset 0 2px 4px alpha(@window_fg_color, 0.16), inset 0 -3px 6px rgba(0, 0, 0, 0.22); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.84); \
                        border-color: alpha(@window_fg_color, 0.12); \
                        box-shadow: 0 4px 10px rgba(0, 0, 0, 0.16), inset 0 1px 0 alpha(@window_fg_color, 0.18), inset 0 -2px 3px rgba(0, 0, 0, 0.14); \
                    }}"
                );
                (st, css)
            }
            Self::Phosphor => {
                st.shell_bg_alpha = if is_light { 0.97 } else { 0.95 };
                st.shell_border_alpha = 0.88;
                st.neutral_shell_border = false;
                st.shell_bw = 2;
                st.shell_radius = 4;
                st.card_radius = 3;
                st.control_radius = 3;
                st.pill_radius = 3;
                st.thumb_radius = 2;
                st.font_family = "'JetBrainsMono Nerd Font', 'Fira Mono', monospace";
                st.letter_spacing = "0.60px";
                let scan_alpha = if is_light { "0.045" } else { "0.065" };
                let css = format!(
                    "{shell_sel} {{ \
                        background-image: repeating-linear-gradient(0deg, alpha(@accent_color, {scan_alpha}) 0px, alpha(@accent_color, {scan_alpha}) 1px, transparent 1px, transparent 3px); \
                        box-shadow: 0 22px 60px rgba(0, 0, 0, 0.64), 0 0 24px alpha(@accent_color, 0.26), inset 0 0 22px alpha(@accent_color, 0.10); \
                    }}\n\
                    {card_sel} {{ \
                        background-color: alpha(@card_bg_color, 0.50); \
                        border: 1px solid alpha(@accent_color, 0.30); \
                        box-shadow: inset 2px 0 0 alpha(@accent_color, 0.72); \
                    }}"
                );
                (st, css)
            }
        }
    }
}

fn read_ext_launcher_default(key: &str) -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join(LAUNCHER_EXT_DEFAULTS_FILE)).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == key {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Persists optional Store theme defaults for `"auto"` mode (never overwrites user manual overrides).
pub fn write_external_launcher_defaults(layout: Option<&str>, material: Option<&str>) {
    let path = cache_dir().join(LAUNCHER_EXT_DEFAULTS_FILE);
    let mut out = String::new();
    if let Some(l) = layout.and_then(LauncherLayout::from_slug) {
        out.push_str(&format!("layout={}\n", l.slug()));
    }
    if let Some(m) = material.and_then(LauncherMaterial::from_slug) {
        out.push_str(&format!("material={}\n", m.slug()));
    }
    if out.is_empty() {
        let _ = fs::remove_file(path);
    } else {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, out);
    }
}

pub fn read_launcher_layout_setting() -> String {
    let raw = fs::read_to_string(cache_dir().join(LAUNCHER_LAYOUT_FILE))
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if raw.is_empty() || raw == "auto" {
        "auto".to_string()
    } else if let Some(l) = LauncherLayout::from_slug(&raw) {
        l.slug().to_string()
    } else {
        "auto".to_string()
    }
}

pub fn write_launcher_layout_setting(setting: &str) -> std::io::Result<()> {
    let normalized = if setting.trim().eq_ignore_ascii_case("auto") {
        "auto"
    } else {
        LauncherLayout::from_slug(setting)
            .map(|l| l.slug())
            .unwrap_or("auto")
    };
    let path = cache_dir().join(LAUNCHER_LAYOUT_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{normalized}\n"))
}

pub fn resolve_launcher_layout() -> LauncherLayout {
    let setting = read_launcher_layout_setting();
    if setting != "auto" {
        if let Some(l) = LauncherLayout::from_slug(&setting) {
            return l;
        }
    }
    if active_external_slug().is_some() {
        if let Some(ext_l) = read_ext_launcher_default("layout")
            .as_deref()
            .and_then(LauncherLayout::from_slug)
        {
            return ext_l;
        }
    }
    LauncherLayout::default_for_theme(active_theme_id())
}

pub fn read_launcher_material_setting() -> String {
    let raw = fs::read_to_string(cache_dir().join(LAUNCHER_MATERIAL_FILE))
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if raw.is_empty() || raw == "auto" {
        "auto".to_string()
    } else if let Some(m) = LauncherMaterial::from_slug(&raw) {
        m.slug().to_string()
    } else {
        "auto".to_string()
    }
}

pub fn write_launcher_material_setting(setting: &str) -> std::io::Result<()> {
    let normalized = if setting.trim().eq_ignore_ascii_case("auto") {
        "auto"
    } else {
        LauncherMaterial::from_slug(setting)
            .map(|m| m.slug())
            .unwrap_or("auto")
    };
    let path = cache_dir().join(LAUNCHER_MATERIAL_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{normalized}\n"))
}

pub fn resolve_launcher_material() -> Option<LauncherMaterial> {
    let setting = read_launcher_material_setting();
    if setting != "auto" {
        return LauncherMaterial::from_slug(&setting);
    }
    if active_external_slug().is_some() {
        if let Some(ext_m) = read_ext_launcher_default("material")
            .as_deref()
            .and_then(LauncherMaterial::from_slug)
        {
            return Some(ext_m);
        }
    }
    None
}

pub fn read_launcher_sound_enabled() -> bool {
    fs::read_to_string(cache_dir().join(LAUNCHER_SOUND_FILE))
        .ok()
        .map(|s| !matches!(s.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off"))
        .unwrap_or(true)
}

pub fn write_launcher_sound_enabled(enabled: bool) -> std::io::Result<()> {
    let path = cache_dir().join(LAUNCHER_SOUND_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, if enabled { "true\n" } else { "false\n" })
}

// ============================================================================
// Soberano Steam — Shared Layouts & 100% Matugen Adaptive Materials
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteamLayoutMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub icon: &'static str,
}

pub const STEAM_LAYOUTS: &[SteamLayoutMeta] = &[
    SteamLayoutMeta {
        slug: "classic",
        title: "Steam Clássico",
        summary: "Barra lateral completa + Hero detalhado, notícias, conquistas e Proton.",
        icon: "󰍺",
    },
    SteamLayoutMeta {
        slug: "showcase",
        title: "Vitrine / Big Picture",
        summary: "Estilo console com capas grandes em destaque e barra lateral recolhida.",
        icon: "󰊴",
    },
    SteamLayoutMeta {
        slug: "compact",
        title: "Compacto Hacker",
        summary: "Lista lateral enxuta, máxima densidade de jogos e espaçamentos curtos.",
        icon: "󰘳",
    },
    SteamLayoutMeta {
        slug: "shelf",
        title: "Estante Fullscreen",
        summary: "Grade vertical de capas em tela cheia com busca e coleções no topo.",
        icon: "󰉋",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamMaterial {
    Auto,
    DeckOled,
    PrismGlass,
    CyberHud,
    CarbonForge,
    EditorialPaper,
    PhosphorCrt,
    MatteStudio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteamMaterialMeta {
    pub material: SteamMaterial,
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub const STEAM_MATERIALS: &[SteamMaterialMeta] = &[
    SteamMaterialMeta {
        material: SteamMaterial::Auto,
        slug: "auto",
        title: "Tema do Sistema",
        summary: "Segue automaticamente os raios, fonte e textura do tema ativo do sistema.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::DeckOled,
        slug: "deck-oled",
        title: "Deck OLED",
        summary: "Alto contraste profundo com cards limpos e foco estilo console OLED.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::PrismGlass,
        slug: "prism-glass",
        title: "Vidro Prismático",
        summary: "Painéis translúcidos com brilho diagonal sutil e bordas cristalinas.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::CyberHud,
        slug: "cyber-hud",
        title: "Cyber HUD",
        summary: "Cantos 2px afiados, moldura dupla tática e títulos técnicos.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::CarbonForge,
        slug: "carbon-forge",
        title: "Carbono Forjado",
        summary: "Trama geométrica de fibra de carbono 100% Matugen e borda rígida.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::EditorialPaper,
        slug: "editorial-paper",
        title: "Editorial / Origami",
        summary: "Cantos 0px retos, dobras suaves e contraste de catálogo impresso.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::PhosphorCrt,
        slug: "phosphor-crt",
        title: "Phosphor CRT",
        summary: "Scanlines discretas e estética terminal retrô com fonte monoespaçada.",
    },
    SteamMaterialMeta {
        material: SteamMaterial::MatteStudio,
        slug: "matte-studio",
        title: "Fosco Minimal",
        summary: "Superfícies serenas sem ruído visual e contornos suaves.",
    },
];

impl SteamMaterial {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::DeckOled => "deck-oled",
            Self::PrismGlass => "prism-glass",
            Self::CyberHud => "cyber-hud",
            Self::CarbonForge => "carbon-forge",
            Self::EditorialPaper => "editorial-paper",
            Self::PhosphorCrt => "phosphor-crt",
            Self::MatteStudio => "matte-studio",
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "inherit" | "tema" => Some(Self::Auto),
            "deck-oled" | "oled" | "deck" => Some(Self::DeckOled),
            "prism-glass" | "glass" | "vidro" => Some(Self::PrismGlass),
            "cyber-hud" | "cyber" | "hud" => Some(Self::CyberHud),
            "carbon-forge" | "carbon" | "carbono" => Some(Self::CarbonForge),
            "editorial-paper" | "editorial" | "origami" | "paper" => Some(Self::EditorialPaper),
            "phosphor-crt" | "crt" | "phosphor" | "terminal" => Some(Self::PhosphorCrt),
            "matte-studio" | "matte" | "minimal" | "fosco" => Some(Self::MatteStudio),
            _ => None,
        }
    }

    /// Returns a morphed `ThemeUiStyle` plus extra 100%-Matugen CSS rules (zero hardcoded hex)
    /// adapted cleanly for both dark and light active Soberano themes with unmistakable 1-second identity.
    pub fn apply_to_steam_style(
        self,
        mut st: ThemeUiStyle,
        is_light: bool,
    ) -> (ThemeUiStyle, String) {
        match self {
            Self::Auto => (st, String::new()),
            Self::DeckOled => {
                st.shell_radius = 16;
                st.card_radius = 12;
                st.control_radius = 10;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let css = if is_light {
                    ".steam-root { background-image: radial-gradient(ellipse at 50% 0%, alpha(@accent_color, 0.14), transparent 64%); }\n\
                     .steam-topbar { background-color: alpha(@card_bg_color, 0.98); border-bottom: 2px solid alpha(@accent_color, 0.55); }\n\
                     .steam-card, .steam-hero-card { background-color: alpha(@card_bg_color, 0.98); border: 1px solid alpha(@window_fg_color, 0.16); }\n"
                } else {
                    ".steam-root { background-color: rgba(2, 3, 5, 0.96); background-image: radial-gradient(ellipse at 50% 0%, alpha(@accent_color, 0.16), transparent 58%); }\n\
                     .steam-topbar { background-color: rgba(6, 8, 12, 0.98); border-bottom: 2px solid alpha(@accent_color, 0.52); }\n\
                     .steam-sidebar { background-color: rgba(5, 7, 10, 0.98); border-right: 1px solid alpha(@accent_color, 0.28); }\n\
                     .steam-card, .steam-hero-card { background-color: rgba(10, 12, 17, 0.97); border: 1px solid alpha(@accent_color, 0.34); }\n\
                     button.steam-poster-btn { background-color: rgba(10, 12, 17, 0.96); border: 1px solid alpha(@window_fg_color, 0.16); }\n\
                     .steam-list-row { background-color: rgba(14, 17, 24, 0.92); }\n"
                };
                (st, css.to_string())
            }
            Self::PrismGlass => {
                st.shell_radius = 22;
                st.card_radius = 18;
                st.control_radius = 14;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let sheen = if is_light { "0.22" } else { "0.18" };
                let gloss = if is_light { "rgba(255,255,255,0.45)" } else { "rgba(255,255,255,0.09)" };
                let css = format!(
                    ".steam-root {{ background-image: linear-gradient(135deg, alpha(@accent_color, {sheen}) 0%, transparent 45%, alpha(@accent_color, 0.12) 100%); }}\n\
                     .steam-topbar {{ background-color: alpha(@card_bg_color, 0.68); background-image: linear-gradient(90deg, alpha(@accent_color, 0.14), transparent 50%, alpha(@accent_color, 0.10)); border-bottom: 1px solid alpha(@accent_color, 0.65); }}\n\
                     .steam-sidebar {{ background-color: alpha(@card_bg_color, 0.52); border-right: 1px solid alpha(@accent_color, 0.35); }}\n\
                     .steam-card, .steam-hero-card {{ background-color: alpha(@card_bg_color, 0.62); background-image: linear-gradient(150deg, {gloss} 0%, transparent 52%, alpha(@accent_color, 0.08) 100%); border: 1px solid alpha(@accent_color, 0.52); }}\n\
                     button.steam-poster-btn {{ background-color: alpha(@card_bg_color, 0.60); border: 1px solid alpha(@accent_color, 0.36); }}\n"
                );
                (st, css)
            }
            Self::CyberHud => {
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 0;
                st.pill_radius = 2;
                st.shell_bw = 2;
                st.font_family = "'SpaceMono Nerd Font', 'JetBrainsMono Nerd Font', monospace";
                st.letter_spacing = "1.1px";
                let grid = if is_light { "0.10" } else { "0.11" };
                let css = format!(
                    ".steam-root {{ background-image: repeating-linear-gradient(90deg, transparent, transparent 35px, alpha(@accent_color, {grid}) 36px), repeating-linear-gradient(0deg, transparent, transparent 35px, alpha(@accent_color, {grid}) 36px); }}\n\
                     .steam-topbar {{ background-color: alpha(@window_bg_color, 0.92); border-bottom: 2px solid @accent_color; }}\n\
                     .steam-sidebar {{ background-color: alpha(@window_bg_color, 0.84); border-right: 2px solid alpha(@accent_color, 0.65); }}\n\
                     .steam-hero-card {{ background-color: alpha(@card_bg_color, 0.86); border: 2px solid @accent_color; border-left: 6px solid @accent_color; }}\n\
                     .steam-card {{ background-color: alpha(@card_bg_color, 0.82); border: 1px solid alpha(@accent_color, 0.50); border-left: 4px solid @accent_color; }}\n\
                     button.steam-poster-btn {{ border: 1px solid alpha(@accent_color, 0.45); border-top: 3px solid alpha(@accent_color, 0.78); }}\n\
                     .steam-h2, .steam-brand {{ color: @accent_color; letter-spacing: 1.3px; }}\n"
                );
                (st, css)
            }
            Self::CarbonForge => {
                st.shell_radius = 6;
                st.card_radius = 6;
                st.control_radius = 4;
                st.pill_radius = 4;
                st.shell_bw = 2;
                let w1 = if is_light { "0.09" } else { "0.11" };
                let w2 = if is_light { "0.07" } else { "0.09" };
                let css = format!(
                    ".steam-root {{ background-image: repeating-linear-gradient(45deg, alpha(@window_fg_color, {w1}) 0px, alpha(@window_fg_color, {w1}) 3px, transparent 3px, transparent 10px), repeating-linear-gradient(-45deg, alpha(@accent_color, {w2}) 0px, alpha(@accent_color, {w2}) 3px, transparent 3px, transparent 10px); }}\n\
                     .steam-topbar {{ background-color: alpha(@card_bg_color, 0.94); border-bottom: 3px solid @accent_color; }}\n\
                     .steam-card, .steam-hero-card {{ background-color: alpha(@card_bg_color, 0.88); border: 1px solid alpha(@window_fg_color, 0.28); border-top: 3px solid @accent_color; }}\n\
                     button.steam-poster-btn {{ border-top: 2px solid alpha(@accent_color, 0.65); }}\n"
                );
                (st, css)
            }
            Self::EditorialPaper => {
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 0;
                st.pill_radius = 0;
                st.shell_bw = 1;
                st.font_family = "'Source Serif 4', 'Noto Serif', serif";
                let fold = if is_light { "0.13" } else { "0.11" };
                let css = format!(
                    ".steam-root {{ background-image: linear-gradient(124deg, alpha(@accent_color, {fold}) 0%, transparent 36%, alpha(@window_fg_color, 0.06) 36.2%, transparent 66%); }}\n\
                     .steam-topbar {{ border-bottom: 2px solid alpha(@window_fg_color, 0.34); }}\n\
                     .steam-sidebar {{ border-right: 2px solid alpha(@window_fg_color, 0.24); }}\n\
                     .steam-card, .steam-hero-card, button.steam-poster-btn {{ border-radius: 0px; border: 1px solid alpha(@window_fg_color, 0.32); }}\n"
                );
                (st, css)
            }
            Self::PhosphorCrt => {
                st.shell_radius = 4;
                st.card_radius = 4;
                st.control_radius = 2;
                st.pill_radius = 2;
                st.shell_bw = 2;
                st.font_family = "'JetBrainsMono Nerd Font', 'Fira Code', monospace";
                let scan = if is_light { "0.08" } else { "0.14" };
                let css = format!(
                    ".steam-root {{ background-image: repeating-linear-gradient(0deg, transparent 0px, transparent 2px, alpha(@accent_color, {scan}) 2px, alpha(@accent_color, {scan}) 4px); }}\n\
                     .steam-topbar {{ background-color: alpha(@window_bg_color, 0.90); border-bottom: 2px solid @accent_color; }}\n\
                     .steam-sidebar {{ background-color: alpha(@window_bg_color, 0.86); border-right: 1px solid alpha(@accent_color, 0.55); }}\n\
                     .steam-card, .steam-hero-card {{ background-color: alpha(@window_bg_color, 0.84); border: 1px solid alpha(@accent_color, 0.72); }}\n\
                     .steam-list-row {{ border: 1px solid alpha(@accent_color, 0.35); }}\n\
                     .steam-title, .steam-h2, .steam-card-title {{ color: @accent_color; }}\n"
                );
                (st, css)
            }
            Self::MatteStudio => {
                st.shell_radius = 16;
                st.card_radius = 14;
                st.control_radius = 10;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let css = ".steam-root { background-image: none; }\n\
                     .steam-topbar { background-color: @window_bg_color; border-bottom: 1px solid alpha(@window_fg_color, 0.08); }\n\
                     .steam-sidebar { background-color: @window_bg_color; border-right: 1px solid alpha(@window_fg_color, 0.08); }\n\
                     .steam-card, .steam-hero-card { background-color: alpha(@card_bg_color, 0.92); background-image: none; border: 1px solid alpha(@window_fg_color, 0.08); }\n\
                     button.steam-poster-btn { background-color: alpha(@card_bg_color, 0.92); border: 1px solid alpha(@window_fg_color, 0.08); }\n";
                (st, css.to_string())
            }
        }
    }
}

pub fn normalize_steam_layout_slug(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "showcase" | "vitrine" | "bigpicture" => "showcase",
        "compact" | "compacto" | "hacker" => "compact",
        "shelf" | "estante" | "fullscreen" => "shelf",
        _ => "classic",
    }
}

pub fn read_steam_layout_setting() -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join(STEAM_LAYOUT_FILE)).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(normalize_steam_layout_slug(trimmed).to_string())
}

pub fn write_steam_layout_setting(slug: &str) -> std::io::Result<()> {
    let norm = normalize_steam_layout_slug(slug);
    let path = cache_dir().join(STEAM_LAYOUT_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{norm}\n"))
}

pub fn read_steam_material_setting() -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join(STEAM_MATERIAL_FILE)).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let m = SteamMaterial::from_slug(trimmed).unwrap_or(SteamMaterial::Auto);
    Some(m.slug().to_string())
}

pub fn write_steam_material_setting(slug: &str) -> std::io::Result<()> {
    let m = SteamMaterial::from_slug(slug).unwrap_or(SteamMaterial::Auto);
    let path = cache_dir().join(STEAM_MATERIAL_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{}\n", m.slug()))
}

pub fn read_steam_scale_setting() -> Option<u32> {
    fs::read_to_string(cache_dir().join(STEAM_SCALE_FILE))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .map(|v| v.clamp(85, 140))
}

pub fn write_steam_scale_setting(scale: u32) -> std::io::Result<()> {
    let path = cache_dir().join(STEAM_SCALE_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{}\n", scale.clamp(85, 140)))
}

pub fn read_steam_opacity_setting() -> Option<u32> {
    fs::read_to_string(cache_dir().join(STEAM_OPACITY_FILE))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .map(|v| v.clamp(60, 100))
}

pub fn write_steam_opacity_setting(opacity: u32) -> std::io::Result<()> {
    let path = cache_dir().join(STEAM_OPACITY_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{}\n", opacity.clamp(60, 100)))
}

// ============================================================================
// Per-App Visual Overrides (Layer 2: System Theme + Optional Per-App Material/Layout)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuiteAppMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub bin_name: &'static str,
    pub has_layouts: bool,
}

pub const SUITE_APPS: &[SuiteAppMeta] = &[
    SuiteAppMeta {
        slug: "files",
        title: "Soberano Files",
        summary: "Gerenciador de arquivos nativo (abas, painel duplo, preview e 5 layouts).",
        bin_name: "soberano-files-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "audio",
        title: "Soberano Audio",
        summary: "Mixer PipeWire, EQ paramétrico, saída/entrada e roteamento por app.",
        bin_name: "soberano-audiod-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "wallpaper",
        title: "Wallpapers & Oficina",
        summary: "Galeria estática, Wallpaper Engine e Oficina Steam integrada.",
        bin_name: "wallpaper-picker-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "sysup",
        title: "Central de Updates",
        summary: "Atualização do sistema, modo autônomo e pré-voo Doctor.",
        bin_name: "soberano-sysup-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "displays",
        title: "Monitores & Display",
        summary: "Arrasto 1:1 de telas, resolução, Hz, VRR e escala.",
        bin_name: "display-picker-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "overview",
        title: "Overview & Alt+Tab",
        summary: "Visão panorâmica de workspaces e alternador visual de janelas.",
        bin_name: "soberano-overview-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "session",
        title: "Menu de Sessão",
        summary: "Desligar, reiniciar, hibernar S4, bloquear e sair da sessão.",
        bin_name: "soberano-session-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "keybinds",
        title: "Atalhos & Ajuda",
        summary: "Guia buscável em tempo real de todos os atalhos do Hyprland.",
        bin_name: "soberano-keybinds-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "hardware",
        title: "Hardware & Energia",
        summary: "Menu rápido de energia, GPU, CPU e telemetria.",
        bin_name: "soberano-hardware-menu-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "polkit",
        title: "Autenticação Polkit",
        summary: "Diálogo nativo de autorização administrativa em Rust + GTK4.",
        bin_name: "soberano-polkit-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "shot",
        title: "Captura & Editor",
        summary: "Ferramenta nativa de screenshot, anotações e lupa de pixels.",
        bin_name: "soberano-shot-rs",
        has_layouts: true,
    },
    SuiteAppMeta {
        slug: "studio",
        title: "Soberano Studio",
        summary: "O próprio estúdio de temas, presets, menu, bloqueio e loja.",
        bin_name: "soberano-theme-rs",
        has_layouts: true,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolLayoutMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub badge: &'static str,
}

pub const FILES_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Tema do Sistema",
        summary: "Segue automaticamente o layout padrão com barra lateral de locais e lista limpa.",
        badge: "SISTEMA",
    },
    ToolLayoutMeta {
        slug: "clean",
        title: "Limpo Moderno",
        summary: "Espaçamento amplo, navegação equilibrada e leitura arejada de pastas.",
        badge: "CLÁSSICO",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Compacto Denso",
        summary: "Trilho enxuto e máxima quantidade de arquivos visíveis por tela.",
        badge: "DENSO",
    },
    ToolLayoutMeta {
        slug: "studio",
        title: "Studio · Quick Look",
        summary: "Três colunas com painel de pré-visualização rápida sempre integrado à direita.",
        badge: "3 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "cyber",
        title: "Cyber · Painel Duplo",
        summary: "Arquitetura em painel duplo dividido (F3) com moldura tática 0px.",
        badge: "SPLIT",
    },
    ToolLayoutMeta {
        slug: "commander",
        title: "Commander · 2 Painéis",
        summary: "Dois painéis independentes lado a lado sem barra lateral (estilo Norton/MC).",
        badge: "COMMANDER",
    },
    ToolLayoutMeta {
        slug: "gallery",
        title: "Galeria · Contact Sheet",
        summary: "Abre direto em grade de miniaturas grandes com foco visual em mídia e pastas.",
        badge: "GALERIA",
    },
    ToolLayoutMeta {
        slug: "focus",
        title: "Foco Teclado · Zen",
        summary: "Oculta a barra lateral e dedica 100% da largura aos arquivos e busca rápida.",
        badge: "ZEN",
    },
    ToolLayoutMeta {
        slug: "bottom-bar",
        title: "Barra Inferior · Deck",
        summary: "Barra de navegação, busca e ações posicionada na base da janela.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "right-sidebar",
        title: "Sidebar Direita",
        summary: "Espelha o painel de locais, favoritos e discos para a lateral direita.",
        badge: "DIREITA",
    },
];

pub const AUDIO_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Clássico · Abas",
        summary: "Cabeçalho de saída/cena com abas Mixer e Cenas e canais em cartões horizontais.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "console",
        title: "Mesa Console · Faders",
        summary: "Mesa de som profissional com canais lado a lado e faders verticais reais.",
        badge: "PRO DESK",
    },
    ToolLayoutMeta {
        slug: "split",
        title: "Split Estúdio · 2 Colunas",
        summary: "Canais de áudio na coluna esquerda e Aplicativos/Roteamento simultâneos na direita.",
        badge: "2 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Compacto Tático",
        summary: "Faixas enxutas de alta densidade ocupando o mínimo de altura na tela.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "rack",
        title: "Rack 19\" · Estúdio",
        summary: "Módulos horizontais largos estilo rack de estúdio com medidor técnico e botões alinhados.",
        badge: "RACK 19\"",
    },
    ToolLayoutMeta {
        slug: "streamer",
        title: "Broadcast · Streamer",
        summary: "Aplicativos ativos em destaque no topo para roteamento imediato e canais logo abaixo.",
        badge: "STREAMER",
    },
    ToolLayoutMeta {
        slug: "grid",
        title: "Grade de Blocos · 2×2",
        summary: "Canais organizados em grade de cartões largos de 2 colunas com leitura de volume destacada.",
        badge: "2×2 GRID",
    },
    ToolLayoutMeta {
        slug: "minimal",
        title: "Strip Flutuante",
        summary: "Modo enxuto sem abas secundárias focado apenas nos faders principais e saída.",
        badge: "MINIMAL",
    },
    ToolLayoutMeta {
        slug: "sidebar",
        title: "Estúdio · Barra Lateral",
        summary: "Controle de saída, cenas e novo canal numa barra lateral fixa à esquerda + mixer à direita.",
        badge: "SIDEBAR",
    },
    ToolLayoutMeta {
        slug: "patchbay",
        title: "Patchbay · Roteamento",
        summary: "Coluna esquerda compacta de destinos/canais e coluna direita ampla de streams e cenas.",
        badge: "PATCHBAY",
    },
];

pub const WALLPAPER_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Cinema Split",
        summary: "Palco Hero em destaque à esquerda e grade visual de papéis de parede à direita.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "gallery",
        title: "Galeria Full · 5 Colunas",
        summary: "Oculta a coluna lateral e expande a grade de papéis de parede de ponta a ponta.",
        badge: "5 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "banner",
        title: "Banner Topo + Grade",
        summary: "Faixa horizontal compacta de destaque no topo com grade 4 colunas logo abaixo.",
        badge: "BANNER",
    },
    ToolLayoutMeta {
        slug: "mirrored",
        title: "Vitrine Direita",
        summary: "Grade de seleção à esquerda e painel Hero de detalhes à direita.",
        badge: "ESPELHADO",
    },
    ToolLayoutMeta {
        slug: "cinema",
        title: "Palco Cinema · 2 Colunas",
        summary: "Hero panorâmico ampliado à esquerda com galeria curatorial de 2 colunas largas.",
        badge: "CINEMA",
    },
    ToolLayoutMeta {
        slug: "wall",
        title: "Mural 6 Colunas",
        summary: "Deck ampliado sem palco lateral exibindo 6 colunas simultâneas de miniaturas.",
        badge: "6 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "strip",
        title: "Faixa Inferior · Dock",
        summary: "Grade 4 colunas ocupando o topo e faixa horizontal de preview/ação ancorada na base.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Deck Rápido · Compacto",
        summary: "Janela menor e ágil (1040px) focada em troca rápida com 3 colunas limpas.",
        badge: "COMPACTO",
    },
    ToolLayoutMeta {
        slug: "wide-split",
        title: "Estúdio Panorâmico",
        summary: "Deck ultra-largo (1600px) unindo palco Hero à esquerda e 4 colunas à direita.",
        badge: "ULTRAWIDE",
    },
    ToolLayoutMeta {
        slug: "showcase",
        title: "Curadoria · Cards Grandes",
        summary: "Banner superior enxuto com grade de 2 colunas gigantes para avaliar detalhes.",
        badge: "VITRINE",
    },
];

pub const SYSUP_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Central Clássica",
        summary: "Painel central vertical equilibrado com telemetria Doctor, modo e agendamento.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "wide",
        title: "Dashboard · 2 Colunas",
        summary: "Painel largo dividido: telemetria e agendamento na esquerda, perfis na direita.",
        badge: "2 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "dock",
        title: "Gaveta Lateral Direita",
        summary: "Ancorado na borda direita em altura total como centro de controle lateral.",
        badge: "DIREITA",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Compacto Rápido",
        summary: "Cartão enxuto de 480px focado em atualização em 1 clique.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "dock-left",
        title: "Gaveta Lateral Esquerda",
        summary: "Painel vertical de altura total ancorado na borda esquerda da tela.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "banner-top",
        title: "Faixa Superior · Topo",
        summary: "Centro horizontal amplo ancorado no topo com os 3 perfis lado a lado.",
        badge: "FAIXA TOPO",
    },
    ToolLayoutMeta {
        slug: "cards-row",
        title: "Perfis em 3 Colunas",
        summary: "Janela larga centralizada exibindo os 3 modos de atualização em cartões lado a lado.",
        badge: "3 CARDS",
    },
    ToolLayoutMeta {
        slug: "split-flipped",
        title: "Split Invertido",
        summary: "Modos de compilação em destaque na esquerda e telemetria/agenda na direita.",
        badge: "ESPELHADO",
    },
    ToolLayoutMeta {
        slug: "terminal",
        title: "Console Técnico · CLI",
        summary: "Tipografia monoespaçada, bordas retas 0px e proporção técnica de terminal.",
        badge: "TERMINAL",
    },
    ToolLayoutMeta {
        slug: "minimal",
        title: "Disparo Expresso",
        summary: "Oculta agenda avançada e deixa apenas contadores, perfis e botão Atualizar.",
        badge: "EXPRESSO",
    },
];

pub const DISPLAYS_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Grade 4 Colunas",
        summary: "Modal clássico com monitor no topo e grade de resoluções/Hz em 4 colunas.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "split",
        title: "Split Lateral · 2 Colunas",
        summary: "Controles de monitor, VRR, rotação e escala na esquerda e resoluções na direita.",
        badge: "2 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "wide",
        title: "Estúdio Largo · 5 Colunas",
        summary: "Janela panorâmica de 1180px exibindo 5 colunas de modos simultaneamente.",
        badge: "5 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Compacto · 2 Colunas",
        summary: "Seletor vertical estreito de 640px ideal para telas menores ou ajustes rápidos.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "split-right",
        title: "Split Invertido",
        summary: "Grade de resoluções/Hz à esquerda e controles de monitor/VRR/escala à direita.",
        badge: "ESPELHADO",
    },
    ToolLayoutMeta {
        slug: "list",
        title: "Lista Técnica · 1 Coluna",
        summary: "Cada resolução e taxa de atualização em faixa horizontal limpa de leitura imediata.",
        badge: "LISTA",
    },
    ToolLayoutMeta {
        slug: "dock-right",
        title: "Gaveta Direita",
        summary: "Painel vertical compacto de 520px ancorado no lado direito da tela.",
        badge: "DIREITA",
    },
    ToolLayoutMeta {
        slug: "dock-left",
        title: "Gaveta Esquerda",
        summary: "Painel vertical compacto de 520px ancorado no lado esquerdo da tela.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "ultra",
        title: "Mural 6 Colunas",
        summary: "Painel panorâmico de 1360px exibindo 6 colunas de modos lado a lado.",
        badge: "6 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "focused",
        title: "Mesa de Controle · Dual",
        summary: "Controles organizados em 2 colunas no topo sobre grade equilibrada de 3 colunas.",
        badge: "MESA",
    },
];

pub const OVERVIEW_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Grade 5×2 Panorâmica",
        summary: "Visão clássica em 2 linhas de 5 workspaces centralizada sobre o desktop.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "strip",
        title: "Faixa Horizontal · 5×1",
        summary: "Cinco workspaces alinhados em uma única faixa panorâmica centralizada.",
        badge: "5×1 FAIXA",
    },
    ToolLayoutMeta {
        slug: "focus",
        title: "Foco Amplo · 3×2",
        summary: "Miniaturas bem maiores em grade 3×2 para leitura imediata das janelas.",
        badge: "3×2 AMPLO",
    },
    ToolLayoutMeta {
        slug: "dock-top",
        title: "Dock Superior · 6×1",
        summary: "Faixa panorâmica de 6 workspaces ancorada no topo estilo Mission Control.",
        badge: "TOPO",
    },
    ToolLayoutMeta {
        slug: "dock-bottom",
        title: "Dock Inferior · 6×1",
        summary: "Faixa de 6 workspaces ancorada na base da tela deixando o desktop livre acima.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "cinema",
        title: "Cinema · 4×2",
        summary: "Oito miniaturas amplas em grade simétrica 4×2 com escala aumentada.",
        badge: "4×2 CINEMA",
    },
    ToolLayoutMeta {
        slug: "quad",
        title: "Quadrante Gigante · 2×2",
        summary: "Quatro miniaturas gigantes (escala 0.28) para inspecionar janelas em detalhe.",
        badge: "2×2 GIGANTE",
    },
    ToolLayoutMeta {
        slug: "tower",
        title: "Torre Vertical · 2×5",
        summary: "Grade vertical de 2 colunas × 5 linhas ideal para monitores altos ou fluxos laterais.",
        badge: "2×5 TORRE",
    },
    ToolLayoutMeta {
        slug: "panorama",
        title: "Panorama · 8×1",
        summary: "Oito workspaces lado a lado numa única linha panorâmica de ponta a ponta.",
        badge: "8×1 LINHA",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Mini Grade · 5×2",
        summary: "Todos os 10 workspaces em formato compacto discreto no centro da tela.",
        badge: "MINI",
    },
];

pub const SESSION_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Grade 3×2 Clássica",
        summary: "Seis cartões de energia organizados em grade simétrica 3×2 com atalhos.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "dock",
        title: "Dock Horizontal · 1×6",
        summary: "Todas as 6 ações de energia alinhadas lado a lado em uma barra horizontal.",
        badge: "1×6 DOCK",
    },
    ToolLayoutMeta {
        slug: "medallions",
        title: "Medalhões Circulares",
        summary: "Botões circulares amplos estilo console flutuando no centro da tela.",
        badge: "CIRCULAR",
    },
    ToolLayoutMeta {
        slug: "vertical",
        title: "Lista Vertical · Menu",
        summary: "Menu vertical estreito com linhas horizontais rápidas para teclado.",
        badge: "LISTA",
    },
    ToolLayoutMeta {
        slug: "hero-2x3",
        title: "Cartões Hero · 2×3",
        summary: "Duas colunas largas com 3 linhas de cartões de energia de alto impacto.",
        badge: "2×3 HERO",
    },
    ToolLayoutMeta {
        slug: "top-bar",
        title: "Faixa Superior · Topo",
        summary: "Barra horizontal de energia ancorada no topo da tela sem tampar o centro.",
        badge: "TOPO",
    },
    ToolLayoutMeta {
        slug: "bottom-dock",
        title: "Dock Inferior · Base",
        summary: "Dock de sessão ancorada na parte baixa da tela estilo console/OS.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "split-info",
        title: "Split Sistema + Ações",
        summary: "Coluna esquerda dedicada a usuário, uptime e perfil + grade 3×2 à direita.",
        badge: "SPLIT",
    },
    ToolLayoutMeta {
        slug: "terminal",
        title: "Terminal · TUI Teclado",
        summary: "Lista monoespaçada estilo comando com bordas retas 0px e teclas em destaque.",
        badge: "TUI",
    },
    ToolLayoutMeta {
        slug: "pills",
        title: "Cápsulas · 2×3",
        summary: "Seis botões em pílula totalmente arredondados dispostos em 2 colunas enxutas.",
        badge: "PÍLULAS",
    },
];

pub const KEYBINDS_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Grade 2 Colunas",
        summary: "Categorias distribuídas em 2 colunas amplas com barra de abas no topo.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "wall",
        title: "Mural 3 Colunas · Largo",
        summary: "Painel panorâmico de 3 colunas mostrando o máximo de atalhos sem rolar.",
        badge: "3 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "single",
        title: "Lista Focada · 1 Coluna",
        summary: "Coluna única centralizada de leitura rápida como paleta de comandos.",
        badge: "1 COLUNA",
    },
    ToolLayoutMeta {
        slug: "sidebar",
        title: "Barra Lateral Esquerda",
        summary: "Categorias empilhadas em barra lateral vertical à esquerda dos atalhos.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "sidebar-right",
        title: "Barra Lateral Direita",
        summary: "Atalhos em destaque à esquerda com filtro vertical de categorias à direita.",
        badge: "DIREITA",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Guia Rápido · Compacto",
        summary: "Janela menor (920px) com linhas condensadas para consulta relâmpago.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "mega-wall",
        title: "Mural 4 Colunas · Full",
        summary: "Painel ultra-amplo (1620px) em 4 colunas exibindo quase todo o sistema de uma vez.",
        badge: "4 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "dock-left",
        title: "Gaveta Esquerda",
        summary: "Coluna vertical alta ancorada na borda esquerda da tela.",
        badge: "DOCK ESQ",
    },
    ToolLayoutMeta {
        slug: "dock-right",
        title: "Gaveta Direita",
        summary: "Coluna vertical alta ancorada na borda direita da tela.",
        badge: "DOCK DIR",
    },
    ToolLayoutMeta {
        slug: "sheet",
        title: "Folha Técnica · Mono",
        summary: "Cheatsheet monoespaçado com bordas 0px e densidade de manual técnico.",
        badge: "MAN PAGE",
    },
];

pub const HARDWARE_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Popover Canto Direito",
        summary: "Cartão vertical clássico ancorado no canto superior direito.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "dashboard",
        title: "Dashboard 2×2 · Centro",
        summary: "HUD central em grade 2×2 com CPU, RAM, Disco e Processos lado a lado.",
        badge: "2×2 HUD",
    },
    ToolLayoutMeta {
        slug: "cockpit",
        title: "Faixa Cockpit · Topo",
        summary: "Barra horizontal panorâmica ancorada no topo com todas as métricas em linha.",
        badge: "TOPO 1×4",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Compacto Minimal",
        summary: "Faixa vertical ultra-enxuta de 272px no canto superior direito.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "top-left",
        title: "Popover Topo-Esquerdo",
        summary: "Cartão vertical clássico ancorado no canto superior esquerdo da tela.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "bottom-right",
        title: "Dock Canto Inferior",
        summary: "Painel de telemetria ancorado no canto inferior direito.",
        badge: "INF DIR",
    },
    ToolLayoutMeta {
        slug: "bottom-cockpit",
        title: "Cockpit Inferior · 1×4",
        summary: "Barra horizontal panorâmica de 4 métricas ancorada na base da tela.",
        badge: "BASE 1×4",
    },
    ToolLayoutMeta {
        slug: "sidebar-right",
        title: "Torre Lateral Direita",
        summary: "Painel vertical esticado na borda direita com telemetria completa.",
        badge: "TORRE",
    },
    ToolLayoutMeta {
        slug: "wide-split",
        title: "Estúdio Largo · 2 Colunas",
        summary: "Janela centralizada de 780px separando CPU/RAM à esquerda e Disco/Processos à direita.",
        badge: "SPLIT",
    },
    ToolLayoutMeta {
        slug: "micro",
        title: "HUD Flutuante Central",
        summary: "Cartão compacto de 460px centralizado para leitura rápida sem poluição.",
        badge: "CENTRO",
    },
];

pub const POLKIT_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Cartão Clássico",
        summary: "Diálogo de autenticação centralizado vertical com detalhes expansíveis.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "split",
        title: "Split Escudo + Senha",
        summary: "Duas colunas: escudo e usuário em destaque na esquerda, senha na direita.",
        badge: "2 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "banner",
        title: "Faixa de Segurança · Topo",
        summary: "Barra horizontal larga ancorada no topo da tela para resposta imediata.",
        badge: "FAIXA TOPO",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Prompt Compacto",
        summary: "Diálogo minimalista de 360px direto ao campo de senha.",
        badge: "ENXUTO",
    },
    ToolLayoutMeta {
        slug: "split-right",
        title: "Split Invertido",
        summary: "Campo de senha e ações à esquerda com escudo e identidade à direita.",
        badge: "ESPELHADO",
    },
    ToolLayoutMeta {
        slug: "bottom-banner",
        title: "Faixa Inferior · Base",
        summary: "Barra horizontal de autenticação ancorada na parte baixa do monitor.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "tower",
        title: "Torre Vertical · Escudo",
        summary: "Cartão vertical com emblema ampliado no topo e botões empilhados full-width.",
        badge: "TORRE",
    },
    ToolLayoutMeta {
        slug: "terminal",
        title: "Prompt Terminal · Sudo",
        summary: "Visual monoespaçado 0px inspirado em prompt administrativo de console.",
        badge: "TERMINAL",
    },
    ToolLayoutMeta {
        slug: "wide-card",
        title: "Cartão Panorâmico",
        summary: "Diálogo largo (620px) com cabeçalho horizontal amplo e foco na senha.",
        badge: "LARGO",
    },
    ToolLayoutMeta {
        slug: "corner",
        title: "Canto Superior Direito",
        summary: "Prompt discreto de 400px ancorado no canto superior direito sem cobrir o centro.",
        badge: "CANTO",
    },
];

pub const SHOT_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Barra no Topo",
        summary: "Ferramentas de anotação alinhadas no topo acima da imagem capturada.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "bottom",
        title: "Dock Inferior",
        summary: "Imagem limpa em destaque no topo com a barra de ferramentas na base.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "rail",
        title: "Trilho Lateral Esquerdo",
        summary: "Barra vertical de ferramentas à esquerda liberando 100% da altura para o canvas.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Pílula Compacta · Topo",
        summary: "Barra flutuante centralizada enxuta no topo com foco máximo na captura.",
        badge: "FLUTUANTE",
    },
    ToolLayoutMeta {
        slug: "rail-right",
        title: "Trilho Lateral Direito",
        summary: "Canvas livre na esquerda com a barra vertical completa ancorada à direita.",
        badge: "DIREITA",
    },
    ToolLayoutMeta {
        slug: "bottom-pill",
        title: "Pílula Inferior · Base",
        summary: "Barra compacta centralizada flutuando logo abaixo da captura.",
        badge: "PÍLULA BASE",
    },
    ToolLayoutMeta {
        slug: "studio-split",
        title: "Estúdio Duplo · L-Frame",
        summary: "Ferramentas de desenho no trilho esquerdo + cores e ações na barra superior.",
        badge: "DUPLO",
    },
    ToolLayoutMeta {
        slug: "minimal",
        title: "Foco Total no Canvas",
        summary: "Oculta barra de status e reduz a toolbar ao mínimo para edição limpa.",
        badge: "ZEN",
    },
    ToolLayoutMeta {
        slug: "wide-dock",
        title: "Dock Estendido",
        summary: "Barra superior expandida de ponta a ponta com espaçamento confortável.",
        badge: "LARGO",
    },
    ToolLayoutMeta {
        slug: "flipped-studio",
        title: "Estúdio Invertido",
        summary: "Ferramentas de desenho no trilho direito + cores e exportação na barra inferior.",
        badge: "INVERTIDO",
    },
];

pub const STUDIO_TOOL_LAYOUTS: &[ToolLayoutMeta] = &[
    ToolLayoutMeta {
        slug: "auto",
        title: "Cabeçalho no Topo",
        summary: "Layout clássico com as 7 abas horizontais no topo e grade responsiva.",
        badge: "PADRÃO",
    },
    ToolLayoutMeta {
        slug: "sidebar",
        title: "Barra Lateral Esquerda",
        summary: "Navegação vertical dedicada à esquerda com toda a galeria livre à direita.",
        badge: "ESQUERDA",
    },
    ToolLayoutMeta {
        slug: "showcase",
        title: "Vitrine Cinema",
        summary: "Cartões maiores com menos colunas e miniaturas mais altas para curadoria visual.",
        badge: "CINEMA",
    },
    ToolLayoutMeta {
        slug: "compact",
        title: "Catálogo Denso",
        summary: "Mais colunas por linha e cartões enxutos para ver dezenas de itens de uma vez.",
        badge: "DENSO",
    },
    ToolLayoutMeta {
        slug: "sidebar-right",
        title: "Barra Lateral Direita",
        summary: "Galeria principal à esquerda com as 7 abas verticais fixas na borda direita.",
        badge: "DIREITA",
    },
    ToolLayoutMeta {
        slug: "bottom-nav",
        title: "Navegação Inferior",
        summary: "Cabeçalho limpo no topo com todas as 7 abas numa dock horizontal na base.",
        badge: "BASE",
    },
    ToolLayoutMeta {
        slug: "minimal",
        title: "Galeria Limpa · Foco",
        summary: "Oculta subtítulos secundários e comprime o topo para priorizar as miniaturas.",
        badge: "MINIMAL",
    },
    ToolLayoutMeta {
        slug: "editorial",
        title: "Editorial · 2 Colunas",
        summary: "Curadoria de arte em 2 colunas gigantes com miniaturas panorâmicas.",
        badge: "2 COLUNAS",
    },
    ToolLayoutMeta {
        slug: "wall",
        title: "Mural Panorâmico",
        summary: "Máximo de colunas simultâneas (+2 extras) para visão geral instantânea.",
        badge: "MURAL",
    },
    ToolLayoutMeta {
        slug: "sidebar-cinema",
        title: "Sidebar + Vitrine Cinema",
        summary: "Combina barra lateral esquerda fixa com cartões grandes estilo cinema.",
        badge: "PRO STUDIO",
    },
];

pub fn tool_layouts(slug: &str) -> &'static [ToolLayoutMeta] {
    match slug.trim().to_ascii_lowercase().as_str() {
        "files" => FILES_TOOL_LAYOUTS,
        "audio" => AUDIO_TOOL_LAYOUTS,
        "wallpaper" => WALLPAPER_TOOL_LAYOUTS,
        "sysup" => SYSUP_TOOL_LAYOUTS,
        "displays" => DISPLAYS_TOOL_LAYOUTS,
        "overview" => OVERVIEW_TOOL_LAYOUTS,
        "session" => SESSION_TOOL_LAYOUTS,
        "keybinds" => KEYBINDS_TOOL_LAYOUTS,
        "hardware" => HARDWARE_TOOL_LAYOUTS,
        "polkit" => POLKIT_TOOL_LAYOUTS,
        "shot" => SHOT_TOOL_LAYOUTS,
        "studio" => STUDIO_TOOL_LAYOUTS,
        _ => FILES_TOOL_LAYOUTS,
    }
}

pub fn read_tool_layout(slug: &str) -> String {
    let ov = read_app_theme_override(slug);
    let raw = ov.layout.as_deref().unwrap_or("auto");
    let valid = tool_layouts(slug);
    if let Some(found) = valid.iter().find(|l| l.slug.eq_ignore_ascii_case(raw)) {
        found.slug.to_string()
    } else {
        "auto".to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilesLayoutMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub const FILES_LAYOUTS: &[FilesLayoutMeta] = &[
    FilesLayoutMeta {
        slug: "auto",
        title: "Tema do Sistema",
        summary: "Usa automaticamente os raios, espaçamentos e fonte do tema do sistema.",
    },
    FilesLayoutMeta {
        slug: "clean",
        title: "Limpo",
        summary: "Proporções equilibradas com respiro moderno e cantos suaves.",
    },
    FilesLayoutMeta {
        slug: "compact",
        title: "Compacto",
        summary: "Máxima densidade de arquivos por tela com linhas enxutas.",
    },
    FilesLayoutMeta {
        slug: "studio",
        title: "Studio",
        summary: "Três colunas com Quick Look integrado e hierarquia editorial.",
    },
    FilesLayoutMeta {
        slug: "cyber",
        title: "Cyber HUD",
        summary: "Cantos 0px afiados, painel duplo (F3) e tipografia monoespaçada.",
    },
    FilesLayoutMeta {
        slug: "commander",
        title: "Commander",
        summary: "Dois painéis lado a lado sempre ativos sem sidebar (estilo Norton/MC).",
    },
    FilesLayoutMeta {
        slug: "gallery",
        title: "Galeria",
        summary: "Abre em modo grade com miniaturas maiores e foco visual.",
    },
    FilesLayoutMeta {
        slug: "focus",
        title: "Foco Zen",
        summary: "Oculta a barra lateral para dedicar 100% da tela aos arquivos.",
    },
    FilesLayoutMeta {
        slug: "bottom-bar",
        title: "Barra Base",
        summary: "Barra de navegação e busca movida para a base da janela.",
    },
    FilesLayoutMeta {
        slug: "right-sidebar",
        title: "Sidebar Direita",
        summary: "Barra lateral de locais, favoritos e discos espelhada para a direita.",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SuiteMaterial {
    #[default]
    Auto,
    PrismGlass,
    DeckOled,
    CyberHud,
    CarbonForge,
    BlueprintCad,
    EditorialPaper,
    PhosphorCrt,
    MatteStudio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuiteMaterialMeta {
    pub material: SuiteMaterial,
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub const SUITE_MATERIALS: &[SuiteMaterialMeta] = &[
    SuiteMaterialMeta {
        material: SuiteMaterial::Auto,
        slug: "auto",
        title: "Tema do Sistema",
        summary: "Segue automaticamente o tema ativo do sistema (cores, fonte, raios e textura).",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::PrismGlass,
        slug: "prism-glass",
        title: "Vidro Prismático",
        summary: "Superfície translúcida cristalina com reflexo diagonal e borda sutil.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::DeckOled,
        slug: "deck-oled",
        title: "OLED Puro",
        summary: "Contraste profundo estilo OLED com halo de destaque no topo.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::CyberHud,
        slug: "cyber-hud",
        title: "Cyber HUD",
        summary: "Cantos 0px retos, malha tática discreta, borda 2px e fonte mono.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::CarbonForge,
        slug: "carbon-forge",
        title: "Carbono Forjado",
        summary: "Trama geométrica de fibra de carbono 100% Matugen e topo acentuado.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::BlueprintCad,
        slug: "blueprint-cad",
        title: "Blueprint CAD",
        summary: "Grade técnica de engenharia 24px com molduras precisas 0px.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::EditorialPaper,
        slug: "editorial-paper",
        title: "Editorial Paper",
        summary: "Estética de catálogo impresso, dobra diagonal suave e tipografia serif.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::PhosphorCrt,
        slug: "phosphor-crt",
        title: "Phosphor CRT",
        summary: "Scanlines horizontais sutis, contorno brilhante e espírito terminal.",
    },
    SuiteMaterialMeta {
        material: SuiteMaterial::MatteStudio,
        slug: "matte-studio",
        title: "Fosco Minimal",
        summary: "Superfícies foscas serenas sem textura nem ruído visual.",
    },
];

/// Formats a CSS color with alpha safely for BOTH GTK4 named tokens (`@accent_color`
/// -> `alpha(@accent_color, 0.20)`) and raw hex strings (`#88c0d0` -> `rgba(136, 192, 208, 0.20)`),
/// preventing GTK4 CSS parsers from silently dropping `alpha(#hex, ...)` rules.
pub fn css_alpha(color_tok: &str, alpha: f32) -> String {
    let a = alpha.clamp(0.0, 1.0);
    let t = color_tok.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return format!("rgba({r}, {g}, {b}, {a:.2})");
            }
        }
    }
    format!("alpha({t}, {a:.2})")
}

impl SuiteMaterial {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::PrismGlass => "prism-glass",
            Self::DeckOled => "deck-oled",
            Self::CyberHud => "cyber-hud",
            Self::CarbonForge => "carbon-forge",
            Self::BlueprintCad => "blueprint-cad",
            Self::EditorialPaper => "editorial-paper",
            Self::PhosphorCrt => "phosphor-crt",
            Self::MatteStudio => "matte-studio",
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "inherit" | "mae" | "tema" => Some(Self::Auto),
            "prism-glass" | "glass" | "vidro" => Some(Self::PrismGlass),
            "deck-oled" | "oled" | "deck" => Some(Self::DeckOled),
            "cyber-hud" | "cyber" | "hud" => Some(Self::CyberHud),
            "carbon-forge" | "carbon" | "carbono" => Some(Self::CarbonForge),
            "blueprint-cad" | "blueprint" | "cad" => Some(Self::BlueprintCad),
            "editorial-paper" | "editorial" | "paper" | "origami" => Some(Self::EditorialPaper),
            "phosphor-crt" | "phosphor" | "crt" | "terminal" => Some(Self::PhosphorCrt),
            "matte-studio" | "matte" | "fosco" | "minimal" => Some(Self::MatteStudio),
            _ => None,
        }
    }

    pub fn apply_to_suite_style(
        self,
        st: ThemeUiStyle,
        shell_sel: &str,
        card_sel: &str,
        accent_tok: &str,
        fg_tok: &str,
        is_light: bool,
    ) -> (ThemeUiStyle, String) {
        self.apply_to_suite_style_inner(st, shell_sel, card_sel, accent_tok, fg_tok, is_light, false)
    }

    pub fn apply_to_suite_style_inner(
        self,
        mut st: ThemeUiStyle,
        shell_sel: &str,
        card_sel: &str,
        accent_tok: &str,
        fg_tok: &str,
        is_light: bool,
        has_explicit_opacity: bool,
    ) -> (ThemeUiStyle, String) {
        let acc = |a: f32| css_alpha(accent_tok, a);
        let fg = |a: f32| css_alpha(fg_tok, a);

        match self {
            Self::Auto => {
                let tex = st.texture_css_with_tokens(shell_sel, card_sel, accent_tok, fg_tok);
                (st, tex)
            }
            Self::PrismGlass => {
                if !has_explicit_opacity {
                    st.shell_bg_alpha = st.shell_bg_alpha.min(0.74);
                }
                st.shell_radius = 20;
                st.card_radius = 14;
                st.control_radius = 10;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let sheen = if is_light { 0.24 } else { 0.20 };
                let gloss = if is_light {
                    "rgba(255,255,255,0.52)"
                } else {
                    "rgba(255,255,255,0.12)"
                };
                let rim = if is_light {
                    "rgba(255,255,255,0.75)"
                } else {
                    "rgba(255,255,255,0.24)"
                };
                let css = format!(
                    "{shell_sel} {{ background-image: linear-gradient(135deg, {} 0%, transparent 46%, {} 100%); border: 1px solid {}; box-shadow: 0 22px 60px rgba(0, 0, 0, 0.48), inset 0 1px 0 {rim}; }}\n\
                     {card_sel} {{ background-image: linear-gradient(155deg, {gloss} 0%, transparent 56%, {} 100%); border: 1px solid {}; }}\n",
                    acc(sheen),
                    acc(0.12),
                    acc(0.56),
                    acc(0.08),
                    acc(0.46),
                );
                (st, css)
            }
            Self::DeckOled => {
                if !has_explicit_opacity {
                    st.shell_bg_alpha = 0.95;
                }
                st.shell_radius = 16;
                st.card_radius = 12;
                st.control_radius = 10;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let css = if is_light {
                    format!(
                        "{shell_sel} {{ background-image: radial-gradient(ellipse at 50% 0%, {}, transparent 62%); border: 1px solid {}; }}\n\
                         {card_sel} {{ border: 1px solid {}; }}\n",
                        acc(0.18),
                        fg(0.22),
                        fg(0.18),
                    )
                } else {
                    format!(
                        "{shell_sel} {{ background-color: rgba(2, 3, 5, {:.2}); background-image: radial-gradient(ellipse at 50% 0%, {}, transparent 58%); border: 1px solid {}; box-shadow: 0 24px 68px rgba(0, 0, 0, 0.88), inset 0 1px 0 {}; }}\n\
                         {card_sel} {{ background-color: rgba(10, 12, 18, 0.92); border: 1px solid {}; }}\n",
                        st.shell_bg_alpha.clamp(0.55, 1.0),
                        acc(0.22),
                        acc(0.44),
                        acc(0.42),
                        acc(0.36),
                    )
                };
                (st, css)
            }
            Self::CyberHud => {
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 0;
                st.pill_radius = 2;
                st.shell_bw = 2;
                st.font_family = "'SpaceMono Nerd Font', 'JetBrainsMono Nerd Font', monospace";
                st.letter_spacing = "1.0px";
                let g = if is_light { 0.13 } else { 0.14 };
                let css = format!(
                    "{shell_sel} {{ background-image: repeating-linear-gradient(90deg, transparent, transparent 31px, {} 32px), repeating-linear-gradient(0deg, transparent, transparent 31px, {} 32px); border-radius: 0px; border: 2px solid {}; border-left: 4px solid {accent_tok}; box-shadow: 0 22px 60px rgba(0, 0, 0, 0.72), 0 0 22px {}; }}\n\
                     {card_sel} {{ border-radius: 0px; border: 1px solid {}; border-left: 3px solid {accent_tok}; }}\n",
                    acc(g),
                    acc(g),
                    acc(0.84),
                    acc(0.24),
                    acc(0.52),
                );
                (st, css)
            }
            Self::CarbonForge => {
                st.shell_radius = 6;
                st.card_radius = 6;
                st.control_radius = 4;
                st.pill_radius = 4;
                st.shell_bw = 2;
                let w1 = if is_light { 0.10 } else { 0.12 };
                let w2 = if is_light { 0.08 } else { 0.10 };
                let css = format!(
                    "{shell_sel} {{ background-image: repeating-linear-gradient(45deg, {} 0px, {} 3px, transparent 3px, transparent 10px), repeating-linear-gradient(-45deg, {} 0px, {} 3px, transparent 3px, transparent 10px); border: 1px solid {}; border-top: 3px solid {accent_tok}; box-shadow: 0 22px 58px rgba(0, 0, 0, 0.76), inset 0 1px 0 {}; }}\n\
                     {card_sel} {{ border: 1px solid {}; border-top: 2px solid {accent_tok}; }}\n",
                    fg(w1),
                    fg(w1),
                    acc(w2),
                    acc(w2),
                    fg(0.28),
                    acc(0.45),
                    fg(0.26),
                );
                (st, css)
            }
            Self::BlueprintCad => {
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 0;
                st.pill_radius = 0;
                st.shell_bw = 2;
                st.font_family = "'JetBrainsMono Nerd Font', monospace";
                st.letter_spacing = "0.7px";
                let g = if is_light { 0.14 } else { 0.13 };
                let css = format!(
                    "{shell_sel} {{ background-image: repeating-linear-gradient(0deg, transparent, transparent 19px, {} 20px), repeating-linear-gradient(90deg, transparent, transparent 19px, {} 20px); border-radius: 0px; border: 2px solid {}; box-shadow: 0 20px 54px rgba(0, 0, 0, 0.68), inset 0 0 0 5px transparent, inset 0 0 0 6px {}; }}\n\
                     {card_sel} {{ border-radius: 0px; border: 1px solid {}; }}\n",
                    acc(g),
                    acc(g),
                    acc(0.86),
                    acc(0.44),
                    acc(0.58),
                );
                (st, css)
            }
            Self::EditorialPaper => {
                st.shell_radius = 0;
                st.card_radius = 0;
                st.control_radius = 2;
                st.pill_radius = 0;
                st.shell_bw = 1;
                st.font_family = "'Source Serif 4', 'Noto Serif', serif";
                st.letter_spacing = "0.2px";
                let fold = if is_light { 0.16 } else { 0.14 };
                let css = format!(
                    "{shell_sel} {{ background-image: linear-gradient(124deg, {} 0%, transparent 36%, {} 36.2%, transparent 66%); border-radius: 0px; border: 1px solid {}; border-top: 3px solid {fg_tok}; box-shadow: 6px 6px 0 {}; }}\n\
                     {card_sel} {{ border-radius: 0px; border: 1px solid {}; }}\n",
                    acc(fold),
                    fg(0.08),
                    fg(0.38),
                    fg(0.28),
                    fg(0.34),
                );
                (st, css)
            }
            Self::PhosphorCrt => {
                st.shell_radius = 4;
                st.card_radius = 4;
                st.control_radius = 2;
                st.pill_radius = 2;
                st.shell_bw = 2;
                st.font_family = "'JetBrainsMono Nerd Font', 'Fira Code', monospace";
                st.letter_spacing = "0.6px";
                let scan = if is_light { 0.10 } else { 0.18 };
                let dark_bg = if is_light {
                    String::new()
                } else {
                    format!("background-color: rgba(4, 8, 7, {:.2}); ", st.shell_bg_alpha.clamp(0.55, 1.0))
                };
                let css = format!(
                    "{shell_sel} {{ {dark_bg}background-image: repeating-linear-gradient(0deg, transparent 0px, transparent 2px, {} 2px, {} 4px); border: 2px solid {}; box-shadow: 0 22px 60px rgba(0, 0, 0, 0.86), 0 0 24px {}; }}\n\
                     {card_sel} {{ border: 1px solid {}; }}\n",
                    acc(scan),
                    acc(scan),
                    acc(0.88),
                    acc(0.28),
                    acc(0.68),
                );
                (st, css)
            }
            Self::MatteStudio => {
                if !has_explicit_opacity {
                    st.shell_bg_alpha = 0.96;
                }
                st.shell_radius = 14;
                st.card_radius = 12;
                st.control_radius = 8;
                st.pill_radius = 999;
                st.shell_bw = 1;
                let css = format!(
                    "{shell_sel} {{ background-image: none; border: 1px solid {}; box-shadow: 0 18px 46px rgba(0, 0, 0, 0.46); }}\n\
                     {card_sel} {{ background-image: none; border: 1px solid {}; }}\n",
                    fg(0.18),
                    fg(0.14),
                );
                (st, css)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AppThemeOverride {
    pub material: SuiteMaterial,
    pub layout: Option<String>,
    pub opacity: Option<u8>,
}

impl AppThemeOverride {
    pub fn is_default(&self) -> bool {
        self.material == SuiteMaterial::Auto
            && self
                .layout
                .as_deref()
                .map(|s| s.is_empty() || s == "auto")
                .unwrap_or(true)
            && self.opacity.is_none()
    }
}

pub fn app_themes_path() -> PathBuf {
    cache_dir().join(APP_THEMES_FILE)
}

fn parse_app_themes_toml(raw: &str) -> Vec<(String, AppThemeOverride)> {
    let mut out: Vec<(String, AppThemeOverride)> = Vec::new();
    let mut cur_slug: Option<String> = None;
    let mut cur_ov = AppThemeOverride::default();

    let flush = |out: &mut Vec<(String, AppThemeOverride)>,
                 slug: Option<String>,
                 ov: AppThemeOverride| {
        if let Some(s) = slug {
            if !s.is_empty() && !ov.is_default() {
                if let Some(pos) = out.iter().position(|(k, _)| k == &s) {
                    out[pos].1 = ov;
                } else {
                    out.push((s, ov));
                }
            }
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(sec) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            flush(&mut out, cur_slug.take(), std::mem::take(&mut cur_ov));
            let s = sec.trim().to_ascii_lowercase();
            if s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
            {
                cur_slug = Some(s);
            }
            continue;
        }
        if cur_slug.is_none() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        match key {
            "material" => {
                cur_ov.material = SuiteMaterial::from_slug(val).unwrap_or(SuiteMaterial::Auto);
            }
            "layout" => {
                if val.is_empty() || val.eq_ignore_ascii_case("auto") {
                    cur_ov.layout = None;
                } else {
                    cur_ov.layout = Some(val.to_ascii_lowercase());
                }
            }
            "opacity" => {
                if let Ok(n) = val.parse::<u8>() {
                    cur_ov.opacity = Some(n.clamp(65, 100));
                }
            }
            _ => {}
        }
    }
    flush(&mut out, cur_slug, cur_ov);
    out
}

fn format_app_themes_toml(entries: &[(String, AppThemeOverride)]) -> String {
    let mut s = String::from(
        "# Soberano per-app visual overrides (auto-managed by Studio & apps)\n\
         # Apps omitted here inherit 100% of the active Soberano Mother theme.\n\n",
    );
    for (slug, ov) in entries {
        if ov.is_default() {
            continue;
        }
        s.push_str(&format!("[{slug}]\n"));
        if ov.material != SuiteMaterial::Auto {
            s.push_str(&format!("material = \"{}\"\n", ov.material.slug()));
        }
        if let Some(l) = ov.layout.as_deref() {
            if !l.is_empty() && l != "auto" {
                s.push_str(&format!("layout = \"{l}\"\n"));
            }
        }
        if let Some(op) = ov.opacity {
            s.push_str(&format!("opacity = {}\n", op.clamp(65, 100)));
        }
        s.push('\n');
    }
    s
}

pub fn read_all_app_theme_overrides() -> Vec<(String, AppThemeOverride)> {
    read_all_app_theme_overrides_from(&app_themes_path())
}

fn read_all_app_theme_overrides_from(path: &PathBuf) -> Vec<(String, AppThemeOverride)> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_app_themes_toml(&raw)
}

pub fn read_app_theme_override(app_slug: &str) -> AppThemeOverride {
    let key = app_slug.trim().to_ascii_lowercase();
    read_all_app_theme_overrides()
        .into_iter()
        .find(|(s, _)| s == &key)
        .map(|(_, ov)| ov)
        .unwrap_or_default()
}

pub fn write_app_theme_override(app_slug: &str, ov: &AppThemeOverride) -> std::io::Result<()> {
    write_app_theme_override_at(&app_themes_path(), app_slug, ov)
}

fn write_app_theme_override_at(
    path: &PathBuf,
    app_slug: &str,
    ov: &AppThemeOverride,
) -> std::io::Result<()> {
    let key = app_slug.trim().to_ascii_lowercase();
    let mut entries = read_all_app_theme_overrides_from(path);
    entries.retain(|(s, _)| s != &key);
    if !ov.is_default() {
        entries.push((key, ov.clone()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, format_app_themes_toml(&entries))?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn reset_all_app_theme_overrides() -> std::io::Result<()> {
    let path = app_themes_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, format_app_themes_toml(&[]))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

impl ThemeUiStyle {
    /// Resolves the active System theme plus any per-app override (Layer 2)
    /// (`material`, `opacity`) for `app_slug`.
    /// When the app has no override (`Auto`), returns the exact Mother style
    /// and Mother texture CSS bit-for-bit.
    pub fn resolve_for_app_with_tokens(
        app_slug: &str,
        shell_sel: &str,
        card_sel: &str,
        accent_tok: &str,
        fg_tok: &str,
    ) -> (Self, String) {
        let mut st = Self::active();
        let ov = read_app_theme_override(app_slug);
        let has_explicit_opacity = ov.opacity.is_some();
        if let Some(op) = ov.opacity {
            st.shell_bg_alpha = (op.clamp(65, 100) as f32) / 100.0;
        }
        let is_light = is_light_theme_active();
        ov.material.apply_to_suite_style_inner(
            st,
            shell_sel,
            card_sel,
            accent_tok,
            fg_tok,
            is_light,
            has_explicit_opacity,
        )
    }

    pub fn resolve_for_app(app_slug: &str, shell_sel: &str, card_sel: &str) -> (Self, String) {
        Self::resolve_for_app_with_tokens(
            app_slug,
            shell_sel,
            card_sel,
            "@accent_color",
            "@window_fg_color",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn covers_all_23_themes_with_unique_slugs_and_zero_hardcoded_hex() {
        let mut slugs = HashSet::new();
        for id in 1..=THEME_COUNT {
            let st = ThemeUiStyle::for_theme(id);
            assert_eq!(st.theme_id, id);
            assert!(!st.display_name.is_empty());
            assert!(slugs.insert(st.slug), "duplicate slug on theme {id}");
            assert!((0.80..=0.99).contains(&st.shell_bg_alpha));
            assert!(st.shell_bw == 1 || st.shell_bw == 2);

            let tex = st.texture_css(".shell", ".card");
            assert!(
                !tex.contains('#'),
                "theme {id} ({}) leaked hardcoded hex in texture_css: {tex}",
                st.slug
            );
            let sb = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
            assert!(
                !sb.contains('#'),
                "theme {id} ({}) leaked hardcoded hex in entry_and_scrollbar_css: {sb}",
                st.slug
            );
        }
        assert_eq!(slugs.len(), 23);
    }

    #[test]
    fn architectural_themes_are_sharp_and_organic_themes_are_rounded() {
        for sharp_id in [2, 11, 12, 15, 16, 20, 21] {
            let st = ThemeUiStyle::for_theme(sharp_id);
            assert_eq!(st.shell_radius, 0, "theme {sharp_id} must be 0px sharp");
            assert_eq!(st.card_radius, 0, "theme {sharp_id} cards must be 0px sharp");
        }
        for organic_id in [7, 13, 23] {
            let st = ThemeUiStyle::for_theme(organic_id);
            assert!(st.shell_radius >= 20, "theme {organic_id} must be >= 20px rounded");
            assert_eq!(st.control_radius, 999, "theme {organic_id} controls must be pill");
        }
    }

    #[test]
    fn out_of_range_theme_falls_back_to_nordic() {
        assert_eq!(ACTIVE_THEME_FILE, "soberano_active_theme.txt");
        assert_eq!(ThemeUiStyle::for_theme(0), ThemeUiStyle::for_theme(1));
        assert_eq!(ThemeUiStyle::for_theme(99), ThemeUiStyle::for_theme(1));
    }

    #[test]
    fn external_override_applies_validated_values_and_blocks_injection() {
        let base = ThemeUiStyle::for_theme(1);
        let raw = r#"
            [ui]
            texture_preset = 21
            shell_radius = 0
            card_radius = 0
            control_radius = 9999
            shell_bw = 2
            font_preset = "mono"
            title_transform = "uppercase"
            letter_spacing = "0.85px"
            # malicious value should be ignored
            title_transform = "uppercase; background: red"
            font_preset = "ComicSans; } window { color: #ff0000"
        "#;
        let morphed = base.with_override_toml(raw);
        assert_eq!(morphed.theme_id, 21);
        assert_eq!(morphed.shell_radius, 0);
        assert_eq!(morphed.card_radius, 0);
        assert_eq!(morphed.control_radius, 999);
        assert_eq!(morphed.shell_bw, 2);
        assert_eq!(morphed.font_family, "'JetBrainsMono Nerd Font', monospace");
        assert_eq!(morphed.title_transform, "uppercase");
        assert!(!morphed.texture_css(".s", ".c").contains('#'));
    }

    #[test]
    fn all_23_builtins_and_26_store_presets_have_49_distinct_fonts() {
        let mut fonts = HashSet::new();
        for id in 1..=THEME_COUNT {
            let st = ThemeUiStyle::for_theme(id);
            let primary = primary_font_name(st.font_family);
            assert!(
                fonts.insert(primary),
                "duplicate primary font '{primary}' on theme {id} ({})",
                st.slug
            );
        }
        assert_eq!(fonts.len(), 23);
        let store_presets = [
            "source-code-pro", "fira-code", "crimson-pro", "gentium", "hack",
            "ipaex", "iawriter", "geist-mono", "caladea", "junicode",
            "overpass", "ibm-plex", "arimo", "3270", "charis",
            "carlito", "0xproto", "bigblue", "commit-mono", "hasklig",
            "hermit", "victor-mono", "d2coding", "monaspace", "gomono",
            "libertinus",
        ];
        for preset in store_presets {
            let stack = map_font_preset(preset).expect("valid store font preset");
            let primary = primary_font_name(stack);
            assert!(
                fonts.insert(primary),
                "store font preset '{preset}' ('{primary}') duplicates an existing theme font"
            );
        }
        assert_eq!(fonts.len(), 49);

        // Ensure new material presets 24..=32 compile cleanly with zero hardcoded hex
        let base = ThemeUiStyle::for_theme(1);
        for mat in 24..=MATERIAL_COUNT {
            let morphed = base.with_override_toml(&format!("texture_preset = {mat}\n"));
            assert_eq!(morphed.theme_id, mat);
            let tex = morphed.texture_css(".shell", ".card");
            assert!(!tex.is_empty() && !tex.contains('#'), "material {mat} leaked hex or empty: {tex}");
        }
    }

    #[test]
    fn launcher_layouts_and_materials_cover_all_themes_without_hex() {
        assert_eq!(LAUNCHER_LAYOUTS.len(), 20);
        assert_eq!(LAUNCHER_MATERIALS.len(), 10);
        let mut l_slugs = HashSet::new();
        for m in LAUNCHER_LAYOUTS {
            assert!(l_slugs.insert(m.slug));
            assert_eq!(LauncherLayout::from_slug(m.slug), Some(m.layout));
            assert_eq!(m.layout.slug(), m.slug);
        }
        for id in 1..=THEME_COUNT {
            let l = LauncherLayout::default_for_theme(id);
            assert!(l_slugs.contains(l.slug()));
        }
        let base = ThemeUiStyle::for_theme(1);
        let mut m_slugs = HashSet::new();
        for m in LAUNCHER_MATERIALS {
            assert!(m_slugs.insert(m.slug));
            assert_eq!(LauncherMaterial::from_slug(m.slug), Some(m.material));
            for is_light in [false, true] {
                let (_, css) = m.material.apply_to_style_with_mode(
                    base,
                    ".launcher-shell",
                    ".launcher-row",
                    is_light,
                );
                assert!(!css.is_empty());
                assert!(
                    !css.contains('#'),
                    "material {} (light={is_light}) leaked hex: {css}",
                    m.slug
                );
            }
        }
    }

    #[test]
    fn oled_material_uses_light_tokens_in_light_mode_and_pitch_black_in_dark() {
        let base = ThemeUiStyle::for_theme(1);
        let (_, light_css) = LauncherMaterial::Oled.apply_to_style_with_mode(
            base,
            ".launcher-shell",
            ".launcher-row",
            true,
        );
        assert!(light_css.contains("@window_bg_color"));
        assert!(light_css.contains("@card_bg_color"));
        assert!(!light_css.contains("rgba(0, 0, 0, 0.97)"));
        assert!(!light_css.contains("rgba(12, 12, 14"));

        let (_, dark_css) = LauncherMaterial::Oled.apply_to_style_with_mode(
            base,
            ".launcher-shell",
            ".launcher-row",
            false,
        );
        assert!(dark_css.contains("rgba(0, 0, 0, 0.97)"));
        assert!(dark_css.contains("rgba(12, 12, 14, 0.94)"));
    }

    #[test]
    fn steam_layouts_and_materials_have_zero_hex_in_light_and_dark() {
        assert_eq!(STEAM_LAYOUTS.len(), 4);
        assert_eq!(STEAM_MATERIALS.len(), 8);
        let base = ThemeUiStyle::for_theme(1);
        for m in STEAM_MATERIALS {
            assert_eq!(SteamMaterial::from_slug(m.slug), Some(m.material));
            for is_light in [false, true] {
                let (_, css) = m.material.apply_to_steam_style(base, is_light);
                assert!(
                    !css.contains('#'),
                    "steam material {} (light={is_light}) leaked hex: {css}",
                    m.slug
                );
            }
        }
    }

    #[test]
    fn gtk_palette_fallback_classifies_light_and_dark_surfaces() {
        let light = "@define-color window_bg_color #f5fafd;\n@define-color window_fg_color #171c1f;\n";
        let dark = "@define-color window_bg_color #101418;\n@define-color window_fg_color #e2e6ea;\n";
        assert_eq!(css_window_bg_is_light(light), Some(true));
        assert_eq!(css_window_bg_is_light(dark), Some(false));
        assert_eq!(css_window_bg_is_light("@define-color accent_color #005d76;\n"), None);
        assert_eq!(css_window_bg_is_light("@define-color window_bg_color #zzzzzz;\n"), None);
    }

    #[test]
    fn suite_level3_materials_have_zero_hex_and_override_roundtrips_cleanly() {
        assert_eq!(SUITE_APPS.len(), 12);
        assert_eq!(SUITE_MATERIALS.len(), 9);
        assert_eq!(FILES_LAYOUTS.len(), 10);
        let base = ThemeUiStyle::for_theme(1);
        for m in SUITE_MATERIALS {
            assert_eq!(SuiteMaterial::from_slug(m.slug), Some(m.material));
            for is_light in [false, true] {
                let (_, css) = m.material.apply_to_suite_style(
                    base,
                    ".app-shell",
                    ".app-card",
                    "@accent_color",
                    "@window_fg_color",
                    is_light,
                );
                assert!(
                    !css.contains('#'),
                    "suite material {} (light={is_light}) leaked hex: {css}",
                    m.slug
                );
            }
        }

        let dir = env::temp_dir().join(format!("soberano-lvl3-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("app_themes.toml");

        let ov = AppThemeOverride {
            material: SuiteMaterial::PrismGlass,
            layout: Some("studio".to_string()),
            opacity: Some(78),
        };
        write_app_theme_override_at(&p, "files", &ov).unwrap();
        let all = read_all_app_theme_overrides_from(&p);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].0, "files");
        assert_eq!(all[0].1, ov);

        // Resetting back to Auto prunes entry cleanly
        write_app_theme_override_at(&p, "files", &AppThemeOverride::default()).unwrap();
        assert!(read_all_app_theme_overrides_from(&p).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn css_alpha_converts_hex_to_rgba_and_prism_glass_enables_auto_translucency() {
        assert_eq!(css_alpha("#88c0d0", 0.25), "rgba(136, 192, 208, 0.25)");
        assert_eq!(css_alpha("@accent_color", 0.40), "alpha(@accent_color, 0.40)");

        let base = ThemeUiStyle::for_theme(1);
        assert!(base.shell_bg_alpha > 0.85);
        // Without explicit opacity, PrismGlass automatically lowers alpha for real translucency
        let (glass_auto, glass_hex_css) = SuiteMaterial::PrismGlass.apply_to_suite_style_inner(
            base,
            ".modal-card",
            ".mode-card",
            "#88c0d0",
            "#e5e9f0",
            false,
            false,
        );
        assert!(glass_auto.shell_bg_alpha <= 0.74);
        assert!(glass_hex_css.contains("rgba(136, 192, 208,"));
        assert!(!glass_hex_css.contains("alpha(#"));

        // With explicit user opacity (e.g., 100% solid), user choice wins
        let mut solid_base = base;
        solid_base.shell_bg_alpha = 1.0;
        let (glass_solid, _) = SuiteMaterial::PrismGlass.apply_to_suite_style_inner(
            solid_base,
            ".modal-card",
            ".mode-card",
            "@accent_color",
            "@window_fg_color",
            false,
            true,
        );
        assert!((glass_solid.shell_bg_alpha - 1.0).abs() < 0.001);

        // Every one of the 12 Ferramentas Soberanas exposes 10 unique layouts starting with "auto"
        let mut total_layouts = 0usize;
        for tool in SUITE_APPS {
            assert!(tool.has_layouts, "tool {} must expose layouts", tool.slug);
            let lays = tool_layouts(tool.slug);
            assert_eq!(lays.len(), 10, "tool {} must expose exactly 10 layouts", tool.slug);
            assert_eq!(lays[0].slug, "auto");
            let uniq: HashSet<&str> = lays.iter().map(|l| l.slug).collect();
            assert_eq!(uniq.len(), lays.len(), "duplicate layout slugs in {}", tool.slug);
            total_layouts += lays.len();
        }
        assert_eq!(total_layouts, 120);
    }
}
