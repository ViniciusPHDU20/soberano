//! Configuration, Matugen palette, theme DNA detection, and layout parsing.
//!
//! Reads `~/.config/wayle/config.toml`, `~/.cache/wayle/matugen-colors.json`,
//! `~/.config/wayle/styles/index.scss`, and `~/.config/wayle/styles/_theme_font.scss`
//! directly so all 48 Soberano themes (23 native + 25 Store) and all 26 bar presets
//! work seamlessly with zero schema translation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, a: f64) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }

    #[allow(dead_code)]
    pub fn mix(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub fn to_hex(self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn luminance(self) -> f64 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    pub fn from_hex(raw: &str) -> Option<Self> {
        let h = raw.trim().trim_start_matches('#');
        match h.len() {
            6 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()? as f64 / 255.0;
                let g = u8::from_str_radix(&h[2..4], 16).ok()? as f64 / 255.0;
                let b = u8::from_str_radix(&h[4..6], 16).ok()? as f64 / 255.0;
                Some(Self::new(r, g, b, 1.0))
            }
            8 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()? as f64 / 255.0;
                let g = u8::from_str_radix(&h[2..4], 16).ok()? as f64 / 255.0;
                let b = u8::from_str_radix(&h[4..6], 16).ok()? as f64 / 255.0;
                let a = u8::from_str_radix(&h[6..8], 16).ok()? as f64 / 255.0;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Palette {
    pub bg_base: Rgba,
    pub bg_surface: Rgba,
    pub bg_elevated: Rgba,
    pub fg_default: Rgba,
    pub fg_muted: Rgba,
    pub accent: Rgba,
    pub accent_fg: Rgba,
    pub red: Rgba,
    pub yellow: Rgba,
    pub green: Rgba,
    pub blue: Rgba,
    pub light_mode: bool,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            bg_base: Rgba::from_hex("#111318").unwrap(),
            bg_surface: Rgba::from_hex("#1d2026").unwrap(),
            bg_elevated: Rgba::from_hex("#282a31").unwrap(),
            fg_default: Rgba::from_hex("#e2e2e9").unwrap(),
            fg_muted: Rgba::from_hex("#c4c6d0").unwrap(),
            accent: Rgba::from_hex("#aac7ff").unwrap(),
            accent_fg: Rgba::from_hex("#111318").unwrap(),
            red: Rgba::from_hex("#ffb4ab").unwrap(),
            yellow: Rgba::from_hex("#e0c46c").unwrap(),
            green: Rgba::from_hex("#8cd5b0").unwrap(),
            blue: Rgba::from_hex("#aac7ff").unwrap(),
            light_mode: false,
        }
    }
}

impl Palette {
    pub fn resolve_color(&self, token: &str) -> Rgba {
        match token.trim() {
            "transparent" | "none" => Rgba::new(0.0, 0.0, 0.0, 0.0),
            "bg-base" => self.bg_base,
            "bg-surface" => self.bg_surface,
            "bg-elevated" => self.bg_elevated,
            "fg-default" => self.fg_default,
            "fg-muted" => self.fg_muted,
            "accent" | "primary" | "border-accent" => self.accent,
            "border-subtle" => self.fg_default.with_alpha(0.18),
            "auto" => self.accent_fg,
            "red" => self.red,
            "yellow" => self.yellow,
            "green" => self.green,
            "blue" => self.blue,
            other => Rgba::from_hex(other).unwrap_or(self.accent),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarLocation {
    Top,
    Bottom,
    Left,
    Right,
}

impl BarLocation {
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" => Self::Bottom,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Top,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    None,
    Sm,
    Md,
    Lg,
    Full,
}

impl Rounding {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "0" => Self::None,
            "sm" => Self::Sm,
            "md" => Self::Md,
            "lg" => Self::Lg,
            "full" | "pill" => Self::Full,
            _ => Self::Sm,
        }
    }

    pub fn px(self, height: f64) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Sm => 8.0,
            Self::Md => 12.0,
            Self::Lg => 18.0,
            Self::Full => (height * 0.5).max(10.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderLoc {
    None,
    All,
    Top,
    Bottom,
    Left,
    Right,
}

impl BorderLoc {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "all" => Self::All,
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Basic,
    BlockPrefix,
    IconSquare,
}

impl ButtonVariant {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "block-prefix" => Self::BlockPrefix,
            "icon-square" => Self::IconSquare,
            _ => Self::Basic,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeDna {
    Default,
    Velvet,
    Nordic,
    Cyberpunk,
    Macos,
    Stealth,
    Sakura,
    Everforest,
    Crimson,
    Aurora,
    Frost,
    Rog,
    Swiss,
    Retro,
    Archipelago,
    Zen,
    Blueprint,
    Portal,
    Baphomet,
    Chronos,
    Sonar,
    Origami,
    Tape,
    Biolum,
    Atrium,
    External,
}

impl ThemeDna {
    pub fn from_scss_partial(name: &str) -> Self {
        match name.trim().trim_start_matches('_') {
            "velvet" => Self::Velvet,
            "nordic" => Self::Nordic,
            "cyberpunk" => Self::Cyberpunk,
            "macos" => Self::Macos,
            "stealth" => Self::Stealth,
            "sakura" => Self::Sakura,
            "everforest" => Self::Everforest,
            "crimson" => Self::Crimson,
            "aurora" => Self::Aurora,
            "frost" => Self::Frost,
            "rog" => Self::Rog,
            "swiss" => Self::Swiss,
            "retro" => Self::Retro,
            "archipelago" => Self::Archipelago,
            "zen" => Self::Zen,
            "blueprint" => Self::Blueprint,
            "portal" => Self::Portal,
            "baphomet" => Self::Baphomet,
            "chronos" => Self::Chronos,
            "sonar" => Self::Sonar,
            "origami" => Self::Origami,
            "tape" => Self::Tape,
            "biolum" => Self::Biolum,
            "atrium" => Self::Atrium,
            "external_theme" => Self::External,
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum LayoutEntry {
    Module { id: String, class: Option<String> },
    Group { name: String, modules: Vec<LayoutEntry> },
}

#[derive(Clone, Debug)]
pub struct BarLayout {
    pub monitor: String,
    pub show: bool,
    pub left: Vec<LayoutEntry>,
    pub center: Vec<LayoutEntry>,
    pub right: Vec<LayoutEntry>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct CustomModuleCfg {
    pub id: String,
    pub command: String,
    pub mode: String, // "poll" | "watch"
    pub interval_ms: u64,
    pub format: String,
    pub icon_name: String,
    pub icon_color: String,
    pub icon_bg_color: String,
    pub label_color: String,
    pub label_max_length: usize,
    pub hide_if_empty: bool,
    pub left_click: String,
    pub right_click: String,
    pub middle_click: String,
}

#[derive(Clone, Debug)]
pub struct WorkspacesCfg {
    pub min_count: i32,
    pub monitor_specific: bool,
    pub show_special: bool,
    pub display_mode: String, // "label" | "icon" | "dot"
    pub active_indicator: String,
    pub workspace_map: BTreeMap<i32, String>,
}

impl Default for WorkspacesCfg {
    fn default() -> Self {
        Self {
            min_count: 9,
            monitor_specific: false,
            show_special: false,
            display_mode: "label".to_string(),
            active_indicator: "background".to_string(),
            workspace_map: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModuleVisual {
    pub icon_name: String,
    pub icon_show: bool,
    pub label_show: bool,
    pub format: String,
    pub label_max_length: usize,
    pub poll_interval_ms: u64,
    pub left_click: String,
    pub right_click: String,
    pub middle_click: String,
    pub icon_color: String,
    pub icon_bg_color: String,
    pub label_color: String,
}

impl Default for ModuleVisual {
    fn default() -> Self {
        Self {
            icon_name: String::new(),
            icon_show: true,
            label_show: true,
            format: String::new(),
            label_max_length: 40,
            poll_interval_ms: 3000,
            left_click: String::new(),
            right_click: String::new(),
            middle_click: String::new(),
            icon_color: "auto".to_string(),
            icon_bg_color: "accent".to_string(),
            label_color: "accent".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OsdCfg {
    pub enabled: bool,
    pub position: String,
    pub duration_ms: u64,
    pub margin: f64,
    pub border: bool,
}

impl Default for OsdCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            position: "bottom".to_string(),
            duration_ms: 2000,
            margin: 120.0,
            border: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NotifCfg {
    pub icon_name: String,
    pub icon_unread: String,
    pub icon_dnd: String,
    pub popup_position: String,
    pub popup_duration_ms: u64,
    pub label_show: bool,
}

impl Default for NotifCfg {
    fn default() -> Self {
        Self {
            icon_name: "cm-mod-bell-symbolic".to_string(),
            icon_unread: "cm-mod-bell-unread-symbolic".to_string(),
            icon_dnd: "cm-mod-bell-dnd-symbolic".to_string(),
            popup_position: "top-right".to_string(),
            popup_duration_ms: 4500,
            label_show: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ExternalStyleHints {
    pub bar_radius: Option<[f64; 4]>,
    pub group_radius: Option<[f64; 4]>,
    pub button_radius: Option<f64>,
    pub ws_radius: Option<f64>,
    pub ws_active_solid: bool,
    pub ws_active_underline: bool,
    pub bar_top_accent: bool,
    pub bar_bottom_accent: bool,
    pub bar_right_accent: bool,
    pub bar_top_fg: bool,
    pub group_top_accent: bool,
    pub group_bottom_accent: bool,
    pub ws_item_border: bool,
}

#[derive(Clone, Debug)]
pub struct BarConfig {
    pub scale: f64,
    pub styling_scale: f64,
    pub location: BarLocation,
    pub exclusive: bool,
    pub inset_edge_px: i32,
    pub inset_ends_px: i32,
    pub padding_px: f64,
    pub padding_ends_px: f64,
    pub module_gap_px: f64,
    pub bg_token: String,
    pub bg_opacity: f64,
    pub border_location: BorderLoc,
    pub border_width: f64,
    pub border_color: String,
    pub rounding: Rounding,
    pub button_variant: ButtonVariant,
    pub button_bg_opacity: f64,
    pub button_rounding: Rounding,
    pub button_icon_size: f64,
    pub button_icon_padding: f64,
    pub button_label_size: f64,
    pub button_label_padding: f64,
    pub button_gap_px: f64,
    pub button_border_location: BorderLoc,
    pub button_border_width: f64,
    pub button_group_bg: String,
    pub button_group_opacity: f64,
    pub button_group_rounding: Rounding,
    pub button_group_padding_px: f64,
    pub button_group_gap_px: f64,
    pub button_group_border_location: BorderLoc,
    pub button_group_border_width: f64,
    pub button_group_border_color: String,
    pub shadow_floating: bool,
    pub external_hints: ExternalStyleHints,
    pub layouts: Vec<BarLayout>,
    pub palette: Palette,
    pub font_family: String,
    pub theme_dna: ThemeDna,
    pub workspaces: WorkspacesCfg,
    pub dashboard_icon: String,
    pub dashboard_left: String,
    pub dashboard_right: String,
    pub dashboard_middle: String,
    pub dashboard_lock: String,
    pub dashboard_logout: String,
    pub dashboard_reboot: String,
    pub dashboard_poweroff: String,
    pub clock_format: String,
    pub clock_show_seconds: bool,
    pub clock_label_show: bool,
    pub clock_icon: String,
    pub window_title_max: usize,
    pub window_title_icon_show: bool,
    pub media_max: usize,
    pub cava_bars: usize,
    pub weather_location: String,
    pub weather_refresh_secs: u64,
    pub storage_mount: String,
    pub modules: BTreeMap<String, ModuleVisual>,
    pub custom_modules: BTreeMap<String, CustomModuleCfg>,
    pub osd: OsdCfg,
    pub notif: NotifCfg,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            scale: 0.94,
            styling_scale: 1.0,
            location: BarLocation::Top,
            exclusive: true,
            inset_edge_px: 4,
            inset_ends_px: 6,
            padding_px: 4.0,
            padding_ends_px: 8.0,
            module_gap_px: 6.0,
            bg_token: "bg-surface".to_string(),
            bg_opacity: 0.92,
            border_location: BorderLoc::All,
            border_width: 1.0,
            border_color: "border-subtle".to_string(),
            rounding: Rounding::Sm,
            button_variant: ButtonVariant::Basic,
            button_bg_opacity: 0.9,
            button_rounding: Rounding::Sm,
            button_icon_size: 1.0,
            button_icon_padding: 0.5,
            button_label_size: 0.95,
            button_label_padding: 0.7,
            button_gap_px: 6.0,
            button_border_location: BorderLoc::None,
            button_border_width: 0.0,
            button_group_bg: "bg-surface".to_string(),
            button_group_opacity: 0.94,
            button_group_rounding: Rounding::Sm,
            button_group_padding_px: 4.0,
            button_group_gap_px: 5.0,
            button_group_border_location: BorderLoc::All,
            button_group_border_width: 1.0,
            button_group_border_color: "border-subtle".to_string(),
            shadow_floating: false,
            external_hints: ExternalStyleHints::default(),
            layouts: vec![BarLayout {
                monitor: "*".to_string(),
                show: true,
                left: vec![
                    LayoutEntry::Module { id: "dashboard".into(), class: None },
                    LayoutEntry::Module { id: "hyprland-workspaces".into(), class: None },
                    LayoutEntry::Module { id: "window-title".into(), class: None },
                ],
                center: vec![],
                right: vec![
                    LayoutEntry::Module { id: "volume".into(), class: None },
                    LayoutEntry::Module { id: "custom-updates".into(), class: None },
                    LayoutEntry::Module { id: "systray".into(), class: None },
                    LayoutEntry::Module { id: "clock".into(), class: None },
                    LayoutEntry::Module { id: "notifications".into(), class: None },
                ],
            }],
            palette: Palette::default(),
            font_family: "JetBrainsMono Nerd Font".to_string(),
            theme_dna: ThemeDna::Default,
            workspaces: WorkspacesCfg::default(),
            dashboard_icon: "cm-beastie-symbolic".to_string(),
            dashboard_left: "bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'".to_string(),
            dashboard_right: "bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'".to_string(),
            dashboard_middle: "bash -c '$HOME/dotfiles/scripts/soberano-overview.sh'".to_string(),
            dashboard_lock: "bash -c '([ -x $HOME/dotfiles/scripts/soberano-lock-rs ] && (pidof soberano-lock-rs || $HOME/dotfiles/scripts/soberano-lock-rs)) || (command -v hyprlock && (pidof hyprlock || hyprlock)) || loginctl lock-session'".to_string(),
            dashboard_logout: "bash -c 'hyprctl dispatch \"hl.dsp.exit()\" 2>/dev/null || hyprctl dispatch exit 2>/dev/null || loginctl terminate-session \"${XDG_SESSION_ID:-}\"'".to_string(),
            dashboard_reboot: "systemctl reboot".to_string(),
            dashboard_poweroff: "systemctl poweroff".to_string(),
            clock_format: "%H:%M  •  %a %d %b".to_string(),
            clock_show_seconds: true,
            clock_label_show: true,
            clock_icon: "cm-mod-clock-symbolic".to_string(),
            window_title_max: 40,
            window_title_icon_show: true,
            media_max: 30,
            cava_bars: 12,
            weather_location: "Sao Paulo".to_string(),
            weather_refresh_secs: 1800,
            storage_mount: "/".to_string(),
            modules: BTreeMap::new(),
            custom_modules: BTreeMap::new(),
            osd: OsdCfg::default(),
            notif: NotifCfg::default(),
        }
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".cache"))
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"))
}

pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn wayle_config_path() -> PathBuf {
    let xdg = config_dir().join("wayle/config.toml");
    if xdg.is_file() {
        return xdg;
    }
    home_dir().join("dotfiles/config/wayle/config.toml")
}

pub fn parse_layout_entries(arr: &[toml::Value]) -> Vec<LayoutEntry> {
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            out.push(LayoutEntry::Module {
                id: s.to_string(),
                class: None,
            });
        } else if let Some(tbl) = item.as_table() {
            if let Some(m) = tbl.get("module").and_then(|v| v.as_str()) {
                let class = tbl
                    .get("class")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                out.push(LayoutEntry::Module {
                    id: m.to_string(),
                    class,
                });
            } else if let Some(mods) = tbl.get("modules").and_then(|v| v.as_array()) {
                let name = tbl
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("group")
                    .to_string();
                out.push(LayoutEntry::Group {
                    name,
                    modules: parse_layout_entries(mods),
                });
            }
        }
    }
    out
}

fn f64_val(tbl: &toml::value::Table, key: &str, default: f64) -> f64 {
    tbl.get(key)
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .unwrap_or(default)
}

fn str_val<'a>(tbl: &'a toml::value::Table, key: &str, default: &'a str) -> &'a str {
    tbl.get(key).and_then(|v| v.as_str()).unwrap_or(default)
}

fn bool_val(tbl: &toml::value::Table, key: &str, default: bool) -> bool {
    tbl.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn usize_val(tbl: &toml::value::Table, key: &str, default: usize) -> usize {
    tbl.get(key)
        .and_then(|v| v.as_integer())
        .and_then(|i| usize::try_from(i).ok())
        .unwrap_or(default)
}

fn parse_matugen_json(raw: &str, light_mode: bool, base: &mut Palette) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let mode_key = if light_mode { "light" } else { "dark" };

    // Handle Matugen v4 (`colors.<name>.<dark|light>.color`), v2 (`colors.<name>.<dark|light>`),
    // and flat (`colors.<dark|light>.<name>`) schemas seamlessly.
    let extract_rgba = |node: &serde_json::Value| -> Option<Rgba> {
        if let Some(s) = node.as_str() {
            return Rgba::from_hex(s);
        }
        if let Some(s) = node.get("color").and_then(|c| c.as_str()) {
            return Rgba::from_hex(s);
        }
        None
    };
    let get_color = |name: &str| -> Option<Rgba> {
        let colors = v.get("colors")?;
        if let Some(c) = colors.get(name).and_then(|n| n.get(mode_key)).and_then(extract_rgba) {
            return Some(c);
        }
        if let Some(c) = colors.get(name).and_then(|n| n.get("default")).and_then(extract_rgba) {
            return Some(c);
        }
        if let Some(c) = colors.get(mode_key).and_then(|m| m.get(name)).and_then(extract_rgba) {
            return Some(c);
        }
        None
    };

    if let Some(c) = get_color("background") {
        base.bg_base = c;
    }
    if let Some(c) = get_color("surface_container").or_else(|| get_color("surface")) {
        base.bg_surface = c;
    }
    if let Some(c) = get_color("surface_container_high").or_else(|| get_color("surface_variant")) {
        base.bg_elevated = c;
    }
    if let Some(c) = get_color("on_surface").or_else(|| get_color("on_background")) {
        base.fg_default = c;
    }
    if let Some(c) = get_color("on_surface_variant") {
        base.fg_muted = c;
    }
    if let Some(c) = get_color("primary") {
        base.accent = c;
        base.blue = c;
    }
    if let Some(c) = get_color("on_primary") {
        base.accent_fg = c;
    } else {
        base.accent_fg = if base.accent.luminance() > 0.45 {
            Rgba::from_hex("#101218").unwrap()
        } else {
            Rgba::from_hex("#f4f6fb").unwrap()
        };
    }
    if let Some(c) = get_color("error") {
        base.red = c;
    }
    if let Some(c) = get_color("tertiary") {
        base.yellow = c;
    }
    if let Some(c) = get_color("secondary") {
        base.green = c;
    }
}

fn parse_gtk_colors_css(raw: &str, base: &mut Palette) {
    for line in raw.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("@define-color ") else {
            continue;
        };
        let mut parts = rest.trim_end_matches(';').split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(hex) = parts.next() else { continue };
        let Some(c) = Rgba::from_hex(hex) else { continue };
        match name {
            "window_bg_color" | "theme_bg_color" => base.bg_base = c,
            "card_bg_color" | "view_bg_color" | "headerbar_bg_color" => base.bg_surface = c,
            "popover_bg_color" => base.bg_elevated = c,
            "window_fg_color" | "theme_fg_color" => base.fg_default = c,
            "accent_bg_color" | "accent_color" => base.accent = c,
            "accent_fg_color" => base.accent_fg = c,
            "error_color" => base.red = c,
            "warning_color" => base.yellow = c,
            "success_color" => base.green = c,
            _ => {}
        }
    }
}

fn detect_theme_dna(styles_dir: &Path) -> ThemeDna {
    let index_path = styles_dir.join("index.scss");
    if let Ok(raw) = fs::read_to_string(&index_path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("@import")
                .or_else(|| trimmed.strip_prefix("@use"))
            {
                let name = rest
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim_start_matches("./")
                    .trim_end_matches(".scss");
                if name == "theme_font" || name == "_theme_font" || name == "icons_depth" || name == "_icons_depth" {
                    continue;
                }
                let dna = ThemeDna::from_scss_partial(name);
                if dna != ThemeDna::Default {
                    return dna;
                }
            }
        }
    }
    ThemeDna::Default
}

fn parse_css_radius_values(val: &str) -> Option<[f64; 4]> {
    let nums: Vec<f64> = val
        .split_whitespace()
        .filter_map(|tok| {
            let t = tok.trim_end_matches(';').trim_end_matches("px");
            t.parse::<f64>().ok()
        })
        .collect();
    match nums.len() {
        1 => Some([nums[0], nums[0], nums[0], nums[0]]),
        2 => Some([nums[0], nums[1], nums[0], nums[1]]),
        3 => Some([nums[0], nums[1], nums[2], nums[1]]),
        n if n >= 4 => Some([nums[0], nums[1], nums[2], nums[3]]),
        _ => None,
    }
}

/// Extracts visual geometry & active-workspace cues from Store themes' `_external_theme.scss`.
pub fn parse_external_scss(raw: &str) -> ExternalStyleHints {
    let mut hints = ExternalStyleHints::default();
    let mut selector = String::new();
    let mut in_block = false;
    let mut body = String::new();

    for ch in raw.chars() {
        match ch {
            '{' => {
                in_block = true;
                body.clear();
            }
            '}' => {
                in_block = false;
                let sel = selector.trim().to_ascii_lowercase();
                let decls = body.to_ascii_lowercase();
                for stmt in decls.split(';') {
                    let Some((prop, val)) = stmt.split_once(':') else {
                        continue;
                    };
                    let prop = prop.trim();
                    let val = val.trim();
                    if prop == "border-radius" {
                        if let Some(r4) = parse_css_radius_values(val) {
                            if sel.contains(".workspace") {
                                hints.ws_radius = Some(r4[0]);
                            } else if sel.contains(".bar-group") {
                                hints.group_radius = Some(r4);
                            } else if sel.contains("button") {
                                hints.button_radius = Some(r4[0]);
                            } else if sel.contains(".bar") {
                                hints.bar_radius = Some(r4);
                            }
                        }
                    } else if sel.contains(".workspace.active")
                        || sel.contains(".workspaces button.active")
                    {
                        if (prop == "background" || prop == "background-color")
                            && val.contains("var(--accent)")
                            && !val.contains("color-mix")
                        {
                            hints.ws_active_solid = true;
                        }
                        if (prop == "box-shadow" && val.contains("-2px"))
                            || prop == "border-bottom"
                        {
                            hints.ws_active_underline = true;
                        }
                    } else if (sel.contains(".workspaces button") || sel.contains(".workspace"))
                        && !sel.contains("active")
                        && prop == "border"
                        && !val.contains("none")
                    {
                        hints.ws_item_border = true;
                    } else if sel.contains(".bar")
                        && !sel.contains("button")
                        && !sel.contains(".workspace")
                        && !sel.contains(".module")
                        && !sel.contains(".clock")
                    {
                        let is_group_sel = sel.contains(".bar-group")
                            || sel.split_whitespace().count() >= 2;
                        if is_group_sel {
                            if prop == "border-top" && val.contains("accent") {
                                hints.group_top_accent = true;
                            }
                            if prop == "border-bottom" && val.contains("accent") {
                                hints.group_bottom_accent = true;
                            }
                        } else {
                            if prop == "border-top" && val.contains("accent") {
                                hints.bar_top_accent = true;
                            }
                            if prop == "border-top" && val.contains("fg-default") {
                                hints.bar_top_fg = true;
                            }
                            if prop == "border-bottom" && val.contains("accent") {
                                hints.bar_bottom_accent = true;
                            }
                            if prop == "border-right" && val.contains("accent") {
                                hints.bar_right_accent = true;
                            }
                        }
                    }
                }
                selector.clear();
            }
            _ => {
                if in_block {
                    body.push(ch);
                } else {
                    selector.push(ch);
                }
            }
        }
    }
    hints
}

fn detect_font_family(styles_dir: &Path) -> String {
    let font_path = styles_dir.join("_theme_font.scss");
    if let Ok(raw) = fs::read_to_string(&font_path) {
        for line in raw.lines() {
            if let Some(idx) = line.find("font-family:") {
                let rhs = line[idx + "font-family:".len()..].trim();
                let first = rhs
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_end_matches("!important")
                    .trim_end_matches(';')
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if !first.is_empty() && !first.starts_with("var(") {
                    return first.to_string();
                }
            }
        }
    }
    "JetBrainsMono Nerd Font".to_string()
}

pub fn parse_config_str(raw_toml: &str) -> BarConfig {
    let mut cfg = BarConfig::default();
    let Ok(root) = raw_toml.parse::<toml::Value>() else {
        return cfg;
    };

    if let Some(bar) = root.get("bar").and_then(|v| v.as_table()) {
        cfg.scale = f64_val(bar, "scale", 0.94).clamp(0.70, 1.40);
        cfg.location = BarLocation::parse(str_val(bar, "location", "top"));
        cfg.exclusive = bool_val(bar, "exclusive", true);
        // Wayle uses rem-like float units (~12px per 1.0)
        cfg.inset_edge_px = (f64_val(bar, "inset-edge", 0.3) * 14.0).round() as i32;
        cfg.inset_ends_px = (f64_val(bar, "inset-ends", 0.45) * 14.0).round() as i32;
        cfg.padding_px = (f64_val(bar, "padding", 0.22) * 14.0).clamp(2.0, 14.0);
        cfg.padding_ends_px = (f64_val(bar, "padding-ends", 0.4) * 16.0).clamp(3.0, 20.0);
        cfg.module_gap_px = (f64_val(bar, "module-gap", 0.35) * 16.0).clamp(3.0, 18.0);
        cfg.bg_token = str_val(bar, "bg", "bg-surface").to_string();
        cfg.bg_opacity = (f64_val(bar, "background-opacity", 92.0) / 100.0).clamp(0.0, 1.0);
        cfg.border_location = BorderLoc::parse(str_val(bar, "border-location", "none"));
        cfg.border_width = f64_val(bar, "border-width", 0.0).clamp(0.0, 4.0);
        cfg.border_color = str_val(bar, "border-color", "border-accent").to_string();
        cfg.rounding = Rounding::parse(str_val(bar, "rounding", "sm"));
        cfg.button_variant = ButtonVariant::parse(str_val(bar, "button-variant", "basic"));
        cfg.button_bg_opacity = (f64_val(bar, "button-bg-opacity", 90.0) / 100.0).clamp(0.0, 1.0);
        cfg.button_rounding = Rounding::parse(str_val(bar, "button-rounding", "sm"));
        cfg.button_icon_size = f64_val(bar, "button-icon-size", 1.0).clamp(0.70, 1.45);
        cfg.button_icon_padding = f64_val(bar, "button-icon-padding", 0.5).clamp(0.15, 1.4);
        cfg.button_label_size = f64_val(bar, "button-label-size", 0.95).clamp(0.70, 1.35);
        cfg.button_label_padding = f64_val(bar, "button-label-padding", 0.7).clamp(0.20, 1.5);
        cfg.button_gap_px = (f64_val(bar, "button-gap", 0.75) * 8.0).clamp(3.0, 14.0);
        cfg.button_border_location =
            BorderLoc::parse(str_val(bar, "button-border-location", "none"));
        cfg.button_border_width = f64_val(bar, "button-border-width", 0.0).clamp(0.0, 3.0);
        cfg.button_group_bg = str_val(bar, "button-group-background", "bg-surface").to_string();
        cfg.button_group_opacity =
            (f64_val(bar, "button-group-opacity", 94.0) / 100.0).clamp(0.0, 1.0);
        cfg.button_group_rounding = Rounding::parse(str_val(bar, "button-group-rounding", "sm"));
        cfg.button_group_padding_px =
            (f64_val(bar, "button-group-padding", 0.22) * 16.0).clamp(2.0, 12.0);
        cfg.button_group_gap_px =
            (f64_val(bar, "button-group-module-gap", 0.3) * 16.0).clamp(2.0, 14.0);
        cfg.button_group_border_location =
            BorderLoc::parse(str_val(bar, "button-group-border-location", "all"));
        cfg.button_group_border_width =
            f64_val(bar, "button-group-border-width", 1.0).clamp(0.0, 3.0);
        cfg.button_group_border_color =
            str_val(bar, "button-group-border-color", "border-subtle").to_string();
        cfg.shadow_floating = str_val(bar, "shadow", "none") == "floating";

        if let Some(arr) = bar.get("layout").and_then(|v| v.as_array()) {
            let mut layouts = Vec::new();
            for item in arr {
                let Some(lt) = item.as_table() else { continue };
                let monitor = str_val(lt, "monitor", "*").to_string();
                let show = bool_val(lt, "show", true);
                let left = lt
                    .get("left")
                    .and_then(|v| v.as_array())
                    .map(|a| parse_layout_entries(a))
                    .unwrap_or_default();
                let center = lt
                    .get("center")
                    .and_then(|v| v.as_array())
                    .map(|a| parse_layout_entries(a))
                    .unwrap_or_default();
                let right = lt
                    .get("right")
                    .and_then(|v| v.as_array())
                    .map(|a| parse_layout_entries(a))
                    .unwrap_or_default();
                layouts.push(BarLayout {
                    monitor,
                    show,
                    left,
                    center,
                    right,
                });
            }
            if !layouts.is_empty() {
                cfg.layouts = layouts;
            }
        }
    }

    if let Some(st) = root.get("styling").and_then(|v| v.as_table()) {
        cfg.styling_scale = f64_val(st, "scale", 1.0).clamp(0.80, 1.35);
        cfg.palette.light_mode = bool_val(st, "matugen-light", false);
        if let Some(pal) = st.get("palette").and_then(|v| v.as_table()) {
            if let Some(c) = Rgba::from_hex(str_val(pal, "bg", "")) {
                cfg.palette.bg_base = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "surface", "")) {
                cfg.palette.bg_surface = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "elevated", "")) {
                cfg.palette.bg_elevated = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "fg", "")) {
                cfg.palette.fg_default = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "fg-muted", "")) {
                cfg.palette.fg_muted = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "primary", "")) {
                cfg.palette.accent = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "red", "")) {
                cfg.palette.red = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "yellow", "")) {
                cfg.palette.yellow = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "green", "")) {
                cfg.palette.green = c;
            }
            if let Some(c) = Rgba::from_hex(str_val(pal, "blue", "")) {
                cfg.palette.blue = c;
            }
        }
    }

    if let Some(osd) = root.get("osd").and_then(|v| v.as_table()) {
        cfg.osd.enabled = bool_val(osd, "enabled", true);
        cfg.osd.position = str_val(osd, "position", "bottom").to_string();
        cfg.osd.duration_ms = osd
            .get("duration")
            .and_then(|v| v.as_integer())
            .map(|i| i.clamp(400, 10000) as u64)
            .unwrap_or(2000);
        cfg.osd.margin = f64_val(osd, "margin", 120.0).clamp(16.0, 300.0);
        cfg.osd.border = bool_val(osd, "border", true);
    }

    if let Some(mods) = root.get("modules").and_then(|v| v.as_table()) {
        if let Some(d) = mods.get("dashboard").and_then(|v| v.as_table()) {
            cfg.dashboard_icon = str_val(d, "icon-override", "cm-beastie-symbolic").to_string();
            let lc = str_val(d, "left-click", "");
            if !lc.is_empty() {
                cfg.dashboard_left = lc.to_string();
            }
            let rc = str_val(d, "right-click", "");
            if !rc.is_empty() {
                cfg.dashboard_right = rc.to_string();
            }
            let mc = str_val(d, "middle-click", "");
            if !mc.is_empty() {
                cfg.dashboard_middle = mc.to_string();
            }
            let lk = str_val(d, "dropdown-lock-command", "");
            if !lk.is_empty() {
                cfg.dashboard_lock = lk.to_string();
            }
            let lo = str_val(d, "dropdown-logout-command", "");
            if !lo.is_empty() {
                cfg.dashboard_logout = lo.to_string();
            }
            let rb = str_val(d, "dropdown-reboot-command", "");
            if !rb.is_empty() {
                cfg.dashboard_reboot = rb.to_string();
            }
            let pw = str_val(d, "dropdown-poweroff-command", "");
            if !pw.is_empty() {
                cfg.dashboard_poweroff = pw.to_string();
            }
        }

        if let Some(ws) = mods.get("hyprland-workspaces").and_then(|v| v.as_table()) {
            cfg.workspaces.min_count = ws
                .get("min-workspace-count")
                .and_then(|v| v.as_integer())
                .map(|i| i.clamp(1, 15) as i32)
                .unwrap_or(9);
            cfg.workspaces.monitor_specific = bool_val(ws, "monitor-specific", false);
            cfg.workspaces.show_special = bool_val(ws, "show-special", false);
            cfg.workspaces.display_mode = str_val(ws, "display-mode", "label").to_string();
            cfg.workspaces.active_indicator =
                str_val(ws, "active-indicator", "background").to_string();
            if let Some(wm) = ws.get("workspace-map").and_then(|v| v.as_table()) {
                for (k, val) in wm {
                    if let Ok(id) = k.parse::<i32>() {
                        if let Some(lbl) = val.get("label").and_then(|v| v.as_str()) {
                            cfg.workspaces.workspace_map.insert(id, lbl.to_string());
                        } else if let Some(lbl) = val.as_str() {
                            cfg.workspaces.workspace_map.insert(id, lbl.to_string());
                        }
                    }
                }
            }
        }

        if let Some(wt) = mods.get("window-title").and_then(|v| v.as_table()) {
            cfg.window_title_max = usize_val(wt, "label-max-length", 40).clamp(8, 120);
            cfg.window_title_icon_show = bool_val(wt, "icon-show", true);
        }

        if let Some(cl) = mods.get("clock").and_then(|v| v.as_table()) {
            cfg.clock_format = str_val(cl, "format", "%H:%M  •  %a %d %b").to_string();
            cfg.clock_show_seconds = bool_val(cl, "dropdown-show-seconds", true);
            cfg.clock_label_show = bool_val(cl, "label-show", true);
            cfg.clock_icon = str_val(cl, "icon-name", "cm-mod-clock-symbolic").to_string();
        }

        if let Some(me) = mods.get("media").and_then(|v| v.as_table()) {
            cfg.media_max = usize_val(me, "label-max-length", 30).clamp(10, 80);
        }

        if let Some(cv) = mods.get("cava").and_then(|v| v.as_table()) {
            cfg.cava_bars = usize_val(cv, "bars", 12).clamp(4, 24);
        }

        if let Some(we) = mods.get("weather").and_then(|v| v.as_table()) {
            cfg.weather_location = str_val(we, "location", "Sao Paulo").to_string();
            cfg.weather_refresh_secs = we
                .get("refresh-interval-seconds")
                .and_then(|v| v.as_integer())
                .map(|i| i.clamp(300, 7200) as u64)
                .unwrap_or(1800);
        }

        if let Some(st) = mods.get("storage").and_then(|v| v.as_table()) {
            cfg.storage_mount = str_val(st, "mount-point", "/").to_string();
        }

        if let Some(nf) = mods.get("notifications").and_then(|v| v.as_table()) {
            cfg.notif.icon_name = str_val(nf, "icon-name", "cm-mod-bell-symbolic").to_string();
            cfg.notif.icon_unread =
                str_val(nf, "icon-unread", "cm-mod-bell-unread-symbolic").to_string();
            cfg.notif.icon_dnd = str_val(nf, "icon-dnd", "cm-mod-bell-dnd-symbolic").to_string();
            cfg.notif.popup_position = str_val(nf, "popup-position", "top-right").to_string();
            cfg.notif.popup_duration_ms = nf
                .get("popup-duration")
                .and_then(|v| v.as_integer())
                .map(|i| i.clamp(1000, 15000) as u64)
                .unwrap_or(4500);
            cfg.notif.label_show = bool_val(nf, "label-show", true);
        }

        for name in [
            "cpu",
            "ram",
            "storage",
            "weather",
            "volume",
            "microphone",
            "network",
            "netstat",
            "media",
            "clock",
            "notifications",
            "battery",
        ] {
            if let Some(mt) = mods.get(name).and_then(|v| v.as_table()) {
                let mut mv = ModuleVisual::default();
                mv.icon_name = str_val(mt, "icon-name", "").to_string();
                mv.icon_show = bool_val(mt, "icon-show", true);
                mv.label_show = bool_val(mt, "label-show", name != "microphone");
                mv.format = str_val(mt, "format", "").to_string();
                mv.label_max_length = usize_val(mt, "label-max-length", 32).clamp(4, 120);
                mv.poll_interval_ms = mt
                    .get("poll-interval-ms")
                    .and_then(|v| v.as_integer())
                    .map(|i| i.clamp(500, 120_000) as u64)
                    .unwrap_or(3000);
                mv.left_click = str_val(mt, "left-click", "").to_string();
                mv.right_click = str_val(mt, "right-click", "").to_string();
                mv.middle_click = str_val(mt, "middle-click", "").to_string();
                mv.icon_color = str_val(mt, "icon-color", "auto").to_string();
                mv.icon_bg_color = str_val(mt, "icon-bg-color", "accent").to_string();
                mv.label_color = str_val(mt, "label-color", "accent").to_string();
                cfg.modules.insert(name.to_string(), mv);
            }
        }

        if let Some(customs) = mods.get("custom").and_then(|v| v.as_array()) {
            for cval in customs {
                let Some(ct) = cval.as_table() else { continue };
                let id = str_val(ct, "id", "").to_string();
                if id.is_empty() {
                    continue;
                }
                let cm = CustomModuleCfg {
                    id: id.clone(),
                    command: str_val(ct, "command", "").to_string(),
                    mode: str_val(ct, "mode", "poll").to_string(),
                    interval_ms: ct
                        .get("interval-ms")
                        .and_then(|v| v.as_integer())
                        .map(|i| i.clamp(1000, 3_600_000) as u64)
                        .unwrap_or(60_000),
                    format: str_val(ct, "format", "{{ text }}").to_string(),
                    icon_name: str_val(ct, "icon-name", "").to_string(),
                    icon_color: str_val(ct, "icon-color", "auto").to_string(),
                    icon_bg_color: str_val(ct, "icon-bg-color", "accent").to_string(),
                    label_color: str_val(ct, "label-color", "accent").to_string(),
                    label_max_length: usize_val(ct, "label-max-length", 36).clamp(4, 120),
                    hide_if_empty: bool_val(ct, "hide-if-empty", false),
                    left_click: str_val(ct, "left-click", "").to_string(),
                    right_click: str_val(ct, "right-click", "").to_string(),
                    middle_click: str_val(ct, "middle-click", "").to_string(),
                };
                cfg.custom_modules.insert(format!("custom-{id}"), cm);
            }
        }
    }

    cfg
}

pub fn load_live_config() -> BarConfig {
    let path = wayle_config_path();
    let raw = fs::read_to_string(&path).unwrap_or_default();
    let mut cfg = parse_config_str(&raw);

    let styles_dir = path
        .parent()
        .map(|p| p.join("styles"))
        .unwrap_or_else(|| config_dir().join("wayle/styles"));
    cfg.theme_dna = detect_theme_dna(&styles_dir);
    cfg.font_family = detect_font_family(&styles_dir);
    if cfg.theme_dna == ThemeDna::External {
        if let Ok(ext_raw) = fs::read_to_string(styles_dir.join("_external_theme.scss")) {
            let low = ext_raw.to_ascii_lowercase();
            if low.contains("soberano_dna: atrium")
                || low.contains("soberano-dna: atrium")
                || low.contains("soberano_dna:atrium")
            {
                cfg.theme_dna = ThemeDna::Atrium;
            } else {
                cfg.external_hints = parse_external_scss(&ext_raw);
            }
        }
    }

    // Live Matugen palette takes precedence over static [styling.palette]
    let matugen_path = cache_dir().join("wayle/matugen-colors.json");
    if let Ok(mraw) = fs::read_to_string(&matugen_path) {
        parse_matugen_json(&mraw, cfg.palette.light_mode, &mut cfg.palette);
    } else if let Ok(css) = fs::read_to_string(config_dir().join("gtk-4.0/colors.css")) {
        parse_gtk_colors_css(&css, &mut cfg.palette);
    }

    cfg
}

impl BarConfig {
    pub fn layout_for_monitor(&self, output_name: &str) -> Option<&BarLayout> {
        if let Some(exact) = self
            .layouts
            .iter()
            .find(|l| l.monitor == output_name && l.show)
        {
            return Some(exact);
        }
        self.layouts.iter().find(|l| l.monitor == "*" && l.show)
    }

    /// Bar thickness in logical pixels (height for top/bottom, width for left/right).
    /// Calibrated to match Wayle GTK4 visual proportions across all 48 themes & 26 presets.
    pub fn bar_thickness(&self) -> u32 {
        let eff_scale = (self.scale * self.styling_scale).clamp(0.75, 1.35);
        let base = if self.location.is_vertical() {
            44.0 * eff_scale
        } else if self.theme_dna == ThemeDna::Atrium {
            // 61 × 0.88 ≈ 54 px islands, matching the Atrium concept board.
            61.0 * eff_scale
        } else {
            50.0 * eff_scale
        };
        let extra = match self.theme_dna {
            ThemeDna::Blueprint => 8.0,
            ThemeDna::Macos => 8.0,
            ThemeDna::Velvet | ThemeDna::Frost | ThemeDna::Biolum | ThemeDna::Baphomet => 5.0,
            ThemeDna::Sakura | ThemeDna::Chronos | ThemeDna::Archipelago | ThemeDna::Portal => 4.0,
            _ => 0.0,
        };
        (base + extra).round().clamp(40.0, 68.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_wayle_bar_and_groups() {
        let sample = r#"
[bar]
scale = 0.96
location = "bottom"
inset-edge = 0.45
bg = "transparent"
background-opacity = 0
rounding = "full"
button-variant = "block-prefix"

[[bar.layout]]
monitor = "*"
show = true
left = ["dashboard", { module = "window-title", class = "bp-title" }]
center = [{ name = "dock-capsule", modules = ["hyprland-workspaces", "clock"] }]
right = ["systray", "notifications"]

[modules.hyprland-workspaces]
min-workspace-count = 9
workspace-map = { 1 = { label = "I" }, 2 = { label = "II" } }

[[modules.custom]]
id = "updates"
command = "echo 3"
mode = "poll"
interval-ms = 60000
"#;
        let cfg = parse_config_str(sample);
        assert_eq!(cfg.location, BarLocation::Bottom);
        assert_eq!(cfg.rounding, Rounding::Full);
        assert_eq!(cfg.button_variant, ButtonVariant::BlockPrefix);
        assert_eq!(cfg.workspaces.workspace_map.get(&1).map(|s| s.as_str()), Some("I"));
        assert!(cfg.custom_modules.contains_key("custom-updates"));
        let lay = cfg.layout_for_monitor("DP-2").unwrap();
        assert_eq!(lay.left.len(), 2);
        assert_eq!(lay.center.len(), 1);
        assert_eq!(lay.right.len(), 2);
        assert!(cfg.bar_thickness() >= 38);
    }

    #[test]
    fn parses_matugen_v2_palette() {
        let json = r##"{
            "colors": {
                "background": { "dark": { "color": "#101216" }, "light": { "color": "#f7f8fa" } },
                "surface_container": { "dark": { "color": "#1b1f27" }, "light": { "color": "#ebeef5" } },
                "primary": { "dark": { "color": "#65ff40" }, "light": { "color": "#166b00" } },
                "on_primary": { "dark": { "color": "#051900" }, "light": { "color": "#ffffff" } },
                "on_surface": { "dark": { "color": "#e4e7ef" }, "light": { "color": "#14161a" } }
            }
        }"##;
        let mut pal = Palette::default();
        parse_matugen_json(json, false, &mut pal);
        assert_eq!(pal.accent.to_hex(), "#65ff40");
        assert_eq!(pal.bg_base.to_hex(), "#101216");
        assert_eq!(pal.bg_surface.to_hex(), "#1b1f27");
    }

    #[test]
    fn parses_external_store_scss_hints() {
        let css = r#"
.bar.bottom {
    border-top: 1px solid var(--accent);
    border-radius: 14px;
}
.bar.bottom .bar-group {
    border-radius: 22px 12px 22px 12px;
}
.bar.bottom .workspace {
    border-radius: 999px;
}
.bar.bottom .workspace.active {
    background: var(--accent);
    color: var(--fg-on-accent);
}
"#;
        let h = parse_external_scss(css);
        assert_eq!(h.bar_radius, Some([14.0, 14.0, 14.0, 14.0]));
        assert_eq!(h.group_radius, Some([22.0, 12.0, 22.0, 12.0]));
        assert_eq!(h.ws_radius, Some(999.0));
        assert!(h.ws_active_solid);
        assert!(h.bar_top_accent);
    }

    #[test]
    fn atrium_dna_thickness_and_session_commands() {
        assert_eq!(ThemeDna::from_scss_partial("atrium"), ThemeDna::Atrium);
        assert_eq!(ThemeDna::from_scss_partial("_atrium"), ThemeDna::Atrium);
        let mut cfg = parse_config_str(
            r#"
[bar]
scale = 0.88
location = "top"
[modules.dashboard]
dropdown-lock-command = "lock-cmd"
dropdown-logout-command = "logout-cmd"
dropdown-reboot-command = "reboot-cmd"
dropdown-poweroff-command = "poweroff-cmd"
"#,
        );
        cfg.theme_dna = ThemeDna::Atrium;
        assert_eq!(cfg.bar_thickness(), 54);
        assert_eq!(cfg.dashboard_lock, "lock-cmd");
        assert_eq!(cfg.dashboard_logout, "logout-cmd");
        assert_eq!(cfg.dashboard_reboot, "reboot-cmd");
        assert_eq!(cfg.dashboard_poweroff, "poweroff-cmd");
    }
}
