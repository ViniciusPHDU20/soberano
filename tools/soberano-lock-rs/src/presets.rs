//! Built-in structural layouts, surface materials and typographic profiles for
//! all 23 Soberano themes and the 9 Store-exclusive material presets (24..=32).
//!
//! Invariant: ZERO hardcoded `#rrggbb` hex colors anywhere in this module.
//! Every single color slot resolves exclusively through live Matugen semantic
//! tokens (`surface*`, `primary`, `secondary`, `tertiary`, `on_surface*`,
//! `outline`, `error`) so changing any static or Wallpaper Engine background
//! harmonizes the entire lockscreen while preserving each theme's structure.

use crate::theme::{BackgroundCfg, ClockCfg, Config, DateCfg, HintCfg, LayoutCfg, PaletteCfg, PasswordCfg, StatusCfg, TypographyCfg, UserCfg};

pub const VALID_LAYOUT_STYLES: &[&str] = &[
    "classic",
    "nordic-card",
    "cyber-hud",
    "velvet-card",
    "zen-split",
    "everforest-sanctuary",
    "crimson-eclipse",
    "aurora-dual",
    "sakura-corner",
    "frost-glass",
    "rog-deck",
    "swiss-sidebar",
    "retro-tty",
    "archipelago-islands",
    "macos-dock",
    "stealth-strip",
    "blueprint-cad",
    "portal-ring",
    "baphomet-altar",
    "chronos-astrolabe",
    "sonar-radar",
    "origami-fold",
    "tape-cassette",
    "biolum-dome",
];

pub const VALID_MATERIALS: &[&str] = &[
    "clean",
    "frost",
    "scanlines",
    "grid",
    "hatch",
    "washi",
    "aurora",
    "vignette",
];

pub const VALID_INPUT_STYLES: &[&str] = &[
    "solid",
    "glass",
    "chamfer",
    "underline",
    "engraved",
    "scanline",
];

pub fn material_id(name: &str) -> f32 {
    match name {
        "frost" => 1.0,
        "scanlines" => 2.0,
        "grid" => 3.0,
        "hatch" => 4.0,
        "washi" => 5.0,
        "aurora" => 6.0,
        "vignette" => 7.0,
        _ => 0.0,
    }
}

/// Returns true when the given layout style uses continuous ambient GPU motion.
/// All 23 themed architectures ship with signature living shaders (`motion.ambient = false`
/// disables continuous redraws cleanly for battery/minimal setups).
pub fn has_ambient_motion(style: &str) -> bool {
    style != "classic"
}

/// Maps each of the 23 layout styles to its signature fullscreen WGSL ambient shader layer:
/// 0  = none (classic fallback)
/// 1  = biolum-dome: deep-sea rising bioluminescent spores + flowing underwater caustics
/// 2  = sakura-corner: 3-layer tumbling cherry-blossom petals with wind gusts
/// 3  = aurora-dual: multi-curtain flowing vertical Aurora Borealis waves
/// 4  = cyber-hud / rog-deck: neon data rain streaks + periodic tactical scanner sweep
/// 5  = retro-tty / tape-cassette: living CRT phosphor sweep + horizon pulse
/// 6  = portal-ring: swirling dimensional spiral vortex centered behind the portal
/// 7  = baphomet-altar: rising glowing ceremonial ember sparks + heat turbulence
/// 8  = crimson-eclipse: dramatic solar eclipse corona tendrils + pulsing halo
/// 9  = frost-glass / macos-dock: liquid-glass caustics + crystalline frost motes
/// 10 = everforest-sanctuary / velvet-card / archipelago-islands: drifting fireflies & warm bokeh orbs
/// 11 = zen-split / nordic-card / origami-fold: serene flowing silk mist / twilight ribbon waves
/// 12 = stealth-strip / swiss-sidebar / blueprint-cad / chronos-astrolabe / sonar-radar:
///      precision architectural/tactical sheen + crisp cursor-reactive aura
pub fn ambient_fx_id(style: &str) -> f32 {
    match style {
        "biolum-dome" => 1.0,
        "sakura-corner" => 2.0,
        "aurora-dual" => 3.0,
        "cyber-hud" | "rog-deck" => 4.0,
        "retro-tty" | "tape-cassette" => 5.0,
        "portal-ring" => 6.0,
        "baphomet-altar" => 7.0,
        "crimson-eclipse" => 8.0,
        "frost-glass" | "macos-dock" => 9.0,
        "everforest-sanctuary" | "velvet-card" | "archipelago-islands" => 10.0,
        "zen-split" | "nordic-card" | "origami-fold" => 11.0,
        "stealth-strip" | "swiss-sidebar" | "blueprint-cad" | "chronos-astrolabe"
        | "sonar-radar" => 12.0,
        _ => 0.0,
    }
}

