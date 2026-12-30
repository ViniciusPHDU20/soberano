use gtk4::gdk;
use gtk4::CssProvider;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePreset {
    System,
    ObsidianCobalt,
    TacticalEmerald,
    CyberNeon,
    CrimsonStealth,
    PaperLight,
}

impl ThemePreset {
    pub const ALL: &'static [ThemePreset] = &[
        ThemePreset::System,
        ThemePreset::ObsidianCobalt,
        ThemePreset::TacticalEmerald,
        ThemePreset::CyberNeon,
        ThemePreset::CrimsonStealth,
        ThemePreset::PaperLight,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::ObsidianCobalt => "obsidian-cobalt",
            Self::TacticalEmerald => "tactical-emerald",
            Self::CyberNeon => "cyber-neon",
            Self::CrimsonStealth => "crimson-stealth",
            Self::PaperLight => "paper-light",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Tema: Sistema (Soberano)",
            Self::ObsidianCobalt => "Tema: Obsidian Cobalt",
            Self::TacticalEmerald => "Tema: Tactical Emerald",
            Self::CyberNeon => "Tema: Cyber Neon",
            Self::CrimsonStealth => "Tema: Crimson Stealth",
            Self::PaperLight => "Tema: Paper Light",
        }
    }

    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "obsidian-cobalt" => Self::ObsidianCobalt,
            "tactical-emerald" => Self::TacticalEmerald,
            "cyber-neon" => Self::CyberNeon,
            "crimson-stealth" => Self::CrimsonStealth,
            "paper-light" => Self::PaperLight,
            _ => Self::System,
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as u32
    }

    pub fn from_index(idx: u32) -> Self {
        Self::ALL
            .get(idx as usize)
            .copied()
            .unwrap_or(Self::System)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiGrammar {
    pub shell_bg_alpha: f32,
    pub shell_border_alpha: f32,
    pub neutral_shell_border: bool,
    pub shell_bw: u8,
    pub shell_radius: u16,
    pub card_radius: u16,
    pub control_radius: u16,
    pub pill_radius: u16,
    pub font_family: String,
    pub title_transform: String,
    pub letter_spacing: String,
}

impl Default for UiGrammar {
    fn default() -> Self {
        Self {
            shell_bg_alpha: 0.96,
            shell_border_alpha: 0.42,
            neutral_shell_border: false,
            shell_bw: 1,
            shell_radius: 10,
            card_radius: 8,
            control_radius: 6,
            pill_radius: 999,
            font_family: "'Inter', 'Noto Sans', sans-serif".to_string(),
            title_transform: "none".to_string(),
            letter_spacing: "0.4px".to_string(),
        }
    }
}

/// Applies fast Wayland GTK4 defaults while keeping `__GLX_VENDOR_LIBRARY_NAME`
/// intact so launched terminals or tools inherit GPU environment cleanly.
pub fn init_fast_gtk_env() {
    if env::var_os("GSK_RENDERER").is_none() {
        env::set_var("GSK_RENDERER", "cairo");
    }
    if env::var_os("GDK_DISABLE").is_none() {
        env::set_var("GDK_DISABLE", "vulkan,gl,dmabuf");
    }
    if env::var_os("GTK_A11Y").is_none() {
        env::set_var("GTK_A11Y", "none");
    }
}

pub fn load_saved_preset() -> ThemePreset {
    let path = config_dir().join("soberano-eac-sandbox/theme.txt");
    fs::read_to_string(path)
        .map(|s| ThemePreset::from_slug(&s))
        .unwrap_or(ThemePreset::System)
}

pub fn save_preset(preset: ThemePreset) {
    let dir = config_dir().join("soberano-eac-sandbox");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("theme.txt"), format!("{}\n", preset.slug()));
}

