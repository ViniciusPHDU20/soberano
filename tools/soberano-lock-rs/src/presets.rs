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
        3 => Config {
            background: BackgroundCfg { blur: 14.0, dim: 0.30, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "velvet-card".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "CATPPUCCIN VELVET".into(),
                material_strength: 0.42,
                vignette: 0.28,
                glow: 0.45,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.78".into(),
                card_border: "primary@0.48".into(),
                field_bg: "surface_container_high@0.76".into(),
                field_border: "primary@0.42".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, clock_tracking: -0.01, date_tracking: 0.14, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.36, size: 128.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.455, size: 19.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.555, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.625, width: 344.0, height: 54.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.695, size: 14.0 },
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

        // 7: Aurora Soundstage — dual floating luminous capsules (top clock + bottom auth, open middle)
        7 => Config {
            background: BackgroundCfg { blur: 10.0, dim: 0.26, tint: 0.05, ..Default::default() },
            layout: LayoutCfg {
                style: "aurora-dual".into(),
                material: "aurora".into(),
                input_style: "glass".into(),
                badge: "AURORA SOUNDSTAGE".into(),
                material_strength: 0.58,
                vignette: 0.24,
                glow: 0.52,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.68".into(),
                card_border: "primary@0.56".into(),
                field_bg: "surface_container_high@0.72".into(),
                field_border: "primary@0.50".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.01, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.205, size: 126.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.30, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.715, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.785, width: 372.0, height: 54.0, radius: 999.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.855, size: 14.0 },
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

        // 9: Glassmorphism Frost — heavy frosted blur + specular centered glass centerpiece
        9 => Config {
            background: BackgroundCfg { blur: 20.0, dim: 0.24, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "frost-glass".into(),
                material: "frost".into(),
                input_style: "glass".into(),
                badge: "FROST GLASS".into(),
                material_strength: 0.55,
                vignette: 0.22,
                glow: 0.36,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.54".into(),
                card_border: "on_surface@0.32".into(),
                field_bg: "surface_bright@0.42".into(),
                field_border: "on_surface@0.36".into(),
                field_border_focus: "primary".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 300, clock_tracking: -0.02, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.365, size: 136.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.46, size: 19.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.56, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.635, width: 364.0, height: 54.0, radius: 14.0, border_width: 1.5, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.71, size: 14.0 },
            ..Default::default()
        },

        // 10: ROG Cyber-HUD — top-left telemetry clock + bottom-left chamfered cockpit auth bay + corner L-brackets
        10 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.46, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "rog-deck".into(),
                material: "hatch".into(),
                input_style: "chamfer".into(),
                badge: "ROG // COCKPIT LOCK".into(),
                clock_align: "left".into(),
                auth_align: "left".into(),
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
            clock: ClockCfg { x: 0.075, y: 0.20, size: 152.0, format: "%H:%M".into() },
            date: DateCfg { x: 0.075, y: 0.305, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.095, y: 0.665, size: 14.0 },
            password: PasswordCfg { x: 0.21, y: 0.745, width: 386.0, height: 54.0, radius: 10.0, border_width: 2.0, mask: "▪".into(), ..Default::default() },
            status: StatusCfg { x: 0.095, y: 0.825, size: 14.0 },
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

        // 17: Portal C-137 — glowing circular dimensional portal ring behind clock + rounded lab auth pod
        17 => Config {
            background: BackgroundCfg { blur: 9.0, dim: 0.40, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "portal-ring".into(),
                material: "vignette".into(),
                input_style: "scanline".into(),
                badge: "PORTAL C-137 // LOCK".into(),
                material_strength: 0.50,
                vignette: 0.48,
                glow: 0.72,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.80".into(),
                card_border: "primary@0.84".into(),
                field_bg: "surface_dim@0.82".into(),
                field_border: "primary@0.70".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.02, date_tracking: 0.20, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.30, size: 138.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.405, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.65, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.725, width: 364.0, height: 54.0, radius: 14.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.80, size: 14.0 },
            ..Default::default()
        },

        // 18: Baphomet Sigil — engraved double-bezel ceremonial altar monolith + dramatic dark vignette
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
                card_bg: "surface_dim@0.86".into(),
                card_border: "primary@0.82".into(),
                field_bg: "surface_container@0.86".into(),
                field_border: "primary@0.68".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, ui_weight: 500, clock_tracking: 0.08, date_tracking: 0.28, user_tracking: 0.32, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.355, size: 140.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.455, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.565, size: 14.5 },
            password: PasswordCfg { x: 0.50, y: 0.64, width: 356.0, height: 54.0, radius: 4.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.715, size: 14.0 },
            ..Default::default()
        },

        // 19: Chronos Astrolabe — double concentric astrolabe dial rings + cardinal ticks + engraved brass auth bay
        19 => Config {
            background: BackgroundCfg { blur: 9.0, dim: 0.44, tint: 0.08, ..Default::default() },
            layout: LayoutCfg {
                style: "chronos-astrolabe".into(),
                material: "vignette".into(),
                input_style: "engraved".into(),
                badge: "CHRONOS · ASTROLABE".into(),
                material_strength: 0.46,
                vignette: 0.52,
                glow: 0.40,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.82".into(),
                card_border: "primary@0.76".into(),
                field_bg: "surface_container@0.84".into(),
                field_border: "primary@0.62".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, ui_weight: 500, clock_tracking: 0.06, date_tracking: 0.24, user_tracking: 0.28, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.32, size: 132.0, format: "%H:%M".into() },
            date: DateCfg { x: 0.50, y: 0.425, size: 18.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.665, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.735, width: 360.0, height: 54.0, radius: 8.0, border_width: 1.8, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.81, size: 14.0 },
            ..Default::default()
        },

        // 20: Radar Sonar — concentric tactical range rings + crosshair axes + bottom sharp telemetry bay
        20 => Config {
            background: BackgroundCfg { blur: 5.0, dim: 0.48, tint: 0.12, ..Default::default() },
            layout: LayoutCfg {
                style: "sonar-radar".into(),
                material: "grid".into(),
                input_style: "scanline".into(),
                badge: "SONAR // SECTOR LOCKED".into(),
                material_strength: 0.58,
                vignette: 0.50,
                glow: 0.44,
                ..Default::default()
            },
            palette: PaletteCfg {
                card_bg: "surface_dim@0.86".into(),
                card_border: "primary@0.80".into(),
                field_bg: "surface_container@0.86".into(),
                field_border: "primary@0.68".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.05, date_tracking: 0.22, user_tracking: 0.26, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.335, size: 126.0, format: "%H:%M:%S".into() },
            date: DateCfg { x: 0.50, y: 0.435, size: 17.5, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.695, size: 13.5 },
            password: PasswordCfg { x: 0.50, y: 0.765, width: 380.0, height: 50.0, radius: 0.0, border_width: 2.0, mask: "▪".into(), ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.835, size: 13.5 },
            ..Default::default()
        },

        // 21: Origami Paper — bold folded-paper brutalist left card + right-aligned architectural clock
        21 => Config {
            background: BackgroundCfg { blur: 6.0, dim: 0.32, tint: 0.06, ..Default::default() },
            layout: LayoutCfg {
                style: "origami-fold".into(),
                material: "washi".into(),
                input_style: "solid".into(),
                badge: "ORIGAMI // FOLD-21".into(),
                clock_align: "right".into(),
                auth_align: "left".into(),
                material_strength: 0.46,
                vignette: 0.30,
                glow: 0.08,
            },
            palette: PaletteCfg {
                card_bg: "surface_container@0.88".into(),
                card_border: "primary@0.82".into(),
                field_bg: "surface_dim@0.84".into(),
                field_border: "primary@0.65".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 700, ui_weight: 600, clock_tracking: 0.02, date_tracking: 0.20, user_tracking: 0.24, ..Default::default() },
            clock: ClockCfg { x: 0.92, y: 0.24, size: 154.0, ..Default::default() },
            date: DateCfg { x: 0.92, y: 0.355, size: 19.0, ..Default::default() },
            user: UserCfg { show: true, x: 0.095, y: 0.59, size: 14.0 },
            password: PasswordCfg { x: 0.21, y: 0.67, width: 376.0, height: 54.0, radius: 0.0, border_width: 2.0, ..Default::default() },
            status: StatusCfg { x: 0.095, y: 0.75, size: 14.0 },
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

        // 23: Biolum Reef — luminous deep-sea frosted dome with bioluminescent halo & organic bubble rings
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
                card_bg: "surface_container@0.64".into(),
                card_border: "primary@0.66".into(),
                field_bg: "surface_container_high@0.68".into(),
                field_border: "primary@0.56".into(),
                ..Default::default()
            },
            typography: TypographyCfg { clock_weight: 600, clock_tracking: -0.01, date_tracking: 0.16, ..Default::default() },
            clock: ClockCfg { x: 0.50, y: 0.345, size: 138.0, ..Default::default() },
            date: DateCfg { x: 0.50, y: 0.445, size: 19.0, uppercase: false, ..Default::default() },
            user: UserCfg { show: true, x: 0.50, y: 0.55, size: 14.0 },
            password: PasswordCfg { x: 0.50, y: 0.625, width: 356.0, height: 54.0, radius: 999.0, border_width: 1.6, ..Default::default() },
            status: StatusCfg { x: 0.50, y: 0.70, size: 14.0 },
            ..Default::default()
        },

        _ => preset_for_builtin(1),
    }
}

