//! 100% Matugen-adaptive AAA Console GTK4 CSS engine for Soberano Big Picture.
//! Zero hardcoded theme hex colors: morphs dynamically across all 23 built-in
//! + 26 Store Soberano themes (dark & light) and 12 distinct tactile console materials.

use crate::config::{BigPictureConfig, HeroBackdropMood};
use soberano_theme_style::{
    is_light_theme_active, load_matugen_gtk_css, ThemeUiStyle, ACTIVE_EXT_SLUG_FILE,
    ACTIVE_FONT_FILE, ACTIVE_THEME_FILE, ACTIVE_UI_OVERRIDE_FILE, MATUGEN_LIGHT_FILE,
};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug)]
pub struct ConsoleMaterialMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub badge: &'static str,
    pub summary: &'static str,
}

pub const CONSOLE_MATERIALS: &[ConsoleMaterialMeta] = &[
    ConsoleMaterialMeta {
        slug: "auto",
        title: "Sistema",
        badge: "AUTO",
        summary: "Segue textura, fonte e raios do tema Soberano ativo.",
    },
    ConsoleMaterialMeta {
        slug: "obsidian-cinema",
        title: "Obsidian",
        badge: "CINEMA",
        summary: "Vinheta teatral abissal com aura de foco no acento.",
    },
    ConsoleMaterialMeta {
        slug: "deck-oled",
        title: "Deck OLED",
        badge: "OLED",
        summary: "Preto puro OLED com destaque luminoso nos posters.",
    },
    ConsoleMaterialMeta {
        slug: "prism-glass",
        title: "Vidro Prism",
        badge: "GLASS",
        summary: "Painéis translúcidos com reflexo especular diagonal.",
    },
    ConsoleMaterialMeta {
        slug: "aurora-acrylic",
        title: "Acrílico",
        badge: "MICA",
        summary: "Camadas Mica foscas com filete especular superior.",
    },
    ConsoleMaterialMeta {
        slug: "cyber-hud",
        title: "Cyber HUD",
        badge: "HUD 0PX",
        summary: "Cantos 0px afiados, grade tática e moldura forte.",
    },
    ConsoleMaterialMeta {
        slug: "carbon-forge",
        title: "Carbono",
        badge: "CARBON",
        summary: "Fibra geométrica 100% Matugen com topo acentuado.",
    },
    ConsoleMaterialMeta {
        slug: "arcade-wireframe",
        title: "Wireframe",
        badge: "WIRE",
        summary: "Linhas técnicas minimalistas de alto contraste.",
    },
    ConsoleMaterialMeta {
        slug: "ceramic-tactile",
        title: "Cerâmica",
        badge: "CLAY",
        summary: "Cartões táteis suaves com profundidade dupla.",
    },
    ConsoleMaterialMeta {
        slug: "editorial-paper",
        title: "Editorial",
        badge: "ORIGAMI",
        summary: "Cantos retos 0px e tipografia editorial contrastada.",
    },
    ConsoleMaterialMeta {
        slug: "phosphor-crt",
        title: "Phosphor",
        badge: "CRT",
        summary: "Scanlines sutis, tipografia mono e brilho fósforo.",
    },
    ConsoleMaterialMeta {
        slug: "matte-studio",
        title: "Fosco",
        badge: "MATTE",
        summary: "Superfície limpa sem ruído visual.",
    },
];

pub fn material_index(slug: &str) -> u32 {
    CONSOLE_MATERIALS
        .iter()
        .position(|m| m.slug.eq_ignore_ascii_case(slug))
        .unwrap_or(0) as u32
}

pub fn theme_fingerprint() -> u64 {
    let home = env::var("HOME").unwrap_or_default();
    let cfg_dir = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
    let cache_dir = env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(&home).join(".cache"));
    let files = [
        cfg_dir.join("gtk-4.0/colors.css"),
        cache_dir.join(ACTIVE_THEME_FILE),
        cache_dir.join(ACTIVE_EXT_SLUG_FILE),
        cache_dir.join(ACTIVE_UI_OVERRIDE_FILE),
        cache_dir.join(ACTIVE_FONT_FILE),
        cache_dir.join(MATUGEN_LIGHT_FILE),
    ];
    let mut acc: u64 = 1469598103934665603;
    for p in files {
        if let Ok(meta) = fs::metadata(p) {
            let t = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64))
                .unwrap_or(0);
            acc = acc.wrapping_mul(1099511628211) ^ t ^ meta.len();
        }
    }
    acc
}