/// Returns a lightweight fingerprint of Soberano theme files so the GUI can
/// live-reload when the user switches desktop themes or wallpapers.
pub fn system_theme_fingerprint() -> u64 {
    let paths = [
        config_dir().join("gtk-4.0/colors.css"),
        cache_dir().join("soberano_active_theme_ui.toml"),
        cache_dir().join("soberano_active_font.txt"),
        cache_dir().join("soberano_matugen_light.txt"),
        cache_dir().join("soberano_active_theme.txt"),
    ];
    let mut acc: u64 = 1469598103934665603;
    for p in paths {
        if let Ok(meta) = fs::metadata(p) {
            let secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64))
                .unwrap_or(0);
            acc = acc.wrapping_mul(1099511628211) ^ secs ^ meta.len();
        }
    }
    acc
}

/// Installs or reloads the CSS provider on the default GDK display.
pub fn apply_theme(preset: ThemePreset, existing: Option<&CssProvider>) -> CssProvider {
    let css = build_theme_css(preset);
    let provider = existing.cloned().unwrap_or_else(|| {
        let p = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &p,
                gtk4::STYLE_PROVIDER_PRIORITY_USER,
            );
        }
        p
    });
    provider.load_from_string(&css);
    provider
}

pub fn build_theme_css(preset: ThemePreset) -> String {
    let (palette_css, is_light, grammar) = match preset {
        ThemePreset::System => {
            let matugen = load_matugen_colors_css();
            let light = detect_light_mode(matugen.as_deref());
            let mut gram = load_soberano_ui_grammar();
            if let Some(font) = load_soberano_active_font() {
                gram.font_family = format!("'{font}', sans-serif");
            }
            let pal = matugen.unwrap_or_else(|| preset_palette(ThemePreset::ObsidianCobalt).0.to_string());
            (pal, light, gram)
        }
        other => {
            let (pal, light, mut gram) = preset_palette(other);
            if let Some(font) = load_soberano_active_font() {
                gram.font_family = format!("'{font}', sans-serif");
            }
            (pal.to_string(), light, gram)
        }
    };

    let shell_border = if grammar.neutral_shell_border {
        format!("alpha(@window_fg_color, {:.2})", grammar.shell_border_alpha)
    } else {
        format!("alpha(@accent_color, {:.2})", grammar.shell_border_alpha)
    };
    let card_border = if grammar.neutral_shell_border {
        "alpha(@window_fg_color, 0.14)".to_string()
    } else {
        "alpha(@accent_color, 0.24)".to_string()
    };

    let (muted_fg, surface_alt, hover_bg, ok_fg, warn_fg, fail_fg, info_fg, danger_bg) = if is_light
    {
        (
            "alpha(@window_fg_color, 0.66)",
            "alpha(@window_fg_color, 0.05)",
            "alpha(@window_fg_color, 0.09)",
            "#15803d",
            "#b45309",
            "#b91c1c",
            "#1d4ed8",
            "rgba(220, 38, 38, 0.12)",
        )
    } else {
        (
            "alpha(@window_fg_color, 0.70)",
            "alpha(@window_fg_color, 0.04)",
            "alpha(@accent_color, 0.12)",
            "#4ade80",
            "#fbbf24",
            "#f87171",
            "@accent_color",
            "rgba(239, 68, 68, 0.16)",
        )
    };

    let shell_r = grammar.shell_radius;
    let card_r = grammar.card_radius;
    let ctrl_r = grammar.control_radius;
    let pill_r = grammar.pill_radius;
    let bw = grammar.shell_bw.max(1);

    format!(
        "{palette_css}\n\
window.eac-window {{\n\
    background-image: none;\n\
    background-color: @window_bg_color;\n\
    color: @window_fg_color;\n\
    font-family: {font};\n\
}}\n\
.eac-root {{\n\
    background-image: linear-gradient(180deg, alpha(@headerbar_bg_color, 0.35), @window_bg_color 180px);\n\
}}\n\
.eac-header {{\n\
    background-image: linear-gradient(90deg, alpha(@accent_color, 0.10), alpha(@headerbar_bg_color, 0.92) 45%, alpha(@headerbar_bg_color, 0.96));\n\
    border-bottom: {bw}px solid {shell_border};\n\
    padding: 13px 18px;\n\
}}\n\
.eac-title {{\n\
    font-size: 16px;\n\
    font-weight: 800;\n\
    color: @accent_color;\n\
    text-transform: {tt};\n\
    letter-spacing: {ls};\n\
}}\n\
.eac-subtitle {{\n\
    font-size: 11.5px;\n\
    color: {muted_fg};\n\
}}\n\
.eac-nav-strip {{\n\
    background-color: alpha(@card_bg_color, 0.55);\n\
    border-bottom: 1px solid alpha(@window_fg_color, 0.10);\n\
    padding: 8px 16px;\n\
}}\n\
.eac-card {{\n\
    background-image: linear-gradient(180deg, alpha(@card_bg_color, 0.88), alpha(@window_bg_color, 0.94));\n\
    border: {bw}px solid {card_border};\n\
    border-radius: {card_r}px;\n\
    padding: 14px 16px;\n\
}}\n\
.eac-card-title {{\n\
    font-size: 12.5px;\n\
    font-weight: 800;\n\
    color: @accent_color;\n\
    text-transform: {tt};\n\
    letter-spacing: {ls};\n\
    margin-bottom: 4px;\n\
}}\n\
.eac-section-hint {{\n\
    font-size: 11.5px;\n\
    color: {muted_fg};\n\
}}\n\
.eac-check-row {{\n\
    background-color: alpha(@view_bg_color, 0.65);\n\
    border: 1px solid alpha(@window_fg_color, 0.11);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 9px 12px;\n\
}}\n\
.eac-pill {{\n\
    border-radius: {pill_r}px;\n\
    padding: 3px 10px;\n\
    font-size: 10.5px;\n\
    font-weight: 800;\n\
    letter-spacing: 0.4px;\n\
    border: 1px solid alpha(@window_fg_color, 0.16);\n\
    background-color: {surface_alt};\n\
}}\n\
.eac-pill-ok {{ color: {ok_fg}; border-color: alpha({ok_fg}, 0.55); background-color: alpha({ok_fg}, 0.13); }}\n\
.eac-pill-warn {{ color: {warn_fg}; border-color: alpha({warn_fg}, 0.55); background-color: alpha({warn_fg}, 0.13); }}\n\
.eac-pill-fail {{ color: {fail_fg}; border-color: alpha({fail_fg}, 0.55); background-color: alpha({fail_fg}, 0.13); }}\n\
.eac-pill-info {{ color: {info_fg}; border-color: alpha({info_fg}, 0.50); background-color: alpha({info_fg}, 0.13); }}\n\
button.eac-nav-btn {{\n\
    background-image: none;\n\
    background-color: transparent;\n\
    color: alpha(@window_fg_color, 0.80);\n\
    border: 1px solid transparent;\n\
    border-radius: {ctrl_r}px;\n\
    padding: 7px 14px;\n\
    font-weight: 700;\n\
    font-size: 12px;\n\
}}\n\
button.eac-nav-btn:hover {{\n\
    background-color: {hover_bg};\n\
    color: @window_fg_color;\n\
}}\n\
button.eac-nav-btn.active {{\n\
    background-color: alpha(@accent_bg_color, 0.20);\n\
    border-color: alpha(@accent_color, 0.65);\n\
    color: @accent_color;\n\
}}\n\
button.eac-primary {{\n\
    background-image: none;\n\
    background-color: @accent_bg_color;\n\
    color: @accent_fg_color;\n\
    border: 1px solid alpha(@accent_color, 0.90);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 8px 16px;\n\
    font-weight: 800;\n\
}}\n\
button.eac-primary:hover {{ opacity: 0.90; }}\n\
button.eac-primary:disabled {{ opacity: 0.42; }}\n\
button.eac-secondary {{\n\
    background-image: none;\n\
    background-color: alpha(@card_bg_color, 0.85);\n\
    color: @window_fg_color;\n\
    border: 1px solid alpha(@accent_color, 0.28);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 7px 14px;\n\
    font-weight: 700;\n\
}}\n\
button.eac-secondary:hover {{\n\
    background-color: {hover_bg};\n\
    border-color: alpha(@accent_color, 0.55);\n\
}}\n\
button.eac-danger {{\n\
    background-image: none;\n\
    background-color: {danger_bg};\n\
    color: {fail_fg};\n\
    border: 1px solid alpha({fail_fg}, 0.50);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 8px 14px;\n\
    font-weight: 800;\n\
}}\n\
button.eac-danger:hover {{ background-color: alpha({fail_fg}, 0.24); }}\n\
entry, passwordentry {{\n\
    background-image: none;\n\
    background-color: @view_bg_color;\n\
    color: @window_fg_color;\n\
    border: 1px solid alpha(@window_fg_color, 0.18);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 6px 10px;\n\
    outline-style: none;\n\
    outline-width: 0px;\n\
    outline-color: transparent;\n\
}}\n\
entry:focus-within, passwordentry:focus-within {{\n\
    border-color: @accent_color;\n\
}}\n\
dropdown > button {{\n\
    background-image: none;\n\
    background-color: @view_bg_color;\n\
    color: @window_fg_color;\n\
    border: 1px solid alpha(@accent_color, 0.30);\n\
    border-radius: {ctrl_r}px;\n\
    padding: 5px 10px;\n\
    outline-style: none;\n\
    outline-width: 0px;\n\
    outline-color: transparent;\n\
}}\n\
dropdown > button:hover {{ border-color: alpha(@accent_color, 0.65); }}\n\
popover > contents {{\n\
    background-color: @card_bg_color;\n\
    color: @window_fg_color;\n\
    border: 1px solid {shell_border};\n\
    border-radius: {card_r}px;\n\
}}\n\
switch {{\n\
    background-color: alpha(@window_fg_color, 0.18);\n\
    border: 1px solid alpha(@window_fg_color, 0.22);\n\
    border-radius: 999px;\n\
}}\n\
switch:checked {{\n\
    background-color: @accent_bg_color;\n\
    border-color: @accent_color;\n\
}}\n\
checkbutton > check {{\n\
    background-color: @view_bg_color;\n\
    border: 1px solid alpha(@accent_color, 0.45);\n\
    border-radius: 4px;\n\
}}\n\
checkbutton > check:checked {{\n\
    background-color: @accent_bg_color;\n\
    color: @accent_fg_color;\n\
    border-color: @accent_color;\n\
}}\n\
textview.eac-log, textview.eac-log text {{\n\
    font-family: monospace;\n\
    font-size: 11.5px;\n\
    background-color: @view_bg_color;\n\
    color: @window_fg_color;\n\
    border-radius: {shell_r}px;\n\
}}\n\
.eac-footer {{\n\
    background-color: alpha(@headerbar_bg_color, 0.85);\n\
    border-top: 1px solid alpha(@window_fg_color, 0.12);\n\
    padding: 8px 16px;\n\
}}\n\
.eac-kbd {{\n\
    font-family: monospace;\n\
    font-size: 11px;\n\
    font-weight: 800;\n\
    color: @accent_color;\n\
    padding: 2px 8px;\n\
    border-radius: {ctrl_r}px;\n\
    background-color: alpha(@accent_color, 0.10);\n\
    border: 1px solid alpha(@accent_color, 0.35);\n\
}}\n\
scrollbar slider {{\n\
    min-width: 6px;\n\
    min-height: 6px;\n\
    border-radius: 999px;\n\
    background-color: alpha(@accent_color, 0.36);\n\
}}\n\
scrollbar slider:hover {{ background-color: alpha(@accent_color, 0.65); }}\n",
        font = grammar.font_family,
        tt = grammar.title_transform,
        ls = grammar.letter_spacing,
    )
}