/// Returns the structural/material preset for built-in theme ID (`1..=23`).
pub fn preset_for_builtin(id: u8) -> Config {
    match id {
        // 1: Nordic Slate — crisp Scandinavian balance: airy clock + calm frosted auth card
        1 => Config {
            background: BackgroundCfg { blur: 8.0, dim: 0.34, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "nordic-card".into(),
                material: "clean".into(),
                input_style: "solid".into(),
                badge: "NORDIC SLATE".into(),
                material_strength: 0.15,
                vignette: 0.30,
                glow: 0.18,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.76".into(),
                card_border: "primary@0.38".into(),
                field_bg: "surface_container_high@0.82".into(),
                field_border: "outline@0.42".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.02, date_tracking: 0.20, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.24, size: 164.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.355, size: 22.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.615, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.685, width: 356.0, height: 54.0, radius: 10.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.765, size: 14.0 },
            ..Default::default()
        },

        // 2: Cyberpunk Glow — left-rail chamfered tactical HUD + viewport brackets + 45° hatch
        2 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.44, tint: 0.10, ..Default::default() },
            layout: LayoutCfg {
                style: "cyber-hud".into(),
                material: "hatch".into(),
                input_style: "chamfer".into(),
                badge: "// CYBER-LOCK :: SEC-02".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
                material_strength: 0.55,
                vignette: 0.48,
                glow: 0.55,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.84".into(),
                card_border: "primary@0.86".into(),
                field_bg: "surface_container@0.88".into(),
                field_border: "primary@0.65".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.04, date_tracking: 0.22, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.085, y: 0.25, size: 148.0, format: "%H:%M:%S".into() },
            date: DateCfg { x: 0.085, y: 0.365, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.085, y: 0.60, size: 14.0 },
            password: PasswordCfg { x: 0.20, y: 0.68, width: 380.0, height: 54.0, radius: 12.0, border_width: 2.0, mask: "▪".into(), placeholder: "ACCESS KEY".into(), ..Default::default() },
            status: StatusCfg { x: 0.085, y: 0.76, size: 14.0 },
            hint: HintCfg { show: true, x: 0.50, y: 0.955, size: 12.5, text: "ENTER :: UNLOCK   //   ESC :: CLEAR".into() },
            ..Default::default()
        },

        // 3: Catppuccin Velvet — cozy unified soft velvet card with warm ambient halo
        // 3: Catppuccin Velvet — open bokeh sky + wide bottom-anchored plush split-pill capsule (clock left, auth right)
        3 => Config {
            background: BackgroundCfg { blur: 14.0, dim: 0.28, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "velvet-card".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "CATPPUCCIN VELVET".into(),
                material_strength: 0.42,
                vignette: 0.28,
                glow: 0.48,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.80".into(),
                card_border: "primary@0.54".into(),
                field_bg: "surface_container_high@0.78".into(),
                field_border: "primary@0.46".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, clock_tracking: -0.01, date_tracking: 0.14, ..Default::default() },
            clock: ClockCfg { x: 0.30, y: 0.72, size: 112.0, ..Default::default() },
            date: DateCfg { x: 0.30, y: 0.805, size: 17.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.67, y: 0.695, size: 14.0 },
            password: PasswordCfg { x: 0.67, y: 0.765, width: 340.0, height: 52.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.67, y: 0.835, size: 14.0 },
            ..Default::default()
        },

        // 4: Japanese Minimalist — serene vertical shoji divider, clock flush-left of seam, quiet underline input right
        4 => Config {
            background: BackgroundCfg { blur: 10.0, dim: 0.38, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "zen-split".into(),
                material: "washi".into(),
                input_style: "underline".into(),
                badge: "静寂 · ZEN".into(),
                clock_align: "right".into(),
                auth_align: "left".into(),
                material_strength: 0.42,
                vignette: 0.34,
                glow: 0.12,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.62".into(),
                card_border: "primary@0.52".into(),
                field_bg: "surface_container@0.35".into(),
                field_border: "primary@0.55".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 400, ui_weight: 500, clock_tracking: 0.04, date_tracking: 0.22, user_tracking: 0.28, ..Default::default() },
            clock: ClockCfg { x: 0.455, y: 0.47, size: 144.0, ..Default::default() },
            date: DateCfg { x: 0.455, y: 0.575, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.545, y: 0.445, size: 14.0 },
            password: PasswordCfg { x: 0.64, y: 0.525, width: 340.0, height: 52.0, radius: 4.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.545, y: 0.60, size: 14.0 },
            ..Default::default()
        },

        // 5: Everforest Mist — calm left-anchored botanical sanctuary card with warm soft blur
        5 => Config {
            background: BackgroundCfg { blur: 11.0, dim: 0.34, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "everforest-sanctuary".into(),
                material: "clean".into(),
                input_style: "solid".into(),
                badge: "EVERFOREST MIST".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
                material_strength: 0.22,
                vignette: 0.36,
                glow: 0.25,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.78".into(),
                card_border: "primary@0.48".into(),
                field_bg: "surface_container_high@0.78".into(),
                field_border: "primary@0.45".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.01, date_tracking: 0.14, ..Default::default() },
            clock: ClockCfg { x: 0.11, y: 0.34, size: 132.0, ..Default::default() },
            date: DateCfg { x: 0.11, y: 0.44, size: 20.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.11, y: 0.555, size: 14.0 },
            password: PasswordCfg { x: 0.215, y: 0.635, width: 356.0, height: 54.0, radius: 12.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.11, y: 0.715, size: 14.0 },
            ..Default::default()
        },

        // 6: Crimson Eclipse — eclipse ring halo behind top clock + heavy horizontal accent auth bay
        6 => Config {
            background: BackgroundCfg { blur: 9.0, dim: 0.46, tint: 0.10, ..Default::default() },
            layout: LayoutCfg {
                style: "crimson-eclipse".into(),
                material: "vignette".into(),
                input_style: "solid".into(),
                badge: "CRIMSON ECLIPSE".into(),
                material_strength: 0.50,
                vignette: 0.58,
                glow: 0.55,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.82".into(),
                card_border: "primary@0.84".into(),
                field_bg: "surface_container@0.86".into(),
                field_border: "primary@0.62".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 800, ui_weight: 600, clock_tracking: 0.04, date_tracking: 0.26, user_tracking: 0.28, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.29, size: 152.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.41, size: 20.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.625, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.695, width: 368.0, height: 54.0, radius: 6.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.775, size: 14.0 },
            ..Default::default()
        },

        // 7: Aurora Soundstage — full-width top soundstage ribbon (clock left + live EQ right) + bottom glass pill
        7 => Config {
            background: BackgroundCfg { blur: 10.0, dim: 0.26, tint: 0.05, ..Default::default() },
            layout: LayoutCfg {
                style: "aurora-dual".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "AURORA SOUNDSTAGE".into(),
                clock_align: "left".into(),
                auth_align: "center".into(),
                material_strength: 0.58,
                vignette: 0.24,
                glow: 0.52,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.68".into(),
                card_border: "primary@0.56".into(),
                field_bg: "surface_container_high@0.72".into(),
                field_border: "primary@0.50".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.01, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.075, y: 0.115, size: 96.0, ..Default::default() },
            date: DateCfg { x: 0.075, y: 0.175, size: 16.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.765, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.835, width: 380.0, height: 52.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.90, size: 14.0 },
            ..Default::default()
        },

        // 8: Tokyo Sakura — top-right floating display clock + bottom-left frosted cherry-blossom glass pod
        8 => Config {
            background: BackgroundCfg { blur: 8.0, dim: 0.28, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "sakura-corner".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "TOKYO SAKURA".into(),
                clock_align: "right".into(),
                auth_align: "center".into(),
                material_strength: 0.40,
                vignette: 0.25,
                glow: 0.38,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.72".into(),
                card_border: "primary@0.52".into(),
                field_bg: "surface_container_high@0.74".into(),
                field_border: "primary@0.48".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 500, clock_tracking: 0.02, date_tracking: 0.18, ..Default::default() },
            clock: ClockCfg { x: 0.915, y: 0.21, size: 156.0, ..Default::default() },
            date: DateCfg { x: 0.915, y: 0.325, size: 20.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.225, y: 0.675, size: 14.0 },
            password: PasswordCfg { x: 0.225, y: 0.75, width: 340.0, height: 54.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.225, y: 0.825, size: 14.0 },
            ..Default::default()
        },

        // 9: Glassmorphism Frost — full-width horizontal frosted glass ribbon band across screen center
        9 => Config {
            background: BackgroundCfg { blur: 20.0, dim: 0.24, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "frost-glass".into(),
                material: "frost".into(),
                input_style: "glass".into(),
                badge: "FROST GLASS // RIBBON".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.55,
                vignette: 0.22,
                glow: 0.36,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.56".into(),
                card_border: "on_surface@0.36".into(),
                field_bg: "surface_bright@0.44".into(),
                field_border: "on_surface@0.38".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 300, clock_tracking: -0.02, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.28, y: 0.475, size: 132.0, ..Default::default() },
            date: DateCfg { x: 0.28, y: 0.565, size: 18.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.70, y: 0.44, size: 14.0 },
            password: PasswordCfg { x: 0.70, y: 0.515, width: 364.0, height: 52.0, radius: 14.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.70, y: 0.585, size: 14.0 },
            ..Default::default()
        },

        // 10: ROG Cyber-HUD — full-width angled ROG telemetry top bar + heavy chamfered cockpit in BOTTOM-RIGHT
        10 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.46, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "rog-deck".into(),
                material: "hatch".into(),
                input_style: "chamfer".into(),
                badge: "ROG // ARMORY LOCK".into(),
                clock_align: "left".into(),
                auth_align: "center".into(),
                material_strength: 0.48,
                vignette: 0.52,
                glow: 0.46,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.86".into(),
                card_border: "primary@0.88".into(),
                field_bg: "surface_container@0.88".into(),
                field_border: "primary@0.68".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.03, date_tracking: 0.22, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.06, y: 0.085, size: 92.0, format: "%H:%M".into() },
            date: DateCfg { x: 0.23, y: 0.095, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.77, y: 0.69, size: 14.0 },
            password: PasswordCfg { x: 0.77, y: 0.765, width: 372.0, height: 54.0, radius: 10.0, border_width: 2.0, mask: "▪".into(), ..Default::default() },
            status: StatusCfg { x: 0.77, y: 0.84, size: 14.0 },
            ..Default::default()
        },

        // 11: Swiss Editorial — International Typographic full-height left sidebar (38% width, 0px sharp, open right stage)
        11 => Config {
            background: BackgroundCfg { blur: 0.0, dim: 0.22, tint: 0.0, ..Default::default() },
            layout: LayoutCfg {
                style: "swiss-sidebar".into(),
                material: "clean".into(),
                input_style: "solid".into(),
                badge: "SWISS GRID · 11".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
                material_strength: 0.0,
                vignette: 0.16,
                glow: 0.0,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.92".into(),
                card_border: "on_surface@0.28".into(),
                field_bg: "surface_container@0.96".into(),
                field_border: "on_surface@0.48".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 800, ui_weight: 600, clock_tracking: -0.04, date_tracking: 0.20, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.055, y: 0.24, size: 148.0, ..Default::default() },
            date: DateCfg { x: 0.055, y: 0.355, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.055, y: 0.605, size: 14.0 },
            password: PasswordCfg { x: 0.165, y: 0.685, width: 370.0, height: 54.0, radius: 0.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.055, y: 0.765, size: 14.0 },
            hint: HintCfg { show: true, x: 0.055, y: 0.935, size: 12.5, text: "ENTER DESBLOQUEAR · ESC LIMPAR".into() },
            ..Default::default()
        },

        // 12: Retro Terminal — CRT scanlines + centered sharp terminal frame with titlebar & seconds clock
        12 => Config {
            background: BackgroundCfg { blur: 4.0, dim: 0.56, grayscale: 0.18, tint: 0.12, ..Default::default() },
            layout: LayoutCfg {
                style: "retro-tty".into(),
                material: "scanlines".into(),
                input_style: "scanline".into(),
                badge: "[ SOBERANO-LOCK // TTY0 ]".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.72,
                vignette: 0.56,
                glow: 0.42,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.90".into(),
                card_border: "primary@0.86".into(),
                clock: "primary".into(),
                date: "on_surface".into(),
                field_bg: "surface@0.92".into(),
                field_border: "primary@0.72".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.06, date_tracking: 0.18, user_tracking: 0.20, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.41, size: 108.0, format: "%H:%M:%S".into() },
            date: DateCfg { x: 0.50, y: 0.50, size: 17.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.575, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.645, width: 410.0, height: 50.0, radius: 0.0, border_width: 2.0, mask: "█".into(), placeholder: "PASSWD >_".into(), ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.71, size: 14.0 },
            hint: HintCfg { show: true, x: 0.50, y: 0.945, size: 12.5, text: "[ENTER] AUTH   [ESC] CLEAR BUFFER".into() },
            ..Default::default()
        },

        // 13: Archipelago Float — two diagonal floating islands (top-left time island + bottom-right auth island)
        13 => Config {
            background: BackgroundCfg { blur: 7.0, dim: 0.26, tint: 0.05, ..Default::default() },
            layout: LayoutCfg {
                style: "archipelago-islands".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "ARCHIPELAGO".into(),
                material_strength: 0.35,
                vignette: 0.22,
                glow: 0.35,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.74".into(),
                card_border: "primary@0.54".into(),
                field_bg: "surface_container_high@0.78".into(),
                field_border: "primary@0.48".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.02, date_tracking: 0.14, ..Default::default() },
            clock: ClockCfg { x: 0.24, y: 0.245, size: 118.0, ..Default::default() },
            date: DateCfg { x: 0.24, y: 0.335, size: 17.5, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.76, y: 0.69, size: 14.0 },
            password: PasswordCfg { x: 0.76, y: 0.765, width: 344.0, height: 54.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.76, y: 0.84, size: 14.0 },
            ..Default::default()
        },

        // 14: macOS Dock — crisp high display clock + bottom floating translucent login dock capsule
        14 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.24, tint: 0.04, ..Default::default() },
            layout: LayoutCfg {
                style: "macos-dock".into(),
                material: "frost".into(),
                input_style: "glass".into(),
                badge: "".into(),
                material_strength: 0.28,
                vignette: 0.22,
                glow: 0.16,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.66".into(),
                card_border: "on_surface@0.26".into(),
                field_bg: "surface_bright@0.48".into(),
                field_border: "on_surface@0.32".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 300, ui_weight: 500, clock_tracking: -0.03, date_tracking: 0.08, user_tracking: 0.10, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.20, size: 168.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.105, size: 24.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.75, size: 15.0 },
            password: PasswordCfg { x: 0.50, y: 0.815, width: 320.0, height: 48.0, radius: 999.0, input_size: 24.0, border_width: 1.2, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.88, size: 13.5 },
            ..Default::default()
        },

        // 15: Stealth Dark — floating right monospace clock + razor-thin full-width bottom strip & underline bar
        15 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.50, tint: 0.05, ..Default::default() },
            layout: LayoutCfg {
                style: "stealth-strip".into(),
                material: "clean".into(),
                input_style: "underline".into(),
                badge: "STEALTH // LOCKED".into(),
                clock_align: "right".into(),
                auth_align: "left".into(),
                material_strength: 0.12,
                vignette: 0.52,
                glow: 0.0,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.88".into(),
                card_border: "on_surface@0.22".into(),
                date: "primary".into(),
                field_bg: "surface_container@0.35".into(),
                field_border: "on_surface@0.32".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 500, ui_weight: 500, clock_tracking: 0.03, date_tracking: 0.24, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.93, y: 0.20, size: 144.0, ..Default::default() },
            date: DateCfg { x: 0.93, y: 0.305, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.07, y: 0.805, size: 13.5 },
            password: PasswordCfg { x: 0.195, y: 0.865, width: 380.0, height: 48.0, radius: 0.0, border_width: 1.8, ..Default::default() },
            status: StatusCfg { x: 0.93, y: 0.865, size: 14.0 },
            hint: HintCfg { show: false, ..Default::default() },
            ..Default::default()
        },

        // 16: Blueprint Cyanotype — drafting sheet perimeter border + micro-grid + bottom-right CAD title block
        16 => Config {
            background: BackgroundCfg { blur: 5.0, dim: 0.44, tint: 0.14, ..Default::default() },
            layout: LayoutCfg {
                style: "blueprint-cad".into(),
                material: "grid".into(),
                input_style: "scanline".into(),
                badge: "DWG NO. SOB-016 // REV 2.3".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
                material_strength: 0.68,
                vignette: 0.36,
                glow: 0.20,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.84".into(),
                card_border: "primary@0.80".into(),
                field_bg: "surface_container@0.86".into(),
                field_border: "primary@0.65".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.04, date_tracking: 0.20, user_tracking: 0.24, ..Default::default() },
            clock: ClockCfg { x: 0.065, y: 0.175, size: 142.0, format: "%H:%M".into() },
            date: DateCfg { x: 0.065, y: 0.28, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.675, y: 0.725, size: 13.5 },
            password: PasswordCfg { x: 0.79, y: 0.80, width: 390.0, height: 50.0, radius: 0.0, border_width: 1.8, ..Default::default() },
            status: StatusCfg { x: 0.675, y: 0.875, size: 13.5 },
            hint: HintCfg { show: true, x: 0.065, y: 0.935, size: 12.0, text: "SCALE 1:1  ·  ENTER TO UNLOCK  ·  ESC CLEAR".into() },
            ..Default::default()
        },

        // 17: Portal C-137 — asymmetric LEFT dimensional portal vortex + energy beam to RIGHT lab console
        17 => Config {
            background: BackgroundCfg { blur: 9.0, dim: 0.40, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "portal-ring".into(),
                material: "vignette".into(),
                input_style: "scanline".into(),
                badge: "PORTAL C-137 // LAB".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.50,
                vignette: 0.48,
                glow: 0.72,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.80".into(),
                card_border: "primary@0.84".into(),
                field_bg: "surface_dim@0.82".into(),
                field_border: "primary@0.70".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.02, date_tracking: 0.20, ..Default::default() },
            clock: ClockCfg { x: 0.29, y: 0.47, size: 126.0, ..Default::default() },
            date: DateCfg { x: 0.29, y: 0.565, size: 17.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.73, y: 0.445, size: 14.0 },
            password: PasswordCfg { x: 0.73, y: 0.52, width: 356.0, height: 54.0, radius: 14.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.73, y: 0.595, size: 14.0 },
            ..Default::default()
        },

        // 18: Baphomet Sigil — full-height top-to-bottom central ceremonial monolith pillar + giant occult seal
        18 => Config {
            background: BackgroundCfg { blur: 10.0, dim: 0.54, tint: 0.10, ..Default::default() },
            layout: LayoutCfg {
                style: "baphomet-altar".into(),
                material: "vignette".into(),
                input_style: "engraved".into(),
                badge: "SIGILUM · XVIII".into(),
                material_strength: 0.56,
                vignette: 0.68,
                glow: 0.42,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.90".into(),
                card_border: "primary@0.86".into(),
                field_bg: "surface_container@0.88".into(),
                field_border: "primary@0.70".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, ui_weight: 500, clock_tracking: 0.08, date_tracking: 0.28, user_tracking: 0.32, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.21, size: 136.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.31, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.68, size: 14.5 },
            password: PasswordCfg { x: 0.50, y: 0.755, width: 348.0, height: 54.0, radius: 2.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.83, size: 14.0 },
            ..Default::default()
        },

        // 19: Chronos Astrolabe — giant RIGHT triple-ring brass astrolabe dial + LEFT engraved horological column
        19 => Config {
            background: BackgroundCfg { blur: 9.0, dim: 0.44, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "chronos-astrolabe".into(),
                material: "vignette".into(),
                input_style: "engraved".into(),
                badge: "CHRONOS · ASTROLABE".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.46,
                vignette: 0.52,
                glow: 0.40,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.84".into(),
                card_border: "primary@0.78".into(),
                field_bg: "surface_container@0.84".into(),
                field_border: "primary@0.64".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, ui_weight: 500, clock_tracking: 0.06, date_tracking: 0.24, user_tracking: 0.28, ..Default::default() },
            clock: ClockCfg { x: 0.72, y: 0.47, size: 128.0, format: "%H:%M".into() },
            date: DateCfg { x: 0.72, y: 0.565, size: 17.5, ..Default::default() },
            user: UserCfg { show: true, x: 0.24, y: 0.45, size: 14.0 },
            password: PasswordCfg { x: 0.24, y: 0.525, width: 344.0, height: 54.0, radius: 6.0, border_width: 1.8, ..Default::default() },
            status: StatusCfg { x: 0.24, y: 0.60, size: 14.0 },
            ..Default::default()
        },

        // 20: Radar Sonar — UPPER-LEFT tactical PPI radar scope + LOWER-RIGHT sharp military command bay
        20 => Config {
            background: BackgroundCfg { blur: 5.0, dim: 0.48, tint: 0.12, ..Default::default() },
            layout: LayoutCfg {
                style: "sonar-radar".into(),
                material: "grid".into(),
                input_style: "scanline".into(),
                badge: "SONAR // SECTOR LOCKED".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.58,
                vignette: 0.50,
                glow: 0.44,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.86".into(),
                card_border: "primary@0.80".into(),
                field_bg: "surface_container@0.86".into(),
                field_border: "primary@0.68".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.05, date_tracking: 0.22, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.28, y: 0.36, size: 112.0, format: "%H:%M:%S".into() },
            date: DateCfg { x: 0.28, y: 0.455, size: 16.5, ..Default::default() },
            user: UserCfg { show: true, x: 0.74, y: 0.67, size: 13.5 },
            password: PasswordCfg { x: 0.74, y: 0.745, width: 372.0, height: 50.0, radius: 0.0, border_width: 2.0, mask: "▪".into(), ..Default::default() },
            status: StatusCfg { x: 0.74, y: 0.815, size: 13.5 },
            ..Default::default()
        },

        // 21: Origami Paper — full-height RIGHT folded-paper wing (38%) + giant TOP-LEFT architectural clock
        21 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.32, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "origami-fold".into(),
                material: "washi".into(),
                input_style: "solid".into(),
                badge: "ORIGAMI // FOLD-21".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
                material_strength: 0.46,
                vignette: 0.30,
                glow: 0.08,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.92".into(),
                card_border: "primary@0.84".into(),
                field_bg: "surface_dim@0.88".into(),
                field_border: "primary@0.68".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.02, date_tracking: 0.20, user_tracking: 0.24, ..Default::default() },
            clock: ClockCfg { x: 0.065, y: 0.22, size: 158.0, ..Default::default() },
            date: DateCfg { x: 0.065, y: 0.335, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.68, y: 0.49, size: 14.0 },
            password: PasswordCfg { x: 0.80, y: 0.565, width: 356.0, height: 54.0, radius: 0.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.68, y: 0.64, size: 14.0 },
            ..Default::default()
        },

        // 22: Synthwave Tape — wide horizontal cassette deck (left time compartment + right auth bay)
        22 => Config {
            background: BackgroundCfg { blur: 8.0, dim: 0.42, tint: 0.10, ..Default::default() },
            layout: LayoutCfg {
                style: "tape-cassette".into(),
                material: "scanlines".into(),
                input_style: "scanline".into(),
                badge: "SIDE A · HI-FI CHROME 90".into(),
                clock_align: "center".into(),
                auth_align: "center".into(),
                material_strength: 0.52,
                vignette: 0.44,
                glow: 0.48,
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.86".into(),
                card_border: "primary@0.84".into(),
                field_bg: "surface_container@0.88".into(),
                field_border: "primary@0.66".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.05, date_tracking: 0.18, user_tracking: 0.22, ..Default::default() },
            clock: ClockCfg { x: 0.355, y: 0.495, size: 108.0, ..Default::default() },
            date: DateCfg { x: 0.355, y: 0.585, size: 16.5, ..Default::default() },
            user: UserCfg { show: true, x: 0.645, y: 0.465, size: 14.0 },
            password: PasswordCfg { x: 0.645, y: 0.535, width: 316.0, height: 50.0, radius: 5.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.645, y: 0.605, size: 13.5 },
            ..Default::default()
        },

        // 23: Biolum Reef — bottom-anchored abyssal semicircular reef dome + free floating upper-ocean clock
        23 => Config {
            background: BackgroundCfg { blur: 15.0, dim: 0.32, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "biolum-dome".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "BIOLUM REEF".into(),
                material_strength: 0.62,
                vignette: 0.34,
                glow: 0.68,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.66".into(),
                card_border: "primary@0.72".into(),
                field_bg: "surface_container_high@0.72".into(),
                field_border: "primary@0.58".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.01, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.21, size: 148.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.315, size: 19.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.70, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.775, width: 356.0, height: 54.0, radius: 999.0, border_width: 1.6, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.85, size: 14.0 },
            ..Default::default()
        },

        _ => preset_for_builtin(1),
    }
}