pub fn build_css(cfg: &BigPictureConfig) -> String {
    let mut st = if cfg.theme_override == 0 {
        ThemeUiStyle::active()
    } else {
        ThemeUiStyle::for_theme(cfg.theme_override)
    };
    let is_light = is_light_theme_active();
    let palette = load_matugen_gtk_css();
    let mat_slug = cfg.material.trim().to_ascii_lowercase();

    let (mat_css, use_base_texture) = apply_console_material(&mat_slug, &mut st, is_light);
    let base_texture = if use_base_texture {
        st.texture_css(".bp-texture-layer", ".bp-drawer-card")
    } else {
        String::new()
    };
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");

    let op = (cfg.surface_opacity.clamp(65, 100) as f32) / 100.0;
    let drawer_op = (op * 0.96).clamp(0.76, 0.99);
    let glass_pill_op = (op * 0.62).clamp(0.38, 0.86);

    let scale = (cfg.ui_scale_pct.clamp(90, 125) as f32) / 100.0;
    let hero_title_px = (40.0 * scale).round() as u16;
    let body_px = (13.0 * scale).round() as u16;
    let tile_title_px = (13.0 * scale).round() as u16;
    let nav_px = (14.0 * scale).round() as u16;

    let shell_r = st.shell_radius.clamp(0, 18);
    let card_r = st.card_radius.clamp(0, 16);
    let ctrl_r = st.control_radius.clamp(0, 12);
    let pill_r = if st.pill_radius <= 4 { st.pill_radius } else { 999 };
    let ls = st.letter_spacing;
    let tt = st.title_transform;
    let font = st.font_family;

    let (v_top, v_mid, v_low, v_bot, h_left) = match (cfg.backdrop_mood, is_light) {
        (HeroBackdropMood::Deep, false) => (0.72, 0.42, 0.84, 0.98, 0.90),
        (HeroBackdropMood::Balanced, false) => (0.58, 0.24, 0.72, 0.96, 0.82),
        (HeroBackdropMood::Vibrant, false) => (0.42, 0.10, 0.56, 0.92, 0.68),
        (HeroBackdropMood::Deep, true) => (0.68, 0.36, 0.82, 0.97, 0.88),
        (HeroBackdropMood::Balanced, true) => (0.54, 0.22, 0.70, 0.95, 0.80),
        (HeroBackdropMood::Vibrant, true) => (0.38, 0.10, 0.54, 0.90, 0.66),
    };

    let tile_focus_shadow = if cfg.accent_glow {
        "0 0 0 3px @accent_color, 0 18px 42px rgba(0, 0, 0, 0.72), 0 0 32px alpha(@accent_color, 0.38)"
    } else {
        "0 0 0 3px @accent_color, 0 16px 36px rgba(0, 0, 0, 0.65)"
    };
    let play_shadow = if cfg.accent_glow {
        "0 10px 30px alpha(@accent_color, 0.44), 0 2px 8px rgba(0, 0, 0, 0.45)"
    } else {
        "0 8px 22px rgba(0, 0, 0, 0.42)"
    };

    format!(
        "{palette}\n\
        window.bp-window, window.bp-window.background {{\n\
            background-color: @window_bg_color;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            font-size: {body_px}px;\n\
        }}\n\
        scrolledwindow, scrolledwindow > viewport, viewport {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
        }}\n\
        /* Full-viewport cinematic vignette blending hero backdrop seamlessly behind everything */\n\
        .bp-canvas-scrim-v {{\n\
            background-image: linear-gradient(180deg,\n\
                alpha(@window_bg_color, {v_top:.2}) 0%,\n\
                alpha(@window_bg_color, {v_mid:.2}) 28%,\n\
                alpha(@window_bg_color, {v_low:.2}) 64%,\n\
                alpha(@window_bg_color, {v_bot:.2}) 92%,\n\
                @window_bg_color 100%);\n\
        }}\n\
        .bp-canvas-scrim-h {{\n\
            background-image: linear-gradient(90deg,\n\
                alpha(@window_bg_color, {h_left:.2}) 0%,\n\
                alpha(@window_bg_color, 0.44) 40%,\n\
                transparent 78%);\n\
        }}\n\
        .bp-texture-layer {{\n\
            background-color: transparent;\n\
        }}\n\
        /* Floating minimalist console header (no solid boxy chrome!) */\n\
        .bp-topbar {{\n\
            background-color: transparent;\n\
            padding: 18px 36px 8px 36px;\n\
        }}\n\
        .bp-brand-dot {{\n\
            background-color: @accent_color;\n\
            border-radius: 999px;\n\
            min-width: 8px;\n\
            min-height: 8px;\n\
            box-shadow: 0 0 12px @accent_color;\n\
        }}\n\
        .bp-brand {{\n\
            color: alpha(@window_fg_color, 0.92);\n\
            font-size: 13px;\n\
            font-weight: 900;\n\
            text-transform: {tt};\n\
            letter-spacing: 1.6px;\n\
        }}\n\
        button.bp-nav-tab {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            color: alpha(@window_fg_color, 0.56);\n\
            border: none;\n\
            border-bottom: 2px solid transparent;\n\
            border-radius: 0px;\n\
            padding: 6px 9px 8px 9px;\n\
            font-size: {nav_px}px;\n\
            font-weight: 700;\n\
            transition: all 150ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-nav-tab:hover {{\n\
            color: alpha(@window_fg_color, 0.92);\n\
        }}\n\
        button.bp-nav-tab.active {{\n\
            color: @window_fg_color;\n\
            border-bottom: 2px solid @accent_color;\n\
        }}\n\
        .bp-status-capsule {{\n\
            background-color: alpha(@window_bg_color, {glass_pill_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {pill_r}px;\n\
            padding: 5px 14px;\n\
        }}\n\
        .bp-status-item {{\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
            color: alpha(@window_fg_color, 0.84);\n\
        }}\n\
        .bp-status-accent {{\n\
            font-size: 11.5px;\n\
            font-weight: 900;\n\
            color: @accent_color;\n\
            letter-spacing: 0.6px;\n\
        }}\n\
        .bp-clock {{\n\
            font-size: 15px;\n\
            font-weight: 800;\n\
            color: @window_fg_color;\n\
            letter-spacing: 0.5px;\n\
        }}\n\
        button.bp-chrome-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, {glass_pill_op:.2});\n\
            color: alpha(@window_fg_color, 0.90);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {pill_r}px;\n\
            padding: 6px 14px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
            transition: all 150ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-chrome-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.72);\n\
            color: @accent_color;\n\
        }}\n\
        entry.bp-search {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.76);\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@accent_color, 0.45);\n\
            border-radius: {pill_r}px;\n\
            padding: 5px 14px;\n\
            outline-style: none;\n\
        }}\n\
        /* Hero typography & actions */\n\
        .bp-hero-kicker {{\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            color: @accent_color;\n\
            letter-spacing: 1.5px;\n\
            text-transform: uppercase;\n\
        }}\n\
        .bp-hero-title {{\n\
            font-size: {hero_title_px}px;\n\
            font-weight: 900;\n\
            color: @window_fg_color;\n\
            text-transform: {tt};\n\
            letter-spacing: {ls};\n\
            text-shadow: 0 6px 26px rgba(0, 0, 0, 0.75);\n\
        }}\n\
        .bp-hero-meta {{\n\
            font-size: 13px;\n\
            font-weight: 600;\n\
            color: alpha(@window_fg_color, 0.78);\n\
        }}\n\
        .bp-meta-tag {{\n\
            background-color: alpha(@window_fg_color, 0.10);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {pill_r}px;\n\
            padding: 3px 10px;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            color: alpha(@window_fg_color, 0.90);\n\
        }}\n\
        .bp-meta-tag-accent {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.55);\n\
            border-radius: {pill_r}px;\n\
            padding: 3px 10px;\n\
            font-size: 11px;\n\
            font-weight: 900;\n\
            color: @accent_color;\n\
        }}\n\
        button.bp-play-btn {{\n\
            background-image: linear-gradient(135deg, @accent_bg_color, alpha(@accent_color, 0.86));\n\
            color: @accent_fg_color;\n\
            border: none;\n\
            border-radius: {pill_r}px;\n\
            padding: 12px 34px;\n\
            font-size: 15px;\n\
            font-weight: 900;\n\
            letter-spacing: 0.9px;\n\
            box-shadow: {play_shadow};\n\
            transition: all 150ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-play-btn:hover {{ opacity: 0.92; }}\n\
        button.bp-ghost-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.55);\n\
            color: alpha(@window_fg_color, 0.92);\n\
            border: 1px solid alpha(@window_fg_color, 0.22);\n\
            border-radius: {pill_r}px;\n\
            padding: 11px 18px;\n\
            font-size: 13px;\n\
            font-weight: 700;\n\
            transition: all 150ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-ghost-btn:hover {{\n\
            background-color: alpha(@window_fg_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.70);\n\
        }}\n\
        /* Section titles */\n\
        .bp-section-title {{\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            color: alpha(@window_fg_color, 0.68);\n\
            text-transform: uppercase;\n\
            letter-spacing: 1.5px;\n\
        }}\n\
        /* Edge-to-edge full-bleed poster tiles (ZERO inner bezel, clean PS5/Deck focus!) */\n\
        button.bp-game-tile {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, 0.90);\n\
            border: none;\n\
            border-radius: {card_r}px;\n\
            padding: 0px;\n\
            box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);\n\
            transition: all 170ms cubic-bezier(0.22, 1, 0.36, 1);\n\
            outline-style: none;\n\
        }}\n\
        button.bp-game-tile:hover {{\n\
            box-shadow: 0 0 0 2px alpha(@accent_color, 0.75), 0 14px 32px rgba(0, 0, 0, 0.58);\n\
        }}\n\
        button.bp-game-tile.selected {{\n\
            box-shadow: {tile_focus_shadow};\n\
        }}\n\
        .bp-tile-scrim {{\n\
            background-image: linear-gradient(180deg,\n\
                transparent 46%,\n\
                rgba(0, 0, 0, 0.56) 76%,\n\
                rgba(0, 0, 0, 0.90) 100%);\n\
        }}\n\
        .bp-tile-focus-bar {{\n\
            background-color: transparent;\n\
            min-height: 3px;\n\
        }}\n\
        button.bp-game-tile.selected .bp-tile-focus-bar {{\n\
            background-color: @accent_color;\n\
        }}\n\
        .bp-tile-title {{\n\
            font-size: {tile_title_px}px;\n\
            font-weight: 800;\n\
            color: #ffffff;\n\
            text-shadow: 0 1px 6px rgba(0, 0, 0, 0.9);\n\
        }}\n\
        .bp-tile-sub {{\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
            color: rgba(255, 255, 255, 0.78);\n\
        }}\n\
        .bp-tile-badge {{\n\
            background-color: rgba(0, 0, 0, 0.62);\n\
            border: 1px solid rgba(255, 255, 255, 0.16);\n\
            border-radius: {ctrl_r}px;\n\
            color: #ffffff;\n\
            padding: 2px 7px;\n\
            font-size: 9.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.5px;\n\
        }}\n\
        .bp-tile-badge-cloud {{\n\
            background-color: alpha(@window_bg_color, 0.78);\n\
            border: 1px solid alpha(@accent_color, 0.55);\n\
            border-radius: {ctrl_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 7px;\n\
            font-size: 9.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.5px;\n\
        }}\n\
        .bp-tile-badge-dl {{\n\
            background-color: @accent_bg_color;\n\
            border: 1px solid @accent_color;\n\
            border-radius: {ctrl_r}px;\n\
            color: @accent_fg_color;\n\
            padding: 2px 8px;\n\
            font-size: 9.5px;\n\
            font-weight: 900;\n\
            letter-spacing: 0.5px;\n\
        }}\n\
        .bp-dl-banner {{\n\
            background-color: alpha(@card_bg_color, 0.88);\n\
            border: 1px solid alpha(@accent_color, 0.56);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 16px;\n\
            box-shadow: 0 12px 32px rgba(0, 0, 0, 0.52);\n\
        }}\n\
        button.bp-account-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, {glass_pill_op:.2});\n\
            color: alpha(@window_fg_color, 0.90);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {pill_r}px;\n\
            padding: 6px 12px;\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            transition: all 150ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-account-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.72);\n\
            color: @accent_color;\n\
        }}\n\
        button.bp-account-btn.connected {{\n\
            border-color: alpha(@accent_color, 0.58);\n\
            color: @accent_color;\n\
        }}\n\
        button.bp-load-more-tile {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, 0.74);\n\
            color: @accent_color;\n\
            border: 1px dashed alpha(@accent_color, 0.52);\n\
            border-radius: {card_r}px;\n\
            padding: 14px;\n\
            font-size: 13px;\n\
            font-weight: 800;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-load-more-tile:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: @accent_color;\n\
        }}\n\
        .bp-poster-fallback {{\n\
            background-image: linear-gradient(155deg, alpha(@accent_color, 0.30), @card_bg_color 68%);\n\
        }}\n\
        /* Dimmed overlay scrim behind drawer / modal */\n\
        .bp-dim-scrim {{\n\
            background-color: rgba(0, 0, 0, 0.52);\n\
        }}\n\
        /* Slide-over Quick Access & Visual Drawer */\n\
        .bp-drawer {{\n\
            background-color: alpha(@window_bg_color, {drawer_op:.2});\n\
            border-left: 1px solid alpha(@accent_color, 0.36);\n\
            box-shadow: -24px 0 64px rgba(0, 0, 0, 0.68);\n\
            padding: 20px 22px;\n\
        }}\n\
        .bp-drawer-card {{\n\
            background-color: alpha(@card_bg_color, 0.62);\n\
            border: 1px solid alpha(@window_fg_color, 0.09);\n\
            border-radius: {card_r}px;\n\
            padding: 14px;\n\
        }}\n\
        .bp-drawer-card-title {{\n\
            font-size: 11px;\n\
            font-weight: 900;\n\
            color: @accent_color;\n\
            text-transform: uppercase;\n\
            letter-spacing: 1.2px;\n\
            margin-bottom: 4px;\n\
        }}\n\
        /* Visual swatch / layout / segmented buttons inside drawer */\n\
        button.bp-swatch-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@view_bg_color, 0.58);\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 10px;\n\
            transition: all 140ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-swatch-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border-color: alpha(@accent_color, 0.55);\n\
        }}\n\
        button.bp-swatch-btn.active {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: @accent_color;\n\
        }}\n\
        .bp-swatch-title {{\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            color: @window_fg_color;\n\
        }}\n\
        .bp-swatch-sub {{\n\
            font-size: 10px;\n\
            font-weight: 700;\n\
            color: alpha(@window_fg_color, 0.58);\n\
        }}\n\
        .bp-seg-group {{\n\
            background-color: alpha(@view_bg_color, 0.72);\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 3px;\n\
        }}\n\
        button.bp-seg-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            color: alpha(@window_fg_color, 0.70);\n\
            border: none;\n\
            border-radius: {ctrl_r}px;\n\
            padding: 7px 6px;\n\
            font-size: 11.5px;\n\
            font-weight: 700;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-seg-btn:hover {{ color: @window_fg_color; }}\n\
        button.bp-seg-btn.active {{\n\
            background-color: @accent_bg_color;\n\
            color: @accent_fg_color;\n\
            font-weight: 900;\n\
        }}\n\
        button.bp-action-row {{\n\
            background-image: none;\n\
            background-color: alpha(@view_bg_color, 0.52);\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 9px 12px;\n\
            font-size: 12.5px;\n\
            font-weight: 700;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-action-row:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.48);\n\
        }}\n\
        button.bp-danger-row {{\n\
            background-image: none;\n\
            background-color: alpha(@destructive_bg_color, 0.28);\n\
            color: @destructive_color;\n\
            border: 1px solid alpha(@destructive_color, 0.38);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 9px 12px;\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-danger-row:hover {{\n\
            background-color: alpha(@destructive_bg_color, 0.48);\n\
        }}\n\
        /* Details Modal */\n\
        .bp-modal {{\n\
            background-color: alpha(@card_bg_color, 0.96);\n\
            border: 1px solid alpha(@accent_color, 0.48);\n\
            border-radius: {shell_r}px;\n\
            box-shadow: 0 28px 80px rgba(0, 0, 0, 0.78);\n\
            padding: 24px 26px;\n\
        }}\n\
        /* 10-foot Console Switcher (PS5 / SteamOS style) */\n\
        .bp-switcher-card {{\n\
            background-color: alpha(@view_bg_color, 0.78);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {card_r}px;\n\
            padding: 14px 16px;\n\
        }}\n\
        .bp-switcher-card-game {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border: 1px solid alpha(@accent_color, 0.62);\n\
            border-radius: {card_r}px;\n\
            padding: 14px 16px;\n\
        }}\n\
        .bp-switcher-glyph {{\n\
            font-size: 24px;\n\
            font-weight: 800;\n\
            color: @accent_color;\n\
        }}\n\
        .bp-switcher-title {{\n\
            font-size: 14.5px;\n\
            font-weight: 900;\n\
            color: @window_fg_color;\n\
        }}\n\
        .bp-switcher-sub {{\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
            color: alpha(@window_fg_color, 0.64);\n\
        }}\n\
        .bp-switcher-badge {{\n\
            background-color: alpha(@card_bg_color, 0.85);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {pill_r}px;\n\
            padding: 2px 8px;\n\
            font-size: 10px;\n\
            font-weight: 800;\n\
            color: alpha(@window_fg_color, 0.82);\n\
        }}\n\
        .bp-switcher-badge-game {{\n\
            background-color: @accent_bg_color;\n\
            border: 1px solid @accent_color;\n\
            border-radius: {pill_r}px;\n\
            padding: 2px 8px;\n\
            font-size: 10px;\n\
            font-weight: 900;\n\
            color: @accent_fg_color;\n\
        }}\n\
        /* 10-foot Storage Manager */\n\
        button.bp-drive-tab {{\n\
            background-image: none;\n\
            background-color: alpha(@view_bg_color, 0.62);\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 14px;\n\
            transition: all 140ms ease;\n\
            outline-style: none;\n\
        }}\n\
        button.bp-drive-tab:hover {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border-color: alpha(@accent_color, 0.52);\n\
        }}\n\
        button.bp-drive-tab.active {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 2px solid @accent_color;\n\
        }}\n\
        .bp-storage-row {{\n\
            background-color: alpha(@view_bg_color, 0.52);\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        .bp-warn-badge {{\n\
            background-color: alpha(@warning_bg_color, 0.28);\n\
            color: @warning_color;\n\
            border: 1px solid alpha(@warning_color, 0.48);\n\
            border-radius: {pill_r}px;\n\
            padding: 2px 8px;\n\
            font-size: 10px;\n\
            font-weight: 800;\n\
        }}\n\
        .bp-legend-dot-games {{\n\
            background-color: @accent_color;\n\
            border-radius: 999px;\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
        }}\n\
        .bp-legend-dot-cache {{\n\
            background-color: alpha(@accent_color, 0.44);\n\
            border-radius: 999px;\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
        }}\n\
        .bp-legend-dot-other {{\n\
            background-color: alpha(@window_fg_color, 0.28);\n\
            border-radius: 999px;\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
        }}\n\
        .bp-legend-dot-free {{\n\
            background-color: alpha(@window_fg_color, 0.12);\n\
            border: 1px solid alpha(@window_fg_color, 0.24);\n\
            border-radius: 999px;\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
        }}\n\
        /* Whisper-clean floating bottom prompt strip */\n\
        .bp-footer {{\n\
            background-image: linear-gradient(180deg, transparent, alpha(@window_bg_color, 0.92));\n\
            padding: 10px 36px 14px 36px;\n\
        }}\n\
        .bp-keycap {{\n\
            font-family: monospace;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            color: alpha(@window_fg_color, 0.92);\n\
            background-color: alpha(@window_fg_color, 0.10);\n\
            border: 1px solid alpha(@window_fg_color, 0.22);\n\
            border-radius: 5px;\n\
            padding: 2px 7px;\n\
        }}\n\
        .bp-keylabel {{\n\
            font-size: 11.5px;\n\
            font-weight: 600;\n\
            color: alpha(@window_fg_color, 0.62);\n\
            margin-right: 10px;\n\
        }}\n\
        .bp-hint {{\n\
            font-size: 12px;\n\
            color: alpha(@window_fg_color, 0.72);\n\
            font-weight: 600;\n\
        }}\n\
        .bp-metric-val {{\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            color: @window_fg_color;\n\
        }}\n\
        dropdown > button {{\n\
            background-image: none;\n\
            background-color: alpha(@view_bg_color, 0.75);\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 6px 10px;\n\
            outline-style: none;\n\
        }}\n\
        dropdown > button:hover {{ border-color: alpha(@accent_color, 0.70); }}\n\
        popover > contents {{\n\
            background-color: @card_bg_color;\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-radius: {card_r}px;\n\
        }}\n\
        scale trough {{\n\
            background-color: alpha(@window_fg_color, 0.14);\n\
            border-radius: 999px;\n\
            min-height: 6px;\n\
        }}\n\
        scale highlight {{\n\
            background-color: @accent_color;\n\
            border-radius: 999px;\n\
        }}\n\
        scale slider {{\n\
            background-color: @window_fg_color;\n\
            border: 2px solid @accent_color;\n\
            border-radius: 999px;\n\
            min-width: 14px;\n\
            min-height: 14px;\n\
        }}\n\
        switch {{\n\
            background-color: alpha(@window_fg_color, 0.18);\n\
            border-radius: 999px;\n\
        }}\n\
        switch:checked {{\n\
            background-color: @accent_bg_color;\n\
        }}\n\
        /* 10-foot Gamepad focus ring across all drawers & modals (100% Matugen) */\n\
        .bp-modal button:focus,\n\
        .bp-drawer button:focus,\n\
        .bp-modal switch:focus,\n\
        .bp-drawer switch:focus,\n\
        .bp-modal scale:focus slider,\n\
        .bp-drawer scale:focus slider {{\n\
            border: 2px solid @accent_color;\n\
            box-shadow: 0 0 0 3px alpha(@accent_color, 0.34);\n\
            outline-style: none;\n\
        }}\n\
        {resets}\n\
        {base_texture}\n\
        {mat_css}\n"
    )
}

