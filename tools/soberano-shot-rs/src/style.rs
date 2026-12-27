//! Adaptive 48-theme GTK4 CSS for soberano-shot-rs (editor, toolbar, pin window).

use soberano_theme_style::{load_matugen_gtk_css, ThemeUiStyle};

pub fn build_css() -> String {
    let (st, texture) = ThemeUiStyle::resolve_for_app("shot", ".shot-shell", ".shot-toolbar");
    let colors = load_matugen_gtk_css();
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");

    let border_col = if st.neutral_shell_border {
        format!("alpha(@window_fg_color, {:.2})", st.shell_border_alpha)
    } else {
        format!("alpha(@accent_color, {:.2})", st.shell_border_alpha)
    };
    let shell_bg = format!("alpha(@window_bg_color, {:.2})", st.shell_bg_alpha);
    let bw = st.shell_bw;
    let shell_r = st.shell_radius;
    let card_r = st.card_radius;
    let ctrl_r = st.control_radius;
    let pill_r = st.pill_radius;
    let font = st.font_family;

    format!(
        "{colors}\n\
        window.shot-overlay, window.shot-overlay.background {{ background-color: transparent; }}\n\
        window.shot-editor, window.shot-editor.background {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
        }}\n\
        .shot-shell {{\n\
            background-color: {shell_bg};\n\
            border: {bw}px solid {border_col};\n\
            border-radius: {shell_r}px;\n\
            padding: 10px;\n\
        }}\n\
        .shot-toolbar {{\n\
            background-color: alpha(@card_bg_color, 0.85);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {card_r}px;\n\
            padding: 6px 10px;\n\
        }}\n\
        button.shot-tool {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.84);\n\
            padding: 5px 10px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        button.shot-tool:hover {{\n\
            background-image: none;\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.38);\n\
        }}\n\
        button.shot-tool.active {{\n\
            background-image: none;\n\
            background-color: alpha(@accent_color, 0.25);\n\
            border-color: @accent_color;\n\
            color: @accent_color;\n\
        }}\n\
        button.shot-primary {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            color: @accent_fg_color;\n\
            border: none;\n\
            border-radius: {pill_r}px;\n\
            padding: 6px 14px;\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
        }}\n\
        button.shot-primary:hover {{ background-image: none; opacity: 0.90; }}\n\
        .shot-status {{\n\
            color: alpha(@window_fg_color, 0.70);\n\
            font-size: 11.5px;\n\
            padding: 4px 8px;\n\
        }}\n\
        entry.shot-text-input {{\n\
            background-color: alpha(@window_bg_color, 0.92);\n\
            border: 1px solid @accent_color;\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 4px 10px;\n\
            font-size: 13px;\n\
        }}\n\
        .shot-pin-frame {{\n\
            border: 2px solid @accent_color;\n\
            border-radius: {card_r}px;\n\
            background-color: @window_bg_color;\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

/// Extracts Matugen `@accent_color` as (r, g, b) in 0..1 for Cairo overlay strokes.
pub fn active_accent_rgb() -> (f64, f64, f64) {
    let css = load_matugen_gtk_css();
    for line in css.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("@define-color accent_color") {
            if let Some(hex) = rest.trim().trim_end_matches(';').strip_prefix('#') {
                if hex.len() >= 6 {
                    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(140) as f64 / 255.0;
                    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(180) as f64 / 255.0;
                    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(232) as f64 / 255.0;
                    return (r, g, b);
                }
            }
        }
    }
    (0.55, 0.71, 0.91)
}