fn preset_palette(preset: ThemePreset) -> (&'static str, bool, UiGrammar) {
    match preset {
        ThemePreset::System | ThemePreset::ObsidianCobalt => (
            "@define-color window_bg_color #0c1018;\n\
             @define-color window_fg_color #e6edf7;\n\
             @define-color view_bg_color #080b11;\n\
             @define-color card_bg_color #131a26;\n\
             @define-color headerbar_bg_color #111722;\n\
             @define-color accent_bg_color #3b82f6;\n\
             @define-color accent_fg_color #ffffff;\n\
             @define-color accent_color #60a5fa;\n",
            false,
            UiGrammar::default(),
        ),
        ThemePreset::TacticalEmerald => (
            "@define-color window_bg_color #091311;\n\
             @define-color window_fg_color #e1f5ee;\n\
             @define-color view_bg_color #050c0a;\n\
             @define-color card_bg_color #0f1f1b;\n\
             @define-color headerbar_bg_color #0d1a17;\n\
             @define-color accent_bg_color #10b981;\n\
             @define-color accent_fg_color #031f16;\n\
             @define-color accent_color #34d399;\n",
            false,
            UiGrammar {
                shell_radius: 4,
                card_radius: 4,
                control_radius: 4,
                pill_radius: 4,
                title_transform: "uppercase".into(),
                letter_spacing: "0.7px".into(),
                ..UiGrammar::default()
            },
        ),
        ThemePreset::CyberNeon => (
            "@define-color window_bg_color #080c14;\n\
             @define-color window_fg_color #dcf7ff;\n\
             @define-color view_bg_color #04070d;\n\
             @define-color card_bg_color #0f1726;\n\
             @define-color headerbar_bg_color #0d1421;\n\
             @define-color accent_bg_color #00d9ff;\n\
             @define-color accent_fg_color #002933;\n\
             @define-color accent_color #00d9ff;\n",
            false,
            UiGrammar {
                shell_border_alpha: 0.56,
                shell_radius: 2,
                card_radius: 2,
                control_radius: 2,
                pill_radius: 2,
                title_transform: "uppercase".into(),
                letter_spacing: "0.8px".into(),
                ..UiGrammar::default()
            },
        ),
        ThemePreset::CrimsonStealth => (
            "@define-color window_bg_color #110b0e;\n\
             @define-color window_fg_color #f5e6ea;\n\
             @define-color view_bg_color #0a0608;\n\
             @define-color card_bg_color #1c1216;\n\
             @define-color headerbar_bg_color #170e12;\n\
             @define-color accent_bg_color #ef4444;\n\
             @define-color accent_fg_color #ffffff;\n\
             @define-color accent_color #fb7185;\n",
            false,
            UiGrammar {
                shell_radius: 6,
                card_radius: 6,
                control_radius: 5,
                pill_radius: 6,
                title_transform: "uppercase".into(),
                letter_spacing: "0.6px".into(),
                ..UiGrammar::default()
            },
        ),
        ThemePreset::PaperLight => (
            "@define-color window_bg_color #f4f6fa;\n\
             @define-color window_fg_color #0f172a;\n\
             @define-color view_bg_color #ffffff;\n\
             @define-color card_bg_color #ffffff;\n\
             @define-color headerbar_bg_color #e9eef6;\n\
             @define-color accent_bg_color #2563eb;\n\
             @define-color accent_fg_color #ffffff;\n\
             @define-color accent_color #1d4ed8;\n",
            true,
            UiGrammar {
                shell_border_alpha: 0.25,
                neutral_shell_border: true,
                shell_radius: 10,
                card_radius: 8,
                control_radius: 6,
                pill_radius: 999,
                ..UiGrammar::default()
            },
        ),
    }
}