/// Derives a distinct lockscreen preset for external Store themes that don't ship
/// a custom `lock.toml`, combining `texture_preset` (`1..=32`) and `base_theme_id`.
pub fn preset_for_external(texture_preset: Option<u8>, base_theme_id: Option<u8>, display_name: &str) -> Config {
    let mut cfg = match texture_preset {
        Some(id @ 1..=23) => preset_for_builtin(id),
        // 24: Japanese Railway Enamel Signage -> sharp editorial split
        Some(24) => {
            let mut c = preset_for_builtin(11);
            c.layout.material = "clean".into();
            c.palette.card_border = "primary@0.85".into();
            c
        }
        // 25: Ruled Notebook Paper -> origami sharp folded card over washi paper lines
        Some(25) => preset_for_builtin(21),
        // 26: OP-1 / Dieter Rams Matte Hardware -> wide matte hardware deck
        Some(26) => {
            let mut c = preset_for_builtin(22);
            c.layout.material = "clean".into();
            c.layout.input_style = "solid".into();
            c.layout.material_strength = 0.18;
            c.layout.glow = 0.10;
            c
        }
        // 27: E-Ink Broadsheet Paper -> ultra-clean zero-blur Swiss editorial split
        Some(27) => {
            let mut c = preset_for_builtin(11);
            c.background.grayscale = 0.25;
            c.layout.material = "washi".into();
            c.layout.material_strength = 0.30;
            c
        }
        // 28: Celadon Porcelain Glaze -> serene vertical shoji/engraved porcelain
        Some(28) => {
            let mut c = preset_for_builtin(19);
            c.layout.material = "frost".into();
            c.layout.material_strength = 0.34;
            c.layout.vignette = 0.22;
            c.background.blur = 14.0;
            c.background.dim = 0.22;
            c
        }
        // 29: Frosted Alabaster Acrylic -> luminous frosted glass centerpiece
        Some(29) => preset_for_builtin(9),
        // 30: CRT P39 Vector Phosphor -> CRT terminal window
        Some(30) => preset_for_builtin(12),
        // 31: Oxidized Copper & Brass -> astrolabe engraved metallic bezel
        Some(31) => preset_for_builtin(19),
        // 32: Matte Warm Clay / Sandstone -> calm architectural sanctuary
        Some(32) => preset_for_builtin(5),
        _ => preset_for_builtin(base_theme_id.unwrap_or(1)),
    };

    if !display_name.trim().is_empty() && !cfg.layout.badge.is_empty() {
        cfg.layout.badge = display_name.trim().to_uppercase();
    }
    cfg
}
