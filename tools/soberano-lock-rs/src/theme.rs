//! Theme schema, Soberano/Matugen token resolution and TOML config loading.
//!
//! Layering: built-in/material preset < `<external-theme-dir>/lock.toml` <
//! `~/.config/soberano-lock/config.toml`. Every key is optional.

use crate::audio;
use crate::presets;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const CONFIG_REL: &str = "soberano-lock/config.toml";

// ---------------------------------------------------------------------------
// Raw TOML schema
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub profile: ProfileCfg,
    pub layout: LayoutCfg,
    pub background: BackgroundCfg,
    pub palette: PaletteCfg,
    pub typography: TypographyCfg,
    pub clock: ClockCfg,
    pub date: DateCfg,
    pub user: UserCfg,
    pub password: PasswordCfg,
    pub status: StatusCfg,
    pub hint: HintCfg,
    pub auth: AuthCfg,
    pub motion: MotionCfg,
    pub audio: AudioCfg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LayoutCfg {
    /// Structural layout architecture (e.g. "classic", "cyber-hud", "swiss-sidebar", "biolum-dome").
    pub style: String,
    /// Fullscreen procedural background treatment ("clean", "frost", "scanlines", "grid", "hatch", "washi", "aurora", "vignette").
    pub material: String,
    /// Input box treatment ("solid", "glass", "chamfer", "underline", "engraved", "scanline").
    pub input_style: String,
    /// Optional small architectural badge rendered by layout chrome (empty hides it).
    pub badge: String,
    /// Horizontal alignment for clock & date ("left" | "center" | "right").
    pub clock_align: String,
    /// Horizontal alignment for user & status ("left" | "center" | "right").
    pub auth_align: String,
    /// Procedural background material intensity (0.0..=1.0).
    pub material_strength: f32,
    /// Edge vignette intensity (0.0..=1.0).
    pub vignette: f32,
    /// Ambient glow intensity behind layout chrome (0.0..=1.0).
    pub glow: f32,
}
impl Default for LayoutCfg {
    fn default() -> Self {
        Self {
            style: "classic".into(),
            material: "clean".into(),
            input_style: "solid".into(),
            badge: String::new(),
            clock_align: "center".into(),
            auth_align: "center".into(),
            material_strength: 0.0,
            vignette: 0.25,
            glow: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProfileCfg {
    /// "auto" follows the active Soberano theme; or `"15"` / builtin slug / external slug.
    pub theme: String,
}
impl Default for ProfileCfg {
    fn default() -> Self {
        Self { theme: "auto".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BackgroundCfg {
    /// "auto" = active Wallpaper Engine or static wallpaper; "none" = solid color; or a path (`~/...` allowed).
    pub source: String,
    /// auto | image | video | color
    pub mode: String,
    /// cover | stretch
    pub fit: String,
    /// Gaussian blur radius in logical px (0 disables the 25-tap kernel).
    pub blur: f32,
    /// 0..=1 blend toward the overlay token (palette.overlay).
    pub dim: f32,
    /// 0..=1 luminance desaturation.
    pub grayscale: f32,
    /// 0..=1 color wash toward the overlay token.
    pub tint: f32,
}
impl Default for BackgroundCfg {
    fn default() -> Self {
        Self {
            source: "auto".into(),
            mode: "auto".into(),
            fit: "cover".into(),
            blur: 0.0,
            dim: 0.35,
            grayscale: 0.0,
            tint: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaletteCfg {
    /// Semantic slot -> Matugen token (`on_surface`), optional alpha (`token@0.7`), or `#rrggbb[aa]`.
    pub canvas: String,
    pub clock: String,
    pub date: String,
    pub user: String,
    pub card_bg: String,
    pub card_border: String,
    pub field_bg: String,
    pub field_border: String,
    pub field_border_focus: String,
    pub input: String,
    pub placeholder: String,
    pub accent: String,
    pub secondary: String,
    pub glow: String,
    pub error: String,
    pub warning: String,
    pub hint: String,
    pub overlay: String,
}
impl Default for PaletteCfg {
    fn default() -> Self {
        Self {
            canvas: "surface_dim".into(),
            clock: "on_surface".into(),
            date: "primary".into(),
            user: "on_surface_variant".into(),
            card_bg: "surface_container@0.76".into(),
            card_border: "primary@0.42".into(),
            field_bg: "surface_container@0.72".into(),
            field_border: "primary@0.45".into(),
            field_border_focus: "primary".into(),
            input: "on_surface".into(),
            placeholder: "on_surface_variant@0.68".into(),
            accent: "primary".into(),
            secondary: "tertiary".into(),
            glow: "primary@0.28".into(),
            error: "error".into(),
            warning: "tertiary".into(),
            hint: "on_surface_variant@0.60".into(),
            overlay: "surface".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypographyCfg {
    /// "auto" = active Soberano theme font (font_preset / soberano_active_font.txt).
    pub font: String,
    pub clock_font: String,
    pub clock_weight: u16,
    pub ui_weight: u16,
    /// Tracking in em (cosmic-text LetterSpacing).
    pub clock_tracking: f32,
    pub date_tracking: f32,
    pub user_tracking: f32,
}
impl Default for TypographyCfg {
    fn default() -> Self {
        Self {
            font: "auto".into(),
            clock_font: "auto".into(),
            clock_weight: 700,
            ui_weight: 500,
            clock_tracking: -0.02,
            date_tracking: 0.18,
            user_tracking: 0.24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClockCfg {
    pub x: f32,
    pub y: f32,
    /// Font size in px at the 1080p logical reference (scaled with output height).
    pub size: f32,
    pub format: String,
}
impl Default for ClockCfg {
    fn default() -> Self {
        Self { x: 0.5, y: 0.27, size: 170.0, format: "%H:%M".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DateCfg {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub format: String,
    pub uppercase: bool,
    pub locale: String,
}
impl Default for DateCfg {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.385,
            size: 24.0,
            format: "%A, %d de %B".into(),
            uppercase: true,
            locale: "pt_BR".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UserCfg {
    pub show: bool,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}
impl Default for UserCfg {
    fn default() -> Self {
        Self { show: true, x: 0.5, y: 0.585, size: 15.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PasswordCfg {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// 999 or >= height/2 renders a full pill.
    pub radius: f32,
    pub input_size: f32,
    pub mask: String,
    pub show_mask: bool,
    pub border_width: f32,
    pub placeholder: String,
}
impl Default for PasswordCfg {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.66,
            width: 360.0,
            height: 58.0,
            radius: 999.0,
            input_size: 28.0,
            mask: "•".into(),
            show_mask: true,
            border_width: 1.5,
            placeholder: "Digite sua senha".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StatusCfg {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}
impl Default for StatusCfg {
    fn default() -> Self {
        Self { x: 0.5, y: 0.745, size: 15.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HintCfg {
    pub show: bool,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub text: String,
}
impl Default for HintCfg {
    fn default() -> Self {
        Self {
            show: true,
            x: 0.5,
            y: 0.955,
            size: 13.0,
            text: "Enter para desbloquear  ·  Esc para limpar".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthCfg {
    /// PAM service name in /etc/pam.d/<service>.
    pub service: String,
    /// 0 disables lockout; otherwise after N consecutive failures, submissions pause.
    pub lockout_after: u32,
    pub lockout_ms: u64,
    pub max_length: usize,
}
impl Default for AuthCfg {
    fn default() -> Self {
        Self {
            service: "vlock".into(),
            lockout_after: 0,
            lockout_ms: 5000,
            max_length: 256,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MotionCfg {
    pub shake: bool,
    /// Horizontal shake amplitude in logical px at the 1080p reference.
    pub shake_amp: f32,
    pub shake_ms: u64,
    /// Enables per-theme GPU ambient animation (rotating rings, radar sweep,
    /// floating petals/bubbles, aurora drift, CRT scanline sweep).
    pub ambient: bool,
    /// Smooth windup entrance duration in ms (0 disables entrance transition).
    pub entrance_ms: u64,
    /// Ambient GPU animation frame rate cap (1..=60).
    pub fps: u32,
}
impl Default for MotionCfg {
    fn default() -> Self {
        Self {
            shake: true,
            shake_amp: 12.0,
            shake_ms: 420,
            ambient: true,
            entrance_ms: 520,
            fps: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioCfg {
    /// Plays the lockscreen theme's own DSP `.opus` sounds on lock, key, error, and unlock.
    pub enabled: bool,
    /// Plays the theme's distinct tactile keystroke DSP sound (`key.opus`) while typing.
    pub key_sound: bool,
    /// Output volume (0.0..=1.0).
    pub volume: f32,
}
impl Default for AudioCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            key_sound: true,
            volume: 0.72,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        let l = &self.layout;
        if !presets::VALID_LAYOUT_STYLES.contains(&l.style.as_str()) {
            return Err(format!("layout.style inválido: '{}'", l.style));
        }
        if !presets::VALID_MATERIALS.contains(&l.material.as_str()) {
            return Err(format!("layout.material inválido: '{}'", l.material));
        }
        if !presets::VALID_INPUT_STYLES.contains(&l.input_style.as_str()) {
            return Err(format!("layout.input_style inválido: '{}'", l.input_style));
        }
        if !matches!(l.clock_align.as_str(), "left" | "center" | "right") {
            return Err(format!("layout.clock_align inválido: '{}'", l.clock_align));
        }
        if !matches!(l.auth_align.as_str(), "left" | "center" | "right") {
            return Err(format!("layout.auth_align inválido: '{}'", l.auth_align));
        }
        if !(0.0..=1.0).contains(&l.material_strength)
            || !(0.0..=1.0).contains(&l.vignette)
            || !(0.0..=1.0).contains(&l.glow)
        {
            return Err("layout.material_strength/vignette/glow devem estar entre 0.0 e 1.0".into());
        }
        let b = &self.background;
        if !(0.0..=64.0).contains(&b.blur) {
            return Err("background.blur deve estar entre 0 e 64".into());
        }
        if !(0.0..=1.0).contains(&b.dim)
            || !(0.0..=1.0).contains(&b.grayscale)
            || !(0.0..=1.0).contains(&b.tint)
        {
            return Err("background.dim/grayscale/tint devem estar entre 0.0 e 1.0".into());
        }
        if !matches!(b.mode.as_str(), "auto" | "image" | "video" | "color") {
            return Err(format!("background.mode inválido: '{}'", b.mode));
        }
        if !matches!(b.fit.as_str(), "cover" | "stretch") {
            return Err(format!("background.fit inválido: '{}' (use cover|stretch)", b.fit));
        }
        let t = &self.typography;
        if !(1..=1000).contains(&t.clock_weight) || !(1..=1000).contains(&t.ui_weight) {
            return Err("typography.*_weight deve estar entre 1 e 1000".into());
        }
        for (name, x, y) in [
            ("clock", self.clock.x, self.clock.y),
            ("date", self.date.x, self.date.y),
            ("user", self.user.x, self.user.y),
            ("password", self.password.x, self.password.y),
            ("status", self.status.x, self.status.y),
            ("hint", self.hint.x, self.hint.y),
        ] {
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return Err(format!("posição {name}.x/y deve estar entre 0.0 e 1.0"));
            }
            if !x.is_finite() || !y.is_finite() {
                return Err(format!("posição {name}.x/y inválida"));
            }
        }
        if self.clock.size <= 0.0 || self.date.size <= 0.0 {
            return Err("clock.size e date.size devem ser > 0".into());
        }
        if self.clock.format.is_empty() || self.date.format.is_empty() {
            return Err("clock.format e date.format não podem ser vazios".into());
        }
        let pw = &self.password;
        if pw.width < 80.0 || pw.height < 24.0 || pw.input_size <= 0.0 || pw.radius < 0.0 {
            return Err("password: width>=80, height>=24, input_size>0, radius>=0".into());
        }
        if pw.mask.is_empty() {
            return Err("password.mask não pode ser vazio".into());
        }
        if !self.auth.service.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
            return Err("auth.service inválido".into());
        }
        if self.auth.service.is_empty() {
            return Err("auth.service vazio".into());
        }
        if self.auth.max_length == 0 || self.auth.max_length > 1024 {
            return Err("auth.max_length deve estar entre 1 e 1024".into());
        }
        if self.motion.shake_amp < 0.0 || !self.motion.shake_amp.is_finite() {
            return Err("motion.shake_amp inválido".into());
        }
        if self.motion.shake_ms > 5000 {
            return Err("motion.shake_ms deve ser <= 5000".into());
        }
        if self.motion.entrance_ms > 2500 {
            return Err("motion.entrance_ms deve ser <= 2500".into());
        }
        if !(1..=60).contains(&self.motion.fps) {
            return Err("motion.fps deve estar entre 1 e 60".into());
        }
        if !(0.0..=1.0).contains(&self.audio.volume) || !self.audio.volume.is_finite() {
            return Err("audio.volume deve estar entre 0.0 e 1.0".into());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Color
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

impl Color {
    /// Linear-space RGBA for wgpu shaders targeting an sRGB surface.
    pub fn to_linear(self) -> [f32; 4] {
        [
            srgb_to_linear(self.0[0]),
            srgb_to_linear(self.0[1]),
            srgb_to_linear(self.0[2]),
            self.0[3] as f32 / 255.0,
        ]
    }

    pub fn to_glyphon(self) -> glyphon::Color {
        glyphon::Color::rgba(self.0[0], self.0[1], self.0[2], self.0[3])
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.0[0], self.0[1], self.0[2], self.0[3])
    }
}

fn srgb_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn parse_hex_color(s: &str) -> Result<Color, String> {
    let raw = s.trim().trim_start_matches('#');
    let hex_digit = |b: u8| -> Result<u8, String> {
        (b as char)
            .to_digit(16)
            .map(|d| d as u8)
            .ok_or_else(|| format!("cor hex inválida: '{s}'"))
    };
    let bytes: Vec<u8> = match raw.len() {
        3 | 4 => raw
            .bytes()
            .map(|b| hex_digit(b).map(|d| d * 17))
            .collect::<Result<Vec<_>, _>>()?,
        6 | 8 => raw
            .as_bytes()
            .chunks(2)
            .map(|c| Ok(hex_digit(c[0])? * 16 + hex_digit(c[1])?))
            .collect::<Result<Vec<_>, String>>()?,
        _ => return Err(format!("cor hex inválida: '{s}'")),
    };
    Ok(match bytes.len() {
        3 => Color([bytes[0], bytes[1], bytes[2], 255]),
        4 => Color([bytes[0], bytes[1], bytes[2], bytes[3]]),
        _ => unreachable!("hex parser always yields 3 or 4 bytes"),
    })
}

/// Neutral Material-like fallback used when `~/.cache/wayle/matugen-colors.json`
/// (or a token) is missing. Values only matter for degraded startup; normal
/// operation always follows the live Matugen palette.
const FALLBACK_TOKENS: &[(&str, &str)] = &[
    ("surface", "#121212"),
    ("surface_dim", "#121212"),
    ("surface_bright", "#383838"),
    ("surface_container", "#1e1e1e"),
    ("surface_container_low", "#1a1a1a"),
    ("surface_container_high", "#282828"),
    ("surface_container_highest", "#333333"),
    ("on_surface", "#e6e1e5"),
    ("on_surface_variant", "#cac4d0"),
    ("primary", "#d0bcff"),
    ("on_primary", "#381e72"),
    ("secondary", "#ccc2dc"),
    ("tertiary", "#efb8c8"),
    ("tertiary_container", "#633b48"),
    ("error", "#ffb4ab"),
    ("on_error", "#690005"),
    ("outline", "#938f99"),
    ("background", "#121212"),
    ("on_background", "#e6e1e5"),
    ("scrim", "#000000"),
];

fn fallback_token(token: &str) -> Option<Color> {
    FALLBACK_TOKENS
        .iter()
        .find(|(k, _)| *k == token)
        .and_then(|(_, v)| parse_hex_color(v).ok())
}

fn token_from_json(v: &serde_json::Value, token: &str, mode: &str) -> Option<Color> {
    let entry = v.get("colors")?.get(token)?;
    let pick = entry
        .get(mode)
        .or_else(|| entry.get("default"))
        .or_else(|| entry.get("dark"))?;
    let hex = pick.get("color")?.as_str()?;
    parse_hex_color(hex).ok()
}

fn matugen_mode(v: &serde_json::Value) -> String {
    match v.get("mode").and_then(|m| m.as_str()) {
        Some("light") => "light".to_string(),
        _ => "dark".to_string(),
    }
}

fn resolve_color_spec(
    spec: &str,
    matugen: Option<&serde_json::Value>,
    mode: &str,
) -> Result<Color, String> {
    let spec = spec.trim();
    if spec.starts_with('#') {
        return parse_hex_color(spec);
    }
    let (token, alpha_spec) = match spec.split_once('@') {
        Some((t, a)) => (t.trim(), Some(a.trim())),
        None => (spec, None),
    };
    if token.is_empty() {
        return Err(format!("token de cor vazio em '{spec}'"));
    }
    let mut color = matugen
        .and_then(|v| token_from_json(v, token, mode))
        .or_else(|| fallback_token(token))
        .ok_or_else(|| format!("token de cor desconhecido: '{token}'"))?;
    if let Some(a) = alpha_spec {
        let alpha: f32 = a
            .parse()
            .map_err(|_| format!("alpha inválido em '{spec}' (use token@0.0..1.0)"))?;
        if !(0.0..=1.0).contains(&alpha) {
            return Err(format!("alpha fora de 0.0..1.0 em '{spec}'"));
        }
        color.0[3] = ((color.0[3] as f32) * alpha).round().clamp(0.0, 255.0) as u8;
    }
    Ok(color)
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub canvas: Color,
    pub clock: Color,
    pub date: Color,
    pub user: Color,
    pub card_bg: Color,
    pub card_border: Color,
    pub field_bg: Color,
    pub field_border: Color,
    pub field_border_focus: Color,
    pub input: Color,
    pub placeholder: Color,
    pub accent: Color,
    pub secondary: Color,
    pub glow: Color,
    pub error: Color,
    pub warning: Color,
    pub hint: Color,
    pub overlay: Color,
}

impl Palette {
    fn resolve(cfg: &PaletteCfg, matugen: Option<&serde_json::Value>, mode: &str) -> Result<Self, String> {
        let r = |name: &str, spec: &str| {
            resolve_color_spec(spec, matugen, mode)
                .map_err(|e| format!("palette.{name}: {e}"))
        };
        Ok(Self {
            canvas: r("canvas", &cfg.canvas)?,
            clock: r("clock", &cfg.clock)?,
            date: r("date", &cfg.date)?,
            user: r("user", &cfg.user)?,
            card_bg: r("card_bg", &cfg.card_bg)?,
            card_border: r("card_border", &cfg.card_border)?,
            field_bg: r("field_bg", &cfg.field_bg)?,
            field_border: r("field_border", &cfg.field_border)?,
            field_border_focus: r("field_border_focus", &cfg.field_border_focus)?,
            input: r("input", &cfg.input)?,
            placeholder: r("placeholder", &cfg.placeholder)?,
            accent: r("accent", &cfg.accent)?,
            secondary: r("secondary", &cfg.secondary)?,
            glow: r("glow", &cfg.glow)?,
            error: r("error", &cfg.error)?,
            warning: r("warning", &cfg.warning)?,
            hint: r("hint", &cfg.hint)?,
            overlay: r("overlay", &cfg.overlay)?,
        })
    }
}

// ---------------------------------------------------------------------------
// Resolved theme
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Background {
    Color,
    Image(PathBuf),
    Video(PathBuf),
}

#[derive(Debug, Clone)]
pub struct ResolvedTheme {
    pub config: Config,
    pub palette: Palette,
    pub font_ui: String,
    pub font_clock: String,
    pub background: Background,
    /// Optional still frame fallback when `background` is `Background::Video`
    /// and `ffmpeg` is missing or fails to decode.
    pub background_fallback: Option<PathBuf>,
    pub profile_label: String,
    pub sound_slug: String,
    pub sound_ext_dir: Option<PathBuf>,
    pub sounds_root: PathBuf,
    pub config_home: PathBuf,
    pub warning: Option<String>,
}

impl ResolvedTheme {
    pub fn background_label(&self) -> String {
        match &self.background {
            Background::Color => "cor sólida (palette.canvas)".into(),
            Background::Image(p) => format!("imagem: {}", p.display()),
            Background::Video(p) => format!("vídeo (ffmpeg pipe 1280x720@30): {}", p.display()),
        }
    }
}

// ---------------------------------------------------------------------------
// Environment paths (injectable for tests)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct EnvPaths {
    pub home: PathBuf,
    pub config_home: PathBuf,
    pub cache_home: PathBuf,
    pub data_home: PathBuf,
}

impl EnvPaths {
    pub fn from_env() -> Self {
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
        let xdg = |key: &str, fallback: &str| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(fallback))
        };
        Self {
            config_home: xdg("XDG_CONFIG_HOME", ".config"),
            cache_home: xdg("XDG_CACHE_HOME", ".cache"),
            data_home: xdg("XDG_DATA_HOME", ".local/share"),
            home,
        }
    }

    /// Resolves system-synced greeter cache (`/var/cache/soberano-greeter`) when running
    /// under `greetd` as the unprivileged `greeter` user.
    pub fn for_greeter() -> Self {
        let base = PathBuf::from(crate::greeter::GREETER_CACHE_DIR);
        if base.is_dir() && base.join("soberano_active_theme.txt").is_file() {
            return Self {
                home: base.clone(),
                config_home: base.clone(),
                cache_home: base.clone(),
                data_home: base,
            };
        }
        Self::from_env()
    }

    pub fn default_config_file(&self) -> PathBuf {
        if let Some(p) = env::var_os("SOBERANO_LOCK_CONFIG").filter(|v| !v.is_empty()) {
            return PathBuf::from(p);
        }
        self.config_home.join(CONFIG_REL)
    }

    fn matugen_file(&self) -> PathBuf {
        self.cache_home.join("wayle/matugen-colors.json")
    }
    fn active_ext_file(&self) -> PathBuf {
        self.cache_home.join("soberano_active_ext_theme.txt")
    }
    fn active_theme_file(&self) -> PathBuf {
        self.cache_home.join("soberano_active_theme.txt")
    }
    fn active_font_file(&self) -> PathBuf {
        self.cache_home.join("soberano_active_font.txt")
    }
    fn wallpaper_file(&self) -> PathBuf {
        self.cache_home.join("soberano_wallpaper.txt")
    }
    fn live_wallpaper_file(&self) -> PathBuf {
        self.cache_home.join("soberano_livewallpaper.state")
    }
    fn thumbnails_dir(&self) -> PathBuf {
        self.cache_home.join("soberano_thumbnails")
    }
    fn external_themes_dir(&self) -> PathBuf {
        self.data_home.join("soberano/themes")
    }
}

// ---------------------------------------------------------------------------
// Profile resolution
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum ProfileKind {
    Builtin { id: u8 },
    External { slug: String, dir: PathBuf },
}

struct ExternalInfo {
    name: String,
    wallpaper: Option<PathBuf>,
    font: Option<String>,
    lock_toml: Option<PathBuf>,
    base_theme_id: Option<u8>,
    texture_preset: Option<u8>,
    hud_mode: Option<String>,
}

fn clean_font_name(raw: &str) -> String {
    raw.trim().trim_matches('\'').trim_matches('"').to_string()
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn valid_slug(s: &str) -> bool {
    let n = s.len();
    (2..=48).contains(&n)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn inspect_external(dir: &Path, slug: &str) -> ExternalInfo {
    let mut info = ExternalInfo {
        name: slug.to_string(),
        wallpaper: None,
        font: None,
        lock_toml: None,
        base_theme_id: None,
        texture_preset: None,
        hud_mode: None,
    };
    let lock = dir.join("lock.toml");
    if lock.is_file() {
        info.lock_toml = Some(lock);
    }
    let manifest = dir.join("theme.toml");
    let parsed = fs::read_to_string(&manifest)
        .ok()
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok());
    if let Some(v) = parsed {
        if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
            if !name.trim().is_empty() {
                info.name = name.trim().to_string();
            }
        }
        info.base_theme_id = v
            .get("base_theme_id")
            .and_then(|x| x.as_integer())
            .filter(|id| (1..=soberano_theme_style::THEME_COUNT as i64).contains(id))
            .map(|id| id as u8);
        info.texture_preset = v
            .get("ui")
            .and_then(|ui| ui.get("texture_preset"))
            .and_then(|x| x.as_integer())
            .filter(|id| (1..=soberano_theme_style::MATERIAL_COUNT as i64).contains(id))
            .map(|id| id as u8);
        info.hud_mode = v
            .get("hud_mode")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        // External theme wallpaper path (relative to the theme directory).
        if let Some(wp) = v.get("wallpaper").and_then(|x| x.as_str()) {
            let rel = Path::new(wp.trim());
            let candidate = if rel.is_absolute() { rel.to_path_buf() } else { dir.join(rel) };
            if candidate.is_file() {
                info.wallpaper = Some(candidate);
            }
        }
        if info.wallpaper.is_none() {
            let fallback = dir.join("wallpaper.webp");
            if fallback.is_file() {
                info.wallpaper = Some(fallback);
            }
        }
        let ui_font = v
            .get("ui")
            .and_then(|ui| ui.get("font_preset"))
            .and_then(|f| f.as_str());
        let top_font = v.get("font_preset").and_then(|f| f.as_str());
        if let Some(preset) = ui_font.or(top_font) {
            if let Some(stack) = soberano_theme_style::map_font_preset(preset) {
                info.font = Some(soberano_theme_style::primary_font_name(stack).to_string());
            } else if !preset.trim().is_empty() {
                info.font = Some(clean_font_name(preset));
            }
        }
        if info.font.is_none() {
            if let Some(base_id) = v
                .get("base_theme_id")
                .and_then(|x| x.as_integer())
                .filter(|id| (1..=soberano_theme_style::THEME_COUNT as i64).contains(id))
            {
                let style = soberano_theme_style::ThemeUiStyle::for_theme(base_id as u8);
                info.font = Some(soberano_theme_style::primary_font_name(style.font_family).to_string());
            }
        }
    }
    info
}

fn resolve_profile(paths: &EnvPaths, spec: &str) -> Result<(ProfileKind, bool), String> {
    let themes_dir = paths.external_themes_dir();
    match spec {
        "auto" => {
            if let Some(slug) = read_trimmed(&paths.active_ext_file()) {
                if valid_slug(&slug) {
                    let dir = themes_dir.join(&slug);
                    if dir.is_dir() {
                        return Ok((ProfileKind::External { slug, dir }, true));
                    }
                }
            }
            let id = read_trimmed(&paths.active_theme_file())
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|id| (1..=soberano_theme_style::THEME_COUNT).contains(id))
                .unwrap_or(1);
            Ok((ProfileKind::Builtin { id }, true))
        }
        other => {
            if let Ok(id) = other.parse::<u8>() {
                if (1..=soberano_theme_style::THEME_COUNT).contains(&id) {
                    return Ok((ProfileKind::Builtin { id }, false));
                }
                return Err(format!("profile.theme: id {id} fora de 1..={}", soberano_theme_style::THEME_COUNT));
            }
            for id in 1..=soberano_theme_style::THEME_COUNT {
                let style = soberano_theme_style::ThemeUiStyle::for_theme(id);
                if style.slug == other {
                    return Ok((ProfileKind::Builtin { id }, false));
                }
            }
            if valid_slug(other) {
                let dir = themes_dir.join(other);
                if dir.is_dir() {
                    return Ok((ProfileKind::External { slug: other.to_string(), dir }, false));
                }
            }
            Err(format!("profile.theme: tema desconhecido '{other}'"))
        }
    }
}

fn expand_source(path: &str, paths: &EnvPaths) -> PathBuf {
    let p = path.trim();
    if p == "~" {
        paths.home.clone()
    } else if let Some(rest) = p.strip_prefix("~/") {
        paths.home.join(rest)
    } else {
        let pb = PathBuf::from(p);
        if pb.is_absolute() {
            pb
        } else {
            paths.home.join(pb)
        }
    }
}

fn is_video_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "webm" | "mkv" | "mov" | "m4v" | "avi")
    )
}

fn is_static_image_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp")
    )
}

fn is_png_complete(path: &Path) -> bool {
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

fn read_project_json_file(dir: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(dir.join("project.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let rel = v.get("file")?.as_str()?.trim();
    if rel.is_empty() || rel.contains("..") {
        return None;
    }
    let cand = dir.join(rel);
    cand.is_file().then_some(cand)
}

fn cached_palette_frame(paths: &EnvPaths, item_id: &str) -> PathBuf {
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
    paths
        .thumbnails_dir()
        .join(format!("palette_{safe_id}.png"))
}

fn find_live_video(target: &Path) -> Option<PathBuf> {
    if target.is_file() && is_video_ext(target) {
        return Some(target.to_path_buf());
    }
    if target.is_dir() {
        if let Some(proj_file) = read_project_json_file(target) {
            if is_video_ext(&proj_file) {
                return Some(proj_file);
            }
        }
        for name in ["video.mp4", "video.webm", "video.mkv"] {
            let p = target.join(name);
            if p.is_file() {
                return Some(p);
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

fn find_live_still_frame(paths: &EnvPaths, target: &Path, item_id: &str) -> Option<PathBuf> {
    let cached = cached_palette_frame(paths, item_id);
    if cached.is_file() && is_png_complete(&cached) {
        return Some(cached);
    }
    if target.is_dir() {
        if let Some(proj_file) = read_project_json_file(target) {
            if is_static_image_ext(&proj_file) {
                return Some(proj_file);
            }
        }
        for cand in ["thumb.jpg", "image.png", "preview.jpg", "preview.png", "preview.webp"] {
            let p = target.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    } else if target.is_file() {
        if let Some(parent) = target.parent() {
            for cand in ["thumb.jpg", "image.png", "preview.jpg", "preview.png", "preview.webp"] {
                let p = parent.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        if is_static_image_ext(target) {
            return Some(target.to_path_buf());
        }
    }
    None
}

/// Resolves the active Wallpaper Engine / mpvpaper item recorded in
/// `~/.cache/soberano_livewallpaper.state`:
/// - Video wallpapers -> `(Background::Video(mp4/webm), still_fallback)`
/// - 3D Scene / Web wallpapers -> `(Background::Image(captured_frame_or_preview), None)`
fn resolve_live_background(paths: &EnvPaths) -> Option<(Background, Option<PathBuf>)> {
    let raw = read_trimmed(&paths.live_wallpaper_file())?;
    let target = expand_source(&raw, paths);
    if !target.exists() {
        return None;
    }
    let item_id = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("live");
    let still = find_live_still_frame(paths, &target, item_id);
    if let Some(video) = find_live_video(&target) {
        return Some((Background::Video(video), still));
    }
    still.map(|img| (Background::Image(img), None))
}

fn resolve_theme(
    paths: &EnvPaths,
    config: Config,
    kind: ProfileKind,
    active_by_auto: bool,
) -> Result<ResolvedTheme, String> {
    let mut warning: Option<String> = None;

    let (profile_label, base_font, static_wallpaper, sound_slug, sound_ext_dir) = match &kind {
        ProfileKind::Builtin { id } => {
            let style = soberano_theme_style::ThemeUiStyle::for_theme(*id);
            let mut font = soberano_theme_style::primary_font_name(style.font_family).to_string();
            if active_by_auto {
                if let Some(cached) = read_trimmed(&paths.active_font_file()) {
                    font = clean_font_name(&cached);
                }
            }
            let wp = read_trimmed(&paths.wallpaper_file()).map(PathBuf::from);
            (
                format!("{} (built-in #{})", style.display_name, id),
                font,
                wp,
                audio::builtin_sound_slug(*id).to_string(),
                None,
            )
        }
        ProfileKind::External { slug, dir } => {
            let info = inspect_external(dir, slug);
            let fallback_style = soberano_theme_style::ThemeUiStyle::active();
            let font = info.font.unwrap_or_else(|| {
                soberano_theme_style::primary_font_name(fallback_style.font_family).to_string()
            });
            // Prefer the user's currently applied static wallpaper if present and valid;
            // fall back to the Store theme's bundled wallpaper otherwise.
            let user_wp = read_trimmed(&paths.wallpaper_file())
                .map(PathBuf::from)
                .filter(|p| p.is_file());
            let wp = user_wp.or(info.wallpaper);
            let base_slug = audio::builtin_sound_slug(info.base_theme_id.unwrap_or(1)).to_string();
            (
                format!("{} (externo:{})", info.name, slug),
                font,
                wp,
                base_slug,
                Some(dir.clone()),
            )
        }
    };

    let font_ui = if config.typography.font.trim() == "auto" {
        base_font.clone()
    } else {
        clean_font_name(&config.typography.font)
    };
    let font_clock = if config.typography.clock_font.trim() == "auto" {
        font_ui.clone()
    } else {
        clean_font_name(&config.typography.clock_font)
    };

    let requested_source = config.background.source.trim();
    let mode_req = config.background.mode.trim();
    let mut background_fallback: Option<PathBuf> = None;

    let background = if mode_req == "color" || matches!(requested_source, "none" | "") {
        Background::Color
    } else if requested_source == "auto" {
        if let Some((live_bg, live_still)) = resolve_live_background(paths) {
            match (mode_req, live_bg) {
                ("image", Background::Video(_)) => match live_still {
                    Some(p) if p.is_file() => Background::Image(p),
                    _ => static_wallpaper
                        .filter(|p| p.is_file())
                        .map(Background::Image)
                        .unwrap_or(Background::Color),
                },
                ("video", Background::Image(_)) => Background::Color,
                (_, Background::Video(v)) => {
                    background_fallback = live_still.or_else(|| static_wallpaper.filter(|p| p.is_file()));
                    Background::Video(v)
                }
                (_, Background::Image(img)) => Background::Image(img),
                (_, Background::Color) => Background::Color,
            }
        } else {
            let chosen_path = static_wallpaper;
            if let Some(p) = &chosen_path {
                if !p.is_file() {
                    warning = Some(format!(
                        "fundo não encontrado ({}); usando palette.canvas",
                        p.display()
                    ));
                }
            }
            match (mode_req, chosen_path) {
                ("image", Some(p)) if p.is_file() => Background::Image(p),
                ("video", Some(p)) if p.is_file() => Background::Video(p),
                ("auto", Some(p)) if p.is_file() => {
                    if is_video_ext(&p) {
                        Background::Video(p)
                    } else {
                        Background::Image(p)
                    }
                }
                _ => Background::Color,
            }
        }
    } else {
        let p = expand_source(requested_source, paths);
        if !p.is_file() {
            warning = Some(format!(
                "fundo não encontrado ({}); usando palette.canvas",
                p.display()
            ));
            Background::Color
        } else {
            match mode_req {
                "image" => Background::Image(p),
                "video" => Background::Video(p),
                _ => {
                    if is_video_ext(&p) {
                        Background::Video(p)
                    } else {
                        Background::Image(p)
                    }
                }
            }
        }
    };

    let matugen = fs::read_to_string(paths.matugen_file())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let mode = matugen.as_ref().map(matugen_mode).unwrap_or_else(|| "dark".into());
    let palette = Palette::resolve(&config.palette, matugen.as_ref(), &mode)?;

    Ok(ResolvedTheme {
        config,
        palette,
        font_ui,
        font_clock,
        background,
        background_fallback,
        profile_label,
        sound_slug,
        sound_ext_dir,
        sounds_root: audio::resolve_sounds_root(&paths.home),
        config_home: paths.config_home.clone(),
        warning,
    })
}

fn deep_merge(base: toml::Value, overlay: toml::Value) -> toml::Value {
    match (base, overlay) {
        (toml::Value::Table(mut b), toml::Value::Table(o)) => {
            for (k, v) in o {
                if let Some(existing) = b.remove(&k) {
                    let merged = if existing.is_table() && v.is_table() {
                        deep_merge(existing, v)
                    } else {
                        v
                    };
                    b.insert(k, merged);
                } else {
                    b.insert(k, v);
                }
            }
            toml::Value::Table(b)
        }
        (_, overlay) => overlay,
    }
}

fn parse_user_document(text: &str, origin: &str) -> Result<toml::Value, String> {
    if text.trim().is_empty() {
        return Ok(toml::Value::Table(toml::map::Map::new()));
    }
    let value: toml::Value =
        toml::from_str(text).map_err(|e| format!("config inválida ({origin}): {e}"))?;
    if !value.is_table() {
        return Err(format!("config inválida ({origin}): raiz deve ser uma tabela TOML"));
    }
    Ok(value)
}

/// Loads and resolves the effective theme. `config_arg` overrides the default config path.
pub fn load_effective(paths: &EnvPaths, config_arg: Option<&Path>) -> Result<ResolvedTheme, String> {
    let config_path = match config_arg {
        Some(p) => p.to_path_buf(),
        None => paths.default_config_file(),
    };
    let doc = match fs::read_to_string(&config_path) {
        Ok(text) => parse_user_document(&text, &config_path.display().to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            toml::Value::Table(toml::map::Map::new())
        }
        Err(e) => return Err(format!("não foi possível ler {}: {e}", config_path.display())),
    };
    let user_cfg: Config = doc
        .clone()
        .try_into()
        .map_err(|e| format!("config inválida ({}): {e}", config_path.display()))?;
    user_cfg.validate()?;

    let (kind, active_by_auto) = resolve_profile(paths, user_cfg.profile.theme.trim())?;

    let base_preset: Config = match &kind {
        ProfileKind::Builtin { id } => presets::preset_for_builtin(*id),
        ProfileKind::External { slug, dir } => {
            let info = inspect_external(dir, slug);
            presets::preset_for_external(
                info.hud_mode.as_deref(),
                info.texture_preset,
                info.base_theme_id,
                &info.name,
            )
        }
    };
    let mut layered = toml::Value::try_from(&base_preset)
        .map_err(|e| format!("falha interna ao serializar preset: {e}"))?;

    if let ProfileKind::External { dir, .. } = &kind {
        let lock_path = dir.join("lock.toml");
        if lock_path.is_file() {
            let text = fs::read_to_string(&lock_path)
                .map_err(|e| format!("não foi possível ler {}: {e}", lock_path.display()))?;
            let mut theme_doc = parse_user_document(&text, &lock_path.display().to_string())?;
            // Security boundary: external/Store themes may style visuals, never PAM/auth or profile selection.
            if let Some(tbl) = theme_doc.as_table_mut() {
                tbl.remove("auth");
                tbl.remove("profile");
            }
            layered = deep_merge(layered, theme_doc);
        }
    }

    let merged = deep_merge(layered, doc);
    let final_cfg: Config = merged
        .try_into()
        .map_err(|e| format!("preset + config inválidos: {e}"))?;
    final_cfg.validate()?;

    resolve_theme(paths, final_cfg, kind, active_by_auto)
}

/// Last-resort theme used when the user config is broken: the locker still
/// starts and locks the session (fail-closed), just with safe defaults.
pub fn minimal(paths: &EnvPaths) -> ResolvedTheme {
    let config = Config::default();
    let matugen = fs::read_to_string(paths.matugen_file())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let mode = matugen.as_ref().map(matugen_mode).unwrap_or_else(|| "dark".into());
    let palette = Palette::resolve(&config.palette, matugen.as_ref(), &mode)
        .unwrap_or_else(|_| Palette::resolve(&config.palette, None, "dark").expect("fallback palette"));
    let font = read_trimmed(&paths.active_font_file())
        .map(|f| clean_font_name(&f))
        .unwrap_or_else(|| "Noto Sans".to_string());
    ResolvedTheme {
        config,
        palette,
        font_clock: font.clone(),
        font_ui: font,
        background: Background::Color,
        background_fallback: None,
        profile_label: "fallback mínimo".into(),
        sound_slug: "nordic-slate".into(),
        sound_ext_dir: None,
        sounds_root: audio::resolve_sounds_root(&paths.home),
        config_home: paths.config_home.clone(),
        warning: Some("configuração inválida; usando padrões seguros".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static TMP_N: AtomicU32 = AtomicU32::new(0);

    fn temp_env() -> (EnvPaths, PathBuf) {
        let n = TMP_N.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("soberano-lock-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let paths = EnvPaths {
            home: root.clone(),
            config_home: root.join("cfg"),
            cache_home: root.join("cache"),
            data_home: root.join("data"),
        };
        fs::create_dir_all(&paths.cache_home).unwrap();
        (paths, root)
    }

    #[test]
    fn defaults_validate() {
        Config::default().validate().unwrap();
        let mut bad_fps = Config::default();
        bad_fps.motion.fps = 0;
        assert!(bad_fps.validate().is_err());
        let mut bad_ent = Config::default();
        bad_ent.motion.entrance_ms = 5000;
        assert!(bad_ent.validate().is_err());
        let mut static_ok = Config::default();
        static_ok.motion.ambient = false;
        static_ok.motion.entrance_ms = 0;
        static_ok.motion.fps = 60;
        static_ok.validate().unwrap();
    }

    #[test]
    fn hex_variants() {
        assert_eq!(parse_hex_color("#fff").unwrap(), Color([255, 255, 255, 255]));
        assert_eq!(parse_hex_color("#11223344").unwrap(), Color([0x11, 0x22, 0x33, 0x44]));
        assert_eq!(parse_hex_color("abc").unwrap(), Color([0xaa, 0xbb, 0xcc, 255]));
        assert!(parse_hex_color("#12").is_err());
        assert!(parse_hex_color("nope").is_err());
    }

    #[test]
    fn token_with_alpha_and_matugen_mode() {
        let v: serde_json::Value = serde_json::from_str(
            r##"{
                "mode": "light",
                "colors": {
                    "primary": {"dark": {"color": "#111111"}, "light": {"color": "#ffffff"}},
                    "surface": {"default": {"color": "#222222"}}
                }
            }"##,
        )
        .unwrap();
        assert_eq!(
            resolve_color_spec("primary@0.5", Some(&v), "light").unwrap(),
            Color([255, 255, 255, 128])
        );
        assert_eq!(
            resolve_color_spec("surface", Some(&v), "light").unwrap(),
            Color([0x22, 0x22, 0x22, 255])
        );
        assert!(resolve_color_spec("primary@1.5", Some(&v), "light").is_err());
        assert!(resolve_color_spec("does_not_exist", Some(&v), "light").is_err());
    }

    #[test]
    fn deep_merge_prefers_user() {
        let theme: toml::Value = toml::from_str(
            r#"
            [background]
            dim = 0.7
            blur = 12.0
            [clock]
            format = "%H:%M"
            "#,
        )
        .unwrap();
        let user: toml::Value = toml::from_str(
            r#"
            [background]
            dim = 0.2
            "#,
        )
        .unwrap();
        let merged: Config = deep_merge(theme, user).try_into().unwrap();
        assert_eq!(merged.background.dim, 0.2);
        assert_eq!(merged.background.blur, 12.0);
        assert_eq!(merged.clock.format, "%H:%M");
    }

    #[test]
    fn external_theme_lock_toml_layering_and_tokens() {
        let (mut paths, root) = temp_env();
        paths.home = root.clone();
        let slug = "meu-tema";
        let theme_dir = paths.data_home.join("soberano/themes").join(slug);
        fs::create_dir_all(&theme_dir).unwrap();
        fs::write(
            theme_dir.join("theme.toml"),
            r#"
name = "Meu Tema"
wallpaper = "wallpaper.webp"
[ui]
font_preset = "space-mono"
"#,
        )
        .unwrap();
        fs::write(theme_dir.join("wallpaper.webp"), b"fake").unwrap();
        fs::write(
            theme_dir.join("lock.toml"),
            r##"
[background]
blur = 18.0
dim = 0.6
[palette]
clock = "#ff00ff"
"##,
        )
        .unwrap();
        let cfg_dir = paths.config_home.join("soberano-lock");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("config.toml"),
            r#"
[profile]
theme = "meu-tema"
[background]
dim = 0.1
"#,
        )
        .unwrap();
        let theme = load_effective(&paths, None).unwrap();
        assert_eq!(theme.config.background.blur, 18.0);
        assert_eq!(theme.config.background.dim, 0.1);
        assert_eq!(theme.palette.clock, Color([255, 0, 255, 255]));
        assert_eq!(theme.font_ui, "SpaceMono Nerd Font");
        assert!(matches!(theme.background, Background::Image(ref p) if p.ends_with("wallpaper.webp")));
        assert!(theme.profile_label.contains("Meu Tema"));
    }

    #[test]
    fn external_lock_toml_cannot_override_auth_or_profile() {
        let (mut paths, root) = temp_env();
        paths.home = root.clone();
        let slug = "untrusted-theme";
        let theme_dir = paths.data_home.join("soberano/themes").join(slug);
        fs::create_dir_all(&theme_dir).unwrap();
        fs::write(theme_dir.join("theme.toml"), "name = \"Untrusted\"\n").unwrap();
        fs::write(
            theme_dir.join("lock.toml"),
            r#"
[profile]
theme = "1"
[auth]
service = "hijacked"
lockout_after = 1
max_length = 1
[background]
blur = 14.0
"#,
        )
        .unwrap();
        fs::write(paths.active_ext_file(), format!("{slug}\n")).unwrap();
        let theme = load_effective(&paths, None).unwrap();
        assert_eq!(theme.config.background.blur, 14.0);
        assert_eq!(theme.config.auth.service, AuthCfg::default().service);
        assert_eq!(theme.config.auth.lockout_after, AuthCfg::default().lockout_after);
        assert_eq!(theme.config.auth.max_length, AuthCfg::default().max_length);
        assert_eq!(theme.config.profile.theme, "auto");
    }

    #[test]
    fn unknown_key_is_rejected() {
        let (paths, _root) = temp_env();
        let cfg_dir = paths.config_home.join("soberano-lock");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(cfg_dir.join("config.toml"), "[background]\ndmi = 0.4\n").unwrap();
        let err = load_effective(&paths, None).unwrap_err();
        assert!(err.contains("dmi"), "erro inesperado: {err}");
    }

    #[test]
    fn auto_uses_matugen_and_active_font_and_video() {
        let (paths, root) = temp_env();
        fs::write(paths.active_theme_file(), "15\n").unwrap();
        fs::write(paths.active_font_file(), "Fira Mono\n").unwrap();
        let vid = root.join("bg.mp4");
        fs::write(&vid, b"x").unwrap();
        fs::write(paths.wallpaper_file(), vid.to_string_lossy().as_ref()).unwrap();
        fs::create_dir_all(paths.matugen_file().parent().unwrap()).unwrap();
        fs::write(
            paths.matugen_file(),
            r##"{"mode":"dark","colors":{"primary":{"dark":{"color":"#aabbcc"}}}}"##,
        )
        .unwrap();
        let theme = load_effective(&paths, None).unwrap();
        assert_eq!(theme.font_ui, "Fira Mono");
        assert!(matches!(theme.background, Background::Video(_)));
        assert_eq!(theme.palette.date, Color([0xaa, 0xbb, 0xcc, 255]));
        assert!(theme.profile_label.contains("built-in #15"));
        assert_eq!(theme.config.layout.style, "stealth-strip");
    }

    #[test]
    fn all_23_builtins_and_9_store_materials_validate_distinct_and_hex_free() {
        use std::collections::HashSet;
        let mut styles = HashSet::new();
        for id in 1..=soberano_theme_style::THEME_COUNT {
            let cfg = presets::preset_for_builtin(id);
            cfg.validate().unwrap_or_else(|e| panic!("builtin #{id} failed validate: {e}"));
            assert!(
                styles.insert(cfg.layout.style.clone()),
                "duplicate layout.style '{}' on builtin #{id}",
                cfg.layout.style
            );
            let p = &cfg.palette;
            for slot in [
                &p.canvas, &p.clock, &p.date, &p.user, &p.card_bg, &p.card_border,
                &p.field_bg, &p.field_border, &p.field_border_focus, &p.input,
                &p.placeholder, &p.accent, &p.secondary, &p.glow,
                &p.error, &p.warning, &p.hint, &p.overlay,
            ] {
                assert!(
                    !slot.contains('#'),
                    "builtin #{id} leaked hardcoded hex '{slot}'"
                );
            }
            // Verify every token resolves cleanly in both dark and light Matugen modes
            Palette::resolve(p, None, "dark").expect("dark palette");
            Palette::resolve(p, None, "light").expect("light palette");
        }
        assert_eq!(styles.len(), 23);

        for mat in 24..=soberano_theme_style::MATERIAL_COUNT {
            let cfg = presets::preset_for_external(None, Some(mat), Some(1), "Store Test");
            cfg.validate().unwrap_or_else(|e| panic!("material #{mat} failed validate: {e}"));
            Palette::resolve(&cfg.palette, None, "dark").expect("dark material palette");
        }
    }

    #[test]
    fn live_wallpaper_video_and_scene_frame_resolution() {
        let (paths, root) = temp_env();
        let ws_video = root.join("workshop/200001");
        fs::create_dir_all(&ws_video).unwrap();
        fs::write(ws_video.join("project.json"), r#"{"title":"Neon Loop","file":"loop.mp4"}"#).unwrap();
        fs::write(ws_video.join("loop.mp4"), b"fake-mp4").unwrap();
        fs::write(ws_video.join("preview.jpg"), b"fake-jpg").unwrap();
        fs::write(paths.live_wallpaper_file(), ws_video.to_string_lossy().as_ref()).unwrap();

        let t = load_effective(&paths, None).unwrap();
        assert!(matches!(t.background, Background::Video(ref p) if p.ends_with("loop.mp4")));
        assert!(matches!(t.background_fallback, Some(ref p) if p.ends_with("preview.jpg")));

        // Explicit mode="image" falls back to still preview instead of spawning video
        let cfg_dir = paths.config_home.join("soberano-lock");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(cfg_dir.join("config.toml"), "[background]\nmode = \"image\"\n").unwrap();
        let t_img = load_effective(&paths, None).unwrap();
        assert!(matches!(t_img.background, Background::Image(ref p) if p.ends_with("preview.jpg")));
        let _ = fs::remove_file(cfg_dir.join("config.toml"));

        // 3D Scene (no video file) -> uses complete PNG palette frame in soberano_thumbnails
        let ws_scene = root.join("workshop/300002");
        fs::create_dir_all(&ws_scene).unwrap();
        fs::write(ws_scene.join("project.json"), r#"{"title":"3D Reef","type":"scene","file":"scene.json"}"#).unwrap();
        fs::write(ws_scene.join("preview.jpg"), b"lowres").unwrap();
        fs::create_dir_all(paths.thumbnails_dir()).unwrap();
        let fake_png: Vec<u8> = [
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..],
            &[0u8; 16][..],
            &[0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82][..],
        ]
        .concat();
        let cached = paths.thumbnails_dir().join("palette_300002.png");
        fs::write(&cached, &fake_png).unwrap();
        fs::write(paths.live_wallpaper_file(), ws_scene.to_string_lossy().as_ref()).unwrap();

        let t_scene = load_effective(&paths, None).unwrap();
        assert!(matches!(t_scene.background, Background::Image(ref p) if p == &cached));
    }

    #[test]
    fn external_theme_prefers_user_wallpaper_when_present() {
        let (mut paths, root) = temp_env();
        paths.home = root.clone();
        let slug = "store-theme";
        let theme_dir = paths.data_home.join("soberano/themes").join(slug);
        fs::create_dir_all(&theme_dir).unwrap();
        fs::write(
            theme_dir.join("theme.toml"),
            "name = \"Store Test\"\nwallpaper = \"wallpaper.webp\"\n[ui]\ntexture_preset = 30\n",
        )
        .unwrap();
        fs::write(theme_dir.join("wallpaper.webp"), b"pack-wp").unwrap();
        let custom_wp = root.join("my-custom.png");
        fs::write(&custom_wp, b"custom-wp").unwrap();
        fs::write(paths.wallpaper_file(), custom_wp.to_string_lossy().as_ref()).unwrap();
        fs::write(paths.active_ext_file(), format!("{slug}\n")).unwrap();

        let t = load_effective(&paths, None).unwrap();
        assert!(matches!(t.background, Background::Image(ref p) if p == &custom_wp));
        assert_eq!(t.config.layout.style, "retro-tty");
        assert_eq!(t.config.layout.badge, "STORE TEST");
    }
}