fn config_dir() -> PathBuf {
    env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config"))
}

fn cache_dir() -> PathBuf {
    env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".cache"))
}

const GREETER_CACHE_DIR: &str = "/var/cache/soberano-greeter";

fn load_matugen_colors_css() -> Option<String> {
    if let Ok(raw) = fs::read_to_string(config_dir().join("gtk-4.0/colors.css")) {
        if raw.contains("@define-color window_bg_color") {
            let filtered: String = raw
                .lines()
                .filter(|l| l.trim_start().starts_with("@define-color"))
                .map(|l| format!("{l}\n"))
                .collect();
            if !filtered.is_empty() {
                return Some(filtered);
            }
        }
    }
    load_greeter_cache_palette_css()
}

/// Fallback for the isolated sandbox user (which has zero access to `/home/<admin>`):
/// reads the world-readable Matugen color palette synced by Soberano Greeter so the
/// in-session `--hud-keys` overlay stays visually harmonized with the active theme.
fn load_greeter_cache_palette_css() -> Option<String> {
    let raw = fs::read_to_string(PathBuf::from(GREETER_CACHE_DIR).join("wayle/matugen-colors.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let colors = json.get("colors")?;
    let light = detect_light_mode(None);
    let mode_key = if light { "light" } else { "dark" };
    let pick = |name: &str| -> Option<String> {
        let entry = colors.get(name)?;
        entry
            .get(mode_key)
            .or_else(|| entry.get("default"))
            .and_then(|m| m.get("color"))
            .and_then(|c| c.as_str())
            .filter(|s| s.starts_with('#') && s.len() == 7)
            .map(String::from)
    };
    let bg = pick("background")?;
    let fg = pick("on_background")?;
    let view = pick("surface_container_lowest").or_else(|| pick("surface")).unwrap_or_else(|| bg.clone());
    let card = pick("surface_container").or_else(|| pick("surface")).unwrap_or_else(|| bg.clone());
    let hdr = pick("surface_container_high").unwrap_or_else(|| card.clone());
    let acc = pick("primary")?;
    let acc_fg = pick("on_primary").unwrap_or_else(|| "#ffffff".to_string());
    Some(format!(
        "@define-color window_bg_color {bg};\n\
         @define-color window_fg_color {fg};\n\
         @define-color view_bg_color {view};\n\
         @define-color card_bg_color {card};\n\
         @define-color headerbar_bg_color {hdr};\n\
         @define-color accent_bg_color {acc};\n\
         @define-color accent_fg_color {acc_fg};\n\
         @define-color accent_color {acc};\n"
    ))
}

fn load_soberano_active_font() -> Option<String> {
    let raw = fs::read_to_string(cache_dir().join("soberano_active_font.txt"))
        .or_else(|_| fs::read_to_string(PathBuf::from(GREETER_CACHE_DIR).join("soberano_active_font.txt")))
        .ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\'', '"', ';', '\n']) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn detect_light_mode(css: Option<&str>) -> bool {
    if let Ok(raw) = fs::read_to_string(cache_dir().join("soberano_matugen_light.txt"))
        .or_else(|_| fs::read_to_string(PathBuf::from(GREETER_CACHE_DIR).join("soberano_matugen_light.txt")))
    {
        let t = raw.trim();
        if t.eq_ignore_ascii_case("true") {
            return true;
        }
        if t.eq_ignore_ascii_case("false") {
            return false;
        }
    }
    let Some(css) = css else { return false };
    for line in css.lines() {
        if let Some(rest) = line.trim().strip_prefix("@define-color window_bg_color ") {
            let hex = rest.trim().trim_end_matches(';').trim_start_matches('#');
            if hex.len() == 6 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    u8::from_str_radix(&hex[0..2], 16),
                    u8::from_str_radix(&hex[2..4], 16),
                    u8::from_str_radix(&hex[4..6], 16),
                ) {
                    let lum = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) / 255.0;
                    return lum >= 0.45;
                }
            }
        }
    }
    false
}