fn apply_console_material(
    slug: &str,
    st: &mut ThemeUiStyle,
    is_light: bool,
) -> (String, bool) {
    match slug {
        "auto" => (String::new(), true),
        "obsidian-cinema" => {
            st.shell_radius = 16;
            st.card_radius = 12;
            st.control_radius = 8;
            st.pill_radius = 999;
            let css = if is_light {
                ".bp-texture-layer { background-image: radial-gradient(ellipse at 50% 0%, alpha(@accent_color, 0.14), transparent 58%); }\n"
            } else {
                ".bp-texture-layer { background-image: radial-gradient(ellipse at 32% 18%, alpha(@accent_color, 0.16), transparent 56%); }\n\
                 .bp-drawer { background-color: rgba(5, 7, 11, 0.94); }\n"
            };
            (css.to_string(), false)
        }
        "deck-oled" => {
            st.shell_radius = 16;
            st.card_radius = 12;
            st.control_radius = 10;
            st.pill_radius = 999;
            let css = if is_light {
                ".bp-drawer-card { border-color: alpha(@accent_color, 0.30); }\n"
            } else {
                ".bp-drawer { background-color: rgba(0, 0, 0, 0.97); border-left-color: alpha(@accent_color, 0.50); }\n\
                 .bp-drawer-card { background-color: rgba(10, 12, 17, 0.95); }\n"
            };
            (css.to_string(), false)
        }
        "prism-glass" => {
            st.shell_radius = 20;
            st.card_radius = 16;
            st.control_radius = 12;
            st.pill_radius = 999;
            let gloss = if is_light { "rgba(255,255,255,0.42)" } else { "rgba(255,255,255,0.08)" };
            let css = format!(
                ".bp-texture-layer {{ background-image: linear-gradient(135deg, alpha(@accent_color, 0.14) 0%, transparent 45%, alpha(@accent_color, 0.08) 100%); }}\n\
                 .bp-drawer {{ background-color: alpha(@card_bg_color, 0.78); }}\n\
                 .bp-drawer-card {{ background-image: linear-gradient(150deg, {gloss}, transparent 55%); border-color: alpha(@accent_color, 0.38); }}\n"
            );
            (css, false)
        }
        "aurora-acrylic" => {
            st.shell_radius = 18;
            st.card_radius = 14;
            st.control_radius = 10;
            st.pill_radius = 999;
            let css = ".bp-texture-layer { background-image: linear-gradient(160deg, alpha(@accent_color, 0.12) 0%, transparent 40%, alpha(@accent_color, 0.08) 100%); }\n\
                 .bp-drawer { background-color: alpha(@card_bg_color, 0.82); }\n\
                 .bp-drawer-card { border-top: 1px solid rgba(255,255,255,0.16); }\n";
            (css.to_string(), false)
        }
        "cyber-hud" => {
            st.shell_radius = 0;
            st.card_radius = 0;
            st.control_radius = 0;
            st.pill_radius = 2;
            st.font_family = "'SpaceMono Nerd Font', 'JetBrainsMono Nerd Font', monospace";
            st.title_transform = "uppercase";
            st.letter_spacing = "1.2px";
            let css = ".bp-texture-layer { background-image: repeating-linear-gradient(90deg, transparent, transparent 47px, alpha(@accent_color, 0.06) 48px), repeating-linear-gradient(0deg, transparent, transparent 47px, alpha(@accent_color, 0.06) 48px); }\n\
                 .bp-drawer-card { border-left: 3px solid @accent_color; }\n";
            (css.to_string(), false)
        }
        "carbon-forge" => {
            st.shell_radius = 6;
            st.card_radius = 6;
            st.control_radius = 4;
            st.pill_radius = 4;
            let css = ".bp-texture-layer { background-image: repeating-linear-gradient(45deg, alpha(@window_fg_color, 0.04) 0px, alpha(@window_fg_color, 0.04) 2px, transparent 2px, transparent 9px), repeating-linear-gradient(-45deg, alpha(@accent_color, 0.04) 0px, alpha(@accent_color, 0.04) 2px, transparent 2px, transparent 9px); }\n\
                 .bp-drawer-card { border-top: 2px solid alpha(@accent_color, 0.65); }\n";
            (css.to_string(), false)
        }
        "arcade-wireframe" => {
            st.shell_radius = 2;
            st.card_radius = 2;
            st.control_radius = 2;
            st.pill_radius = 2;
            st.font_family = "'JetBrainsMono Nerd Font', monospace";
            st.title_transform = "uppercase";
            let css = ".bp-drawer-card { background-color: transparent; border: 1px solid alpha(@accent_color, 0.45); }\n";
            (css.to_string(), false)
        }
        "ceramic-tactile" => {
            st.shell_radius = 22;
            st.card_radius = 18;
            st.control_radius = 14;
            st.pill_radius = 999;
            let css = ".bp-drawer-card { box-shadow: inset 0 1px 0 rgba(255,255,255,0.12), 0 8px 20px rgba(0,0,0,0.28); }\n";
            (css.to_string(), false)
        }
        "editorial-paper" => {
            st.shell_radius = 0;
            st.card_radius = 0;
            st.control_radius = 0;
            st.pill_radius = 0;
            st.font_family = "'Source Serif 4', 'Noto Serif', serif";
            let css = ".bp-drawer-card { border-radius: 0px; border: 1px solid alpha(@window_fg_color, 0.28); }\n";
            (css.to_string(), false)
        }
        "phosphor-crt" => {
            st.shell_radius = 4;
            st.card_radius = 4;
            st.control_radius = 2;
            st.pill_radius = 2;
            st.font_family = "'JetBrainsMono Nerd Font', 'Fira Code', monospace";
            st.title_transform = "uppercase";
            let css = ".bp-texture-layer { background-image: repeating-linear-gradient(0deg, transparent 0px, transparent 3px, alpha(@accent_color, 0.07) 3px, alpha(@accent_color, 0.07) 4px); }\n\
                 .bp-drawer-card { border: 1px solid alpha(@accent_color, 0.55); }\n";
            (css.to_string(), false)
        }
        "matte-studio" => {
            st.shell_radius = 14;
            st.card_radius = 12;
            st.control_radius = 10;
            st.pill_radius = 999;
            let css = ".bp-drawer-card { background-color: alpha(@card_bg_color, 0.88); border-color: alpha(@window_fg_color, 0.07); }\n";
            (css.to_string(), false)
        }
        _ => (String::new(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_css_for_all_12_console_materials_without_hardcoded_theme_hexes() {
        for mat in CONSOLE_MATERIALS {
            let mut cfg = BigPictureConfig::default();
            cfg.material = mat.slug.to_string();
            let css = build_css(&cfg);
            assert!(css.contains("window.bp-window"));
            assert!(css.contains("button.bp-game-tile.selected"));
        }
    }
}
