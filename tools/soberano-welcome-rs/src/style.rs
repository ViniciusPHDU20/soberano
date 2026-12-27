//! 100% Matugen-adaptive GTK4 CSS for `soberano-welcome-rs`.
//! Zero hardcoded theme `#rrggbb` hexes — inherits the active Soberano theme,
//! font stack, border geometry, and light/dark mode automatically.

use soberano_theme_style::{is_light_theme_active, load_matugen_gtk_css, ThemeUiStyle};
use std::env;
use std::fs;
use std::path::PathBuf;

pub fn build_css() -> String {
    let st = ThemeUiStyle::active();
    let is_light = is_light_theme_active();
    let palette = load_matugen_gtk_css();
    let font = read_gtk_settings_font_family().unwrap_or_else(|| st.font_family.to_string());
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
    let texture = st.texture_css_with_tokens(
        ".sw-root",
        ".sw-card",
        "@accent_color",
        "@window_fg_color",
    );

    let shell_r = st.shell_radius.clamp(6, 22);
    let card_r = st.card_radius.clamp(6, 18);
    let ctrl_r = st.control_radius.clamp(5, 14);
    let pill_r = st.pill_radius.clamp(8, 999);
    let bw = st.shell_bw.clamp(1, 2);
    let op = st.shell_bg_alpha.clamp(0.86, 0.98);
    let rail_op = (op * 0.90).clamp(0.76, 0.96);
    let card_op = if is_light { 0.84 } else { 0.72 };
    let border_alpha = if is_light { 0.16 } else { 0.18 };
    let accent_soft = if is_light { 0.14 } else { 0.16 };
    let accent_hover = if is_light { 0.22 } else { 0.25 };
    let primary_fg = if is_light {
        "rgba(255, 255, 255, 0.98)"
    } else {
        "@window_bg_color"
    };

    format!(
        "{palette}\n\
        window.sw-window, window.sw-window.background {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            font-size: 13px;\n\
        }}\n\
        .sw-root {{\n\
            background-color: alpha(@window_bg_color, {op:.2});\n\
            color: @window_fg_color;\n\
            border-radius: {shell_r}px;\n\
            border: {bw}px solid alpha(@accent_color, 0.34);\n\
        }}\n\
        scrolledwindow, scrolledwindow > viewport, viewport {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
        }}\n\
        .sw-rail {{\n\
            background-color: alpha(@card_bg_color, {rail_op:.2});\n\
            border-right: {bw}px solid alpha(@window_fg_color, {border_alpha:.2});\n\
            padding: 18px 14px 16px 14px;\n\
            min-width: 224px;\n\
        }}\n\
        .sw-brand-badge {{\n\
            background-color: alpha(@accent_color, {accent_soft:.2});\n\
            border: 1px solid alpha(@accent_color, 0.34);\n\
            border-radius: {card_r}px;\n\
            padding: 12px 12px;\n\
            margin-bottom: 10px;\n\
        }}\n\
        .sw-brand-title {{\n\
            color: @accent_color;\n\
            font-size: 15px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.9px;\n\
        }}\n\
        .sw-brand-sub {{\n\
            color: alpha(@window_fg_color, 0.68);\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
        }}\n\
        button.sw-nav-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            padding: 9px 11px;\n\
            margin: 2px 0;\n\
            color: alpha(@window_fg_color, 0.80);\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
            transition: background-color 140ms ease, border-color 140ms ease;\n\
        }}\n\
        button.sw-nav-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.11);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sw-nav-btn.sw-nav-active {{\n\
            background-color: alpha(@accent_color, {accent_hover:.2});\n\
            border-color: alpha(@accent_color, 0.48);\n\
            color: @window_fg_color;\n\
            font-weight: 700;\n\
        }}\n\
        .sw-nav-num {{\n\
            background-color: alpha(@window_fg_color, 0.10);\n\
            border-radius: {pill_r}px;\n\
            padding: 2px 7px;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            color: alpha(@window_fg_color, 0.72);\n\
            min-width: 24px;\n\
        }}\n\
        button.sw-nav-btn.sw-nav-active .sw-nav-num {{\n\
            background-color: @accent_color;\n\
            color: {primary_fg};\n\
        }}\n\
        .sw-nav-icon {{\n\
            font-size: 14px;\n\
            color: @accent_color;\n\
            min-width: 18px;\n\
        }}\n\
        .sw-nav-label {{\n\
            font-size: 12.5px;\n\
        }}\n\
        .sw-rail-progress-wrap {{\n\
            margin-top: 8px;\n\
            padding: 10px 10px 6px 10px;\n\
            border-top: 1px solid alpha(@window_fg_color, 0.10);\n\
        }}\n\
        .sw-rail-progress-lbl {{\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            color: alpha(@window_fg_color, 0.65);\n\
        }}\n\
        progressbar.sw-progress trough {{\n\
            min-height: 6px;\n\
            border-radius: {pill_r}px;\n\
            background-color: alpha(@window_fg_color, 0.12);\n\
        }}\n\
        progressbar.sw-progress progress {{\n\
            min-height: 6px;\n\
            border-radius: {pill_r}px;\n\
            background-color: @accent_color;\n\
        }}\n\
        .sw-stage {{\n\
            padding: 22px 26px 14px 26px;\n\
        }}\n\
        .sw-eyebrow {{\n\
            color: @accent_color;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            letter-spacing: 1.4px;\n\
        }}\n\
        .sw-title {{\n\
            color: @window_fg_color;\n\
            font-size: 26px;\n\
            font-weight: 800;\n\
            letter-spacing: -0.2px;\n\
        }}\n\
        .sw-subtitle {{\n\
            color: alpha(@window_fg_color, 0.76);\n\
            font-size: 13.5px;\n\
            margin-bottom: 4px;\n\
        }}\n\
        .sw-mascot-col {{\n\
            min-width: 248px;\n\
            padding: 4px 6px 4px 0;\n\
        }}\n\
        .sw-mascot-stage {{\n\
            background: radial-gradient(circle at 50% 56%, alpha(@accent_color, 0.24) 0%, alpha(@accent_color, 0.06) 54%, transparent 74%);\n\
            border: 1px solid alpha(@accent_color, 0.22);\n\
            border-radius: {card_r}px;\n\
            padding: 12px 10px 8px 10px;\n\
        }}\n\
        .sw-mascot-caption {{\n\
            color: alpha(@window_fg_color, 0.66);\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            letter-spacing: 0.4px;\n\
            margin-top: 4px;\n\
        }}\n\
        .sw-speech-bubble {{\n\
            background-color: alpha(@card_bg_color, 0.90);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-left: 3px solid @accent_color;\n\
            border-radius: {card_r}px;\n\
            padding: 11px 13px;\n\
            margin-top: 10px;\n\
        }}\n\
        .sw-speech-text {{\n\
            color: alpha(@window_fg_color, 0.92);\n\
            font-size: 12.2px;\n\
        }}\n\
        .sw-stat-chip {{\n\
            background-color: alpha(@accent_color, {accent_soft:.2});\n\
            border: 1px solid alpha(@accent_color, 0.30);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        .sw-stat-val {{\n\
            color: @accent_color;\n\
            font-size: 18px;\n\
            font-weight: 800;\n\
        }}\n\
        .sw-stat-lbl {{\n\
            color: alpha(@window_fg_color, 0.74);\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
        }}\n\
        .sw-card {{\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, {border_alpha:.2});\n\
            border-radius: {card_r}px;\n\
            padding: 10px 13px;\n\
        }}\n\
        .sw-card-icon {{\n\
            color: @accent_color;\n\
            font-size: 18px;\n\
            min-width: 22px;\n\
        }}\n\
        .sw-card-title {{\n\
            color: @window_fg_color;\n\
            font-size: 13.5px;\n\
            font-weight: 800;\n\
        }}\n\
        .sw-card-body {{\n\
            color: alpha(@window_fg_color, 0.78);\n\
            font-size: 12.2px;\n\
        }}\n\
        .sw-tree-box {{\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, {border_alpha:.2});\n\
            border-radius: {card_r}px;\n\
            padding: 7px 10px;\n\
        }}\n\
        .sw-tree-row {{\n\
            padding: 3px 6px;\n\
            border-radius: {ctrl_r}px;\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.06);\n\
        }}\n\
        .sw-tree-row:hover {{\n\
            background-color: alpha(@accent_color, 0.08);\n\
        }}\n\
        .sw-tree-path {{\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11.4px;\n\
            font-weight: 800;\n\
            color: @accent_color;\n\
        }}\n\
        .sw-tree-badge {{\n\
            background-color: alpha(@accent_color, {accent_soft:.2});\n\
            border: 1px solid alpha(@accent_color, 0.30);\n\
            border-radius: {pill_r}px;\n\
            padding: 1px 6px;\n\
            font-size: 9px;\n\
            font-weight: 800;\n\
            color: @accent_color;\n\
        }}\n\
        .sw-tree-desc {{\n\
            color: alpha(@window_fg_color, 0.80);\n\
            font-size: 11px;\n\
        }}\n\
        .sw-shortcut-row {{\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: 1px solid alpha(@window_fg_color, {border_alpha:.2});\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 11px;\n\
        }}\n\
        .sw-keycap {{\n\
            background-color: alpha(@accent_color, {accent_soft:.2});\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-bottom-width: 2px;\n\
            border-radius: 6px;\n\
            padding: 3px 8px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            color: @accent_color;\n\
        }}\n\
        .sw-shortcut-name {{\n\
            color: @window_fg_color;\n\
            font-size: 12.5px;\n\
            font-weight: 800;\n\
        }}\n\
        .sw-shortcut-desc {{\n\
            color: alpha(@window_fg_color, 0.72);\n\
            font-size: 11.4px;\n\
        }}\n\
        .sw-tip-bar {{\n\
            background-color: alpha(@accent_color, 0.10);\n\
            border: 1px solid alpha(@accent_color, 0.26);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 9px 12px;\n\
            margin-top: 6px;\n\
        }}\n\
        .sw-tip-text {{\n\
            color: alpha(@window_fg_color, 0.84);\n\
            font-size: 11.8px;\n\
        }}\n\
        button.sw-action-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, 0.88);\n\
            border: 1px solid alpha(@window_fg_color, 0.20);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 14px;\n\
            color: @window_fg_color;\n\
            font-weight: 700;\n\
            font-size: 12.3px;\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
        }}\n\
        button.sw-action-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.50);\n\
        }}\n\
        button.sw-action-primary {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: 1px solid @accent_color;\n\
            color: {primary_fg};\n\
            font-weight: 800;\n\
        }}\n\
        button.sw-action-primary:hover {{\n\
            background-color: alpha(@accent_color, 0.88);\n\
        }}\n\
        .sw-footer {{\n\
            background-color: alpha(@card_bg_color, {rail_op:.2});\n\
            border-top: {bw}px solid alpha(@window_fg_color, {border_alpha:.2});\n\
            padding: 12px 22px;\n\
        }}\n\
        checkbutton.sw-startup-check {{\n\
            color: @window_fg_color;\n\
            font-weight: 700;\n\
            font-size: 12.5px;\n\
            outline-style: none;\n\
        }}\n\
        checkbutton.sw-startup-check check {{\n\
            border-radius: 5px;\n\
            border: 1.5px solid alpha(@accent_color, 0.55);\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.55);\n\
            min-width: 18px;\n\
            min-height: 18px;\n\
        }}\n\
        checkbutton.sw-startup-check check:checked {{\n\
            background-color: @accent_color;\n\
            border-color: @accent_color;\n\
            color: {primary_fg};\n\
        }}\n\
        .sw-startup-hint {{\n\
            color: alpha(@window_fg_color, 0.62);\n\
            font-size: 11px;\n\
            margin-left: 26px;\n\
        }}\n\
        button.sw-dot {{\n\
            background-image: none;\n\
            background-color: alpha(@window_fg_color, 0.22);\n\
            border: none;\n\
            border-radius: 999px;\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
            padding: 0;\n\
            margin: 0 3px;\n\
            outline-style: none;\n\
        }}\n\
        button.sw-dot.sw-dot-active {{\n\
            background-color: @accent_color;\n\
            min-width: 24px;\n\
        }}\n\
        button.sw-pager-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_fg_color, 0.08);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 16px;\n\
            color: @window_fg_color;\n\
            font-weight: 700;\n\
            font-size: 12.5px;\n\
            outline-style: none;\n\
        }}\n\
        button.sw-pager-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: alpha(@accent_color, 0.45);\n\
        }}\n\
        button.sw-pager-btn:disabled {{\n\
            opacity: 0.38;\n\
        }}\n\
        button.sw-pager-next {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: 1px solid @accent_color;\n\
            color: {primary_fg};\n\
            font-weight: 800;\n\
        }}\n\
        button.sw-pager-next:hover {{\n\
            background-color: alpha(@accent_color, 0.88);\n\
        }}\n\
        button.sw-close-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@window_fg_color, 0.08);\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {pill_r}px;\n\
            min-width: 30px;\n\
            min-height: 30px;\n\
            padding: 0;\n\
            color: alpha(@window_fg_color, 0.80);\n\
            font-size: 13px;\n\
            font-weight: 800;\n\
            outline-style: none;\n\
        }}\n\
        button.sw-close-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border-color: alpha(@accent_color, 0.50);\n\
            color: @window_fg_color;\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

fn read_gtk_settings_font_family() -> Option<String> {
    let config_dir = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config")
        });
    let raw = fs::read_to_string(config_dir.join("gtk-4.0/settings.ini")).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("gtk-font-name") else {
            continue;
        };
        let Some((_, val)) = rest.split_once('=') else {
            continue;
        };
        let clean = val.trim();
        let mut parts: Vec<&str> = clean.split_whitespace().collect();
        if parts.last().and_then(|s| s.parse::<f32>().ok()).is_some() {
            parts.pop();
        }
        let fam = parts.join(" ");
        if !fam.is_empty() && fam.chars().all(|c| c != '\'' && c != '"' && c != ';' && c != '{') {
            return Some(format!("'{fam}', 'Inter', 'Noto Sans', sans-serif"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_css_has_no_hardcoded_theme_hexes_outside_palette() {
        let css = build_css();
        let palette = load_matugen_gtk_css();
        let body = css.strip_prefix(&palette).unwrap_or(&css);
        assert!(
            !body.contains('#'),
            "Welcome CSS must remain 100% Matugen-adaptive with zero hardcoded hex colors"
        );
        assert!(body.contains("window.sw-window"));
        assert!(body.contains("checkbutton.sw-startup-check"));
    }
}