pub fn parse_soberano_ui_toml(raw: &str) -> UiGrammar {
    let mut g = UiGrammar::default();
    let Ok(doc) = raw.parse::<toml::Value>() else {
        return g;
    };
    let table = doc.get("ui").and_then(|v| v.as_table()).or_else(|| doc.as_table());
    let Some(tbl) = table else { return g };

    let read_str = |key: &str| -> Option<String> {
        tbl.get(key).map(|v| match v {
            toml::Value::String(s) => s.trim().to_string(),
            toml::Value::Integer(n) => n.to_string(),
            toml::Value::Float(f) => f.to_string(),
            toml::Value::Boolean(b) => b.to_string(),
            _ => String::new(),
        })
    };

    if let Some(v) = read_str("shell_bg_alpha").and_then(|s| s.parse::<f32>().ok()) {
        g.shell_bg_alpha = v.clamp(0.5, 1.0);
    }
    if let Some(v) = read_str("shell_border_alpha").and_then(|s| s.parse::<f32>().ok()) {
        g.shell_border_alpha = v.clamp(0.1, 1.0);
    }
    if let Some(v) = read_str("neutral_shell_border") {
        g.neutral_shell_border = v.eq_ignore_ascii_case("true");
    }
    if let Some(v) = read_str("shell_bw").and_then(|s| s.parse::<u8>().ok()) {
        g.shell_bw = v.clamp(1, 3);
    }
    if let Some(v) = read_str("shell_radius").and_then(|s| s.parse::<u16>().ok()) {
        g.shell_radius = v.min(20);
    }
    if let Some(v) = read_str("card_radius").and_then(|s| s.parse::<u16>().ok()) {
        g.card_radius = v.min(18);
    }
    if let Some(v) = read_str("control_radius").and_then(|s| s.parse::<u16>().ok()) {
        g.control_radius = v.min(14);
    }
    if let Some(v) = read_str("pill_radius").and_then(|s| s.parse::<u16>().ok()) {
        g.pill_radius = v.min(999);
    }
    if let Some(v) = read_str("title_transform") {
        if matches!(v.as_str(), "none" | "uppercase" | "lowercase" | "capitalize") {
            g.title_transform = v;
        }
    }
    if let Some(v) = read_str("letter_spacing") {
        if !v.is_empty() && v.len() <= 16 && !v.contains([';', '\n']) {
            g.letter_spacing = v;
        }
    }
    g
}