/// Maps an external Store theme's `hud_mode`, `texture_preset`, and `base_theme_id`
/// onto its dedicated built-in lockscreen architecture (1:1 parity with Studio previews).
pub fn builtin_id_for_external(
    hud_mode: Option<&str>,
    texture_preset: Option<u8>,
    base_theme_id: Option<u8>,
) -> u8 {
    if let Some(hm) = hud_mode.map(|s| s.trim().to_ascii_lowercase()) {
        match hm.as_str() {
            "acrylic-rings" => return 9,
            "viewfinder" => return 10,
            "alpine-compass" => return 19,
            "vfd-spectrum" => return 7,
            "aperture-overgrown" => return 17,
            "hydrophone-strip" => return 20,
            "hev-biosuit" => return 6,
            "cassette-deck" => return 22,
            "celadon-seal" => return 4,
            "combine-citadel" => return 15,
            "copper-astrolabe" => return 19,
            "cs-tactical" => return 2,
            "cad-schematic" => return 16,
            "ancient-battle" => return 18,
            "eink-folio" => return 11,
            "bezel-pill" => return 8,
            "mannco-brass" => return 22,
            "lframe-rail" => return 16,
            "telemetry-tower" => return 2,
            "phosphor-matrix" => return 12,
            "ruled-marginalia" => return 21,
            "editorial-ticker" => return 3,
            "op1-scope" => return 20,
            "terracotta-sundial" => return 23,
            "yamanote-station" => return 13,
            "ophanim-halo" => return 19,
            _ => {}
        }
    }
    match texture_preset {
        Some(id @ 1..=23) => id,
        Some(24) => 13,
        Some(25) => 21,
        Some(26) => 20,
        Some(27) => 11,
        Some(28) => 4,
        Some(29) => 9,
        Some(30) => 12,
        Some(31) => 19,
        Some(32) => 23,
        _ => base_theme_id.filter(|&id| (1..=23).contains(&id)).unwrap_or(1),
    }
}

