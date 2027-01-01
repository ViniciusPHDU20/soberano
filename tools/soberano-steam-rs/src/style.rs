//! 100% Matugen-adaptive GTK4 CSS powered by `soberano-theme-style`.
//! Zero hardcoded color hexes — morphs live across all Soberano themes (dark & light)
//! and adapts dynamically to Soberano Steam layout, opacity, and glow presets.

use crate::library::{SteamAppearanceConfig, SteamLayoutMode};
use soberano_theme_style::{
    is_light_theme_active, load_matugen_gtk_css, SteamMaterial, ThemeUiStyle,
};

#[allow(dead_code)]
pub fn build_css() -> String {
    build_css_with_appearance(&SteamAppearanceConfig::default())
}

pub fn build_css_with_appearance(app: &SteamAppearanceConfig) -> String {
    let base_st = ThemeUiStyle::active();
    let is_light = is_light_theme_active();
    let mat = SteamMaterial::from_slug(&app.material).unwrap_or(SteamMaterial::Auto);
    let (st, mat_css) = mat.apply_to_steam_style(base_st, is_light);
    let palette = load_matugen_gtk_css();
    let font = st.font_family;
    let texture = if mat == SteamMaterial::Auto {
        st.texture_css(".steam-root", ".steam-card")
    } else {
        String::new()
    };
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
    let shell_r = st.shell_radius;
    let card_r = st.card_radius;
    let ctrl_r = st.control_radius;
    let pill_r = st.pill_radius;
    let bw = st.shell_bw.max(1);
    let ls = st.letter_spacing;

    let op = (app.surface_opacity.clamp(60, 100) as f32) / 100.0;
    let card_op = (op * 0.94).clamp(0.55, 1.0);
    let sidebar_op = (op * 0.78).clamp(0.48, 0.98);
    let hero_op = (op * 1.04).clamp(0.66, 1.0);

    let (row_pad, card_pad, title_px) = match app.layout {
        SteamLayoutMode::Compact => ("3px 7px", "10px", 18),
        SteamLayoutMode::Showcase => ("10px 12px", "16px", 26),
        SteamLayoutMode::Shelf => ("8px 10px", "14px", 23),
        SteamLayoutMode::Classic => ("8px 10px", "14px", 22),
    };
    let layout_extra_css = match app.layout {
        SteamLayoutMode::Compact => {
            ".steam-sidebar { padding: 8px; }\n\
             .steam-list-row { font-size: 11.5px; }\n\
             .steam-hero-card { padding: 12px; }\n\
             button.steam-primary-btn { padding: 6px 14px; font-size: 12px; }\n\
             button.steam-secondary-btn, menubutton.steam-secondary-btn > button { padding: 5px 10px; font-size: 11.5px; }\n"
        }
        SteamLayoutMode::Showcase => {
            ".steam-topbar { padding: 12px 20px; }\n\
             button.steam-poster-btn { padding: 10px; }\n\
             .steam-card-title { font-size: 14.5px; font-weight: 800; }\n"
        }
        SteamLayoutMode::Shelf => {
            "button.steam-poster-btn { padding: 5px; }\n\
             .steam-card-title { font-size: 12px; font-weight: 700; }\n"
        }
        SteamLayoutMode::Classic => "",
    };
    let hero_border = if app.accent_glow {
        format!("{bw}px solid alpha(@accent_color, 0.62)")
    } else {
        format!("{bw}px solid alpha(@window_fg_color, 0.16)")
    };
    let card_hover_border = if app.accent_glow {
        "@accent_color"
    } else {
        "alpha(@window_fg_color, 0.36)"
    };

    format!(
        "{palette}\n\
        window.steam-window, window.steam-window.background {{\n\
            background-color: transparent;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
        }}\n\
        .steam-root {{\n\
            background-color: alpha(@window_bg_color, {op:.2});\n\
            color: @window_fg_color;\n\
        }}\n\
        scrolledwindow, scrolledwindow > viewport, viewport {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
        }}\n\
        dropdown > button {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.80);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 6px 12px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        dropdown > button:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: @accent_color;\n\
        }}\n\
        popover > contents {{\n\
            background-color: @card_bg_color;\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@accent_color, 0.45);\n\
            border-radius: {card_r}px;\n\
            padding: 4px;\n\
        }}\n\
        popover listview, popover listview row {{\n\
            background-color: transparent;\n\
            color: @window_fg_color;\n\
        }}\n\
        popover listview row:selected {{\n\
            background-color: alpha(@accent_color, 0.28);\n\
            color: @window_fg_color;\n\
        }}\n\
        checkbutton {{\n\
            color: alpha(@window_fg_color, 0.90);\n\
            font-size: 12px;\n\
            font-weight: 600;\n\
        }}\n\
        checkbutton check {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.82);\n\
            border: 1px solid alpha(@window_fg_color, 0.32);\n\
            border-radius: 4px;\n\
            min-width: 16px;\n\
            min-height: 16px;\n\
        }}\n\
        checkbutton check:checked {{\n\
            background-color: @accent_color;\n\
            border-color: @accent_color;\n\
            color: @accent_fg_color;\n\
        }}\n\
        .steam-hero-banner-wrap {{\n\
            border-radius: {card_r}px;\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            background-color: alpha(@window_bg_color, 0.55);\n\
        }}\n\
        .steam-topbar {{\n\
            background-color: alpha(@card_bg_color, {op:.2});\n\
            border-bottom: {bw}px solid alpha(@accent_color, 0.34);\n\
            padding: 10px 16px;\n\
        }}\n\
        .steam-brand {{\n\
            color: @accent_color;\n\
            font-size: 14px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .steam-ram-pill {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 3px 10px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        .steam-status-pill {{\n\
            background-color: alpha(@window_bg_color, 0.65);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.86);\n\
            padding: 3px 10px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        button.steam-nav-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.48);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.84);\n\
            padding: 6px 13px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.steam-nav-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.60);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.steam-nav-btn.active {{\n\
            background-color: @accent_color;\n\
            border-color: @accent_color;\n\
            color: @accent_fg_color;\n\
        }}\n\
        .steam-sidebar {{\n\
            background-color: alpha(@card_bg_color, {sidebar_op:.2});\n\
            border-right: 1px solid alpha(@window_fg_color, 0.12);\n\
            padding: 12px;\n\
        }}\n\
        entry.steam-input {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.78);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            caret-color: @accent_color;\n\
            padding: 6px 12px;\n\
            font-size: 13px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
        }}\n\
        entry.steam-input:focus {{\n\
            border-color: @accent_color;\n\
        }}\n\
        button.steam-chip {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.56);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.80);\n\
            padding: 4px 10px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            box-shadow: none;\n\
        }}\n\
        button.steam-chip:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.45);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.steam-chip.active {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
            color: @accent_color;\n\
        }}\n\
        list, list.steam-list {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
        }}\n\
        list.steam-list > row {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            padding: 2px 0;\n\
            border-radius: {card_r}px;\n\
            color: @window_fg_color;\n\
        }}\n\
        list.steam-list > row:selected {{\n\
            background-color: transparent;\n\
        }}\n\
        .steam-list-row {{\n\
            background-color: alpha(@window_bg_color, 0.56);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: {row_pad};\n\
            color: @window_fg_color;\n\
        }}\n\
        list.steam-list > row:hover .steam-list-row {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.42);\n\
        }}\n\
        list.steam-list > row:selected .steam-list-row {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
        }}\n\
        .steam-card {{\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: {card_pad};\n\
        }}\n\
        .steam-hero-card {{\n\
            background-color: alpha(@card_bg_color, {hero_op:.2});\n\
            border: {hero_border};\n\
            border-radius: {shell_r}px;\n\
            padding: 18px;\n\
        }}\n\
        button.steam-poster-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            color: @window_fg_color;\n\
            padding: 8px;\n\
            box-shadow: none;\n\
        }}\n\
        button.steam-poster-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: {card_hover_border};\n\
            color: @window_fg_color;\n\
        }}\n\
        .steam-card-title {{\n\
            color: @window_fg_color;\n\
            font-size: 13px;\n\
            font-weight: 700;\n\
        }}\n\
        button.steam-shot-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.65);\n\
            border: 2px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 2px;\n\
            box-shadow: none;\n\
        }}\n\
        button.steam-shot-btn:hover, button.steam-shot-btn.active {{\n\
            border-color: @accent_color;\n\
            background-color: alpha(@accent_color, 0.16);\n\
        }}\n\
        button.steam-layout-card {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.58);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {card_r}px;\n\
            padding: 14px;\n\
            box-shadow: none;\n\
        }}\n\
        button.steam-layout-card:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.55);\n\
        }}\n\
        button.steam-layout-card.active {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border: 2px solid @accent_color;\n\
        }}\n\
        .steam-edition-row {{\n\
            background-color: alpha(@window_bg_color, 0.58);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        .steam-news-card {{\n\
            background-color: alpha(@window_bg_color, 0.52);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        .steam-achiev-row {{\n\
            background-color: alpha(@window_bg_color, 0.46);\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 7px 10px;\n\
        }}\n\
        .steam-discount-pill {{\n\
            background-color: @accent_color;\n\
            border: 1px solid @accent_color;\n\
            border-radius: {pill_r}px;\n\
            color: @accent_fg_color;\n\
            padding: 2px 8px;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
        }}\n\
        .steam-live-pill {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.52);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 9px;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
        }}\n\
        .steam-price-strike {{\n\
            color: alpha(@window_fg_color, 0.52);\n\
            font-size: 11px;\n\
            text-decoration-line: line-through;\n\
        }}\n\
        button.steam-primary-btn {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: 1px solid @accent_color;\n\
            border-radius: {ctrl_r}px;\n\
            color: @accent_fg_color;\n\
            padding: 9px 22px;\n\
            font-size: 13.5px;\n\
            font-weight: 800;\n\
            box-shadow: none;\n\
        }}\n\
        button.steam-primary-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.86);\n\
        }}\n\
        button.steam-secondary-btn, menubutton.steam-secondary-btn > button {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.65);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 7px 14px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.steam-secondary-btn:hover, menubutton.steam-secondary-btn > button:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: @accent_color;\n\
        }}\n\
        button.steam-danger-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@destructive_color, 0.22);\n\
            border: 1px solid alpha(@destructive_color, 0.72);\n\
            border-radius: {ctrl_r}px;\n\
            color: @destructive_color;\n\
            padding: 8px 18px;\n\
            font-size: 12.5px;\n\
            font-weight: 800;\n\
            box-shadow: none;\n\
        }}\n\
        .steam-title {{\n\
            color: @window_fg_color;\n\
            font-size: {title_px}px;\n\
            font-weight: 800;\n\
        }}\n\
        .steam-h2 {{\n\
            color: @window_fg_color;\n\
            font-size: 15px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .steam-body {{\n\
            color: alpha(@window_fg_color, 0.88);\n\
            font-size: 12.5px;\n\
        }}\n\
        .steam-muted {{\n\
            color: alpha(@window_fg_color, 0.64);\n\
            font-size: 11.5px;\n\
        }}\n\
        .steam-badge {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.44);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 9px;\n\
            font-size: 10.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .steam-badge-neutral {{\n\
            background-color: alpha(@window_bg_color, 0.62);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.84);\n\
            padding: 2px 9px;\n\
            font-size: 10.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .steam-warn-banner {{\n\
            background-color: alpha(@destructive_color, 0.14);\n\
            border: 1px solid alpha(@destructive_color, 0.58);\n\
            border-radius: {ctrl_r}px;\n\
            color: @destructive_color;\n\
            padding: 7px 12px;\n\
            font-size: 11.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .steam-drive-pill {{\n\
            background-color: alpha(@accent_color, 0.10);\n\
            border: 1px solid alpha(@accent_color, 0.34);\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 6px 11px;\n\
            font-size: 11.5px;\n\
            font-weight: 600;\n\
        }}\n\
        progressbar trough {{\n\
            background-color: alpha(@window_bg_color, 0.72);\n\
            border-radius: {pill_r}px;\n\
            min-height: 9px;\n\
        }}\n\
        progressbar progress {{\n\
            background-color: @accent_color;\n\
            border-radius: {pill_r}px;\n\
            min-height: 9px;\n\
        }}\n\
        .steam-qr-frame {{\n\
            background-color: @window_bg_color;\n\
            border: 2px solid @accent_color;\n\
            border-radius: {card_r}px;\n\
            padding: 10px;\n\
        }}\n\
        flowbox flowboxchild {{\n\
            padding: 0;\n\
            margin: 0;\n\
            background: transparent;\n\
            border: none;\n\
            outline: none;\n\
        }}\n\
        {texture}\n\
        {mat_css}\n\
        {layout_extra_css}\n\
        {resets}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_has_zero_hardcoded_hex_colors() {
        for layout in [
            SteamLayoutMode::Classic,
            SteamLayoutMode::Showcase,
            SteamLayoutMode::Compact,
            SteamLayoutMode::Shelf,
        ] {
            for mat in soberano_theme_style::STEAM_MATERIALS {
                let app = SteamAppearanceConfig {
                    layout,
                    material: mat.slug.to_string(),
                    ..Default::default()
                };
                let css = build_css_with_appearance(&app);
                let non_fallback: String = css
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("@define-color"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let has_hex = non_fallback
                    .as_bytes()
                    .windows(7)
                    .any(|w| w[0] == b'#' && w[1..].iter().all(|c| c.is_ascii_hexdigit()));
                assert!(
                    !has_hex,
                    "soberano-steam-rs CSS ({layout:?} / {}) must use 100% Matugen tokens, zero hardcoded hex",
                    mat.slug
                );
            }
        }
    }
}