fn load_soberano_ui_grammar() -> UiGrammar {
    fs::read_to_string(cache_dir().join("soberano_active_theme_ui.toml"))
        .or_else(|_| fs::read_to_string(PathBuf::from(GREETER_CACHE_DIR).join("soberano_active_theme_ui.toml")))
        .map(|raw| parse_soberano_ui_toml(&raw))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_soberano_ui_toml() {
        let raw = r#"
[ui]
shell_bg_alpha = "0.94"
shell_border_alpha = "0.56"
neutral_shell_border = "false"
shell_bw = "1"
shell_radius = "2"
card_radius = "2"
control_radius = "2"
pill_radius = "2"
title_transform = "uppercase"
letter_spacing = "0.75px"
"#;
        let g = parse_soberano_ui_toml(raw);
        assert_eq!(g.shell_radius, 2);
        assert_eq!(g.card_radius, 2);
        assert_eq!(g.control_radius, 2);
        assert_eq!(g.pill_radius, 2);
        assert_eq!(g.title_transform, "uppercase");
        assert_eq!(g.letter_spacing, "0.75px");
        assert!(!g.neutral_shell_border);
    }

    #[test]
    fn generates_css_for_all_presets() {
        for preset in ThemePreset::ALL {
            let css = build_theme_css(*preset);
            assert!(css.contains("window.eac-window"));
            assert!(css.contains("@define-color window_bg_color"));
            assert!(css.contains("button.eac-primary"));
        }
    }
}