/// Derives a distinct lockscreen preset for external Store themes that don't ship
/// a custom `lock.toml`, combining `hud_mode`, `texture_preset` (`1..=32`) and `base_theme_id`.
pub fn preset_for_external(
    hud_mode: Option<&str>,
    texture_preset: Option<u8>,
    base_theme_id: Option<u8>,
    display_name: &str,
) -> Config {
    let resolved_id = builtin_id_for_external(hud_mode, texture_preset, base_theme_id);
    let mut cfg = preset_for_builtin(resolved_id);
    match texture_preset {
        Some(24) => {
            cfg.layout.material = "clean".into();
            cfg.palette.card_border = "primary@0.85".into();
        }
        Some(26) => {
            cfg.layout.material = "clean".into();
            cfg.layout.input_style = "solid".into();
            cfg.layout.material_strength = 0.18;
            cfg.layout.glow = 0.10;
        }
        Some(27) => {
            cfg.background.grayscale = 0.25;
            cfg.layout.material = "washi".into();
            cfg.layout.material_strength = 0.30;
        }
        Some(28) => {
            cfg.layout.material = "frost".into();
            cfg.layout.material_strength = 0.34;
            cfg.layout.vignette = 0.22;
            cfg.background.blur = 14.0;
            cfg.background.dim = 0.22;
        }
        _ => {}
    }

    if !display_name.trim().is_empty() && !cfg.layout.badge.is_empty() {
        cfg.layout.badge = display_name.trim().to_uppercase();
    }
    cfg
}
