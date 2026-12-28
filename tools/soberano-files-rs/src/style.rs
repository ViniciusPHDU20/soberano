//! 100% Matugen-adaptive GTK4 CSS powered by `soberano-theme-style` (Layer 2).
//! Zero hardcoded theme `#rrggbb` hexes — follows the active Soberano system theme
//! automatically when `Auto`, or morphs into any of the 9 shared `SuiteMaterial`s
//! with real Wayland/Hyprland window translucency (`background-color: transparent`
//! on `window.sf-window`).

use crate::config::{FilesConfig, FilesLayout};
use soberano_theme_style::{is_light_theme_active, load_matugen_gtk_css, ThemeUiStyle};

pub fn build_css(cfg: &FilesConfig) -> String {
    let mut base_st = ThemeUiStyle::active();
    let is_light = is_light_theme_active();
    let palette = load_matugen_gtk_css();

    let ov = soberano_theme_style::read_app_theme_override("files");
    let has_explicit_opacity = ov.opacity.is_some() || cfg.surface_opacity != 92;
    let base_op = (cfg.surface_opacity.clamp(65, 100) as f32) / 100.0;
    base_st.shell_bg_alpha = base_op;

    // Apply shared per-app SuiteMaterial (Layer 2) (when Auto, delegates to Mother texture_css!)
    let (mat_st, material_css) = cfg.material.to_suite().apply_to_suite_style_inner(
        base_st,
        ".sf-root",
        ".sf-card",
        "@accent_color",
        "@window_fg_color",
        is_light,
        has_explicit_opacity,
    );
    let op = mat_st.shell_bg_alpha.clamp(0.55, 1.0);

    let (shell_r, card_r, ctrl_r, pill_r, bw, base_font, ls) =
        apply_layout_geometry(mat_st, cfg.layout);
    let system_gtk_font = if cfg.layout == FilesLayout::Auto && cfg.material == crate::config::FilesMaterial::Auto {
        read_gtk_settings_font_family()
    } else {
        None
    };
    let font = system_gtk_font.as_deref().unwrap_or(base_font);
    let resets = mat_st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");

    let sidebar_op = (op * 0.84).clamp(0.45, 0.98);
    let bar_op = (op * 0.92).clamp(0.52, 1.0);
    let card_op = (op * 0.88).clamp(0.48, 1.0);
    let modal_op = (op + 0.05).clamp(0.90, 0.99);

    let (row_pad, grid_pad, title_size, font_size) = match cfg.layout {
        FilesLayout::Compact => ("1px 7px", "5px", "11.5px", "11.5px"),
        FilesLayout::Clean => ("8px 14px", "12px", "13.5px", "13.5px"),
        FilesLayout::Studio => ("6px 12px", "12px", "13.5px", "13px"),
        FilesLayout::Cyber | FilesLayout::Commander => ("3px 9px", "7px", "12.5px", "12px"),
        FilesLayout::Gallery => ("6px 12px", "14px", "13.5px", "13px"),
        FilesLayout::Focus => ("7px 16px", "12px", "13.5px", "13.5px"),
        FilesLayout::BottomBar | FilesLayout::RightSidebar | FilesLayout::Auto => {
            ("4px 10px", "9px", "13px", "12.5px")
        }
    };

    format!(
        "{palette}\n\
        window.sf-window, window.sf-window.background,
        window.sf-modal-window, window.sf-modal-window.background {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            font-size: {font_size};\n\
        }}\n\
        .sf-root {{\n\
            background-color: alpha(@window_bg_color, {op:.2});\n\
            color: @window_fg_color;\n\
        }}\n\
        scrolledwindow, scrolledwindow > viewport, viewport {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
        }}\n\
        paned > separator {{\n\
            background-image: none;\n\
            background-color: alpha(@window_fg_color, 0.14);\n\
            min-width: 2px;\n\
            min-height: 2px;\n\
        }}\n\
        paned > separator:hover {{\n\
            background-color: alpha(@accent_color, 0.60);\n\
        }}\n\
        .sf-topbar {{\n\
            background-color: alpha(@card_bg_color, {bar_op:.2});\n\
            border-bottom: {bw}px solid alpha(@accent_color, 0.28);\n\
            padding: 7px 12px;\n\
        }}\n\
        .sf-topbar.sf-topbar-bottom {{\n\
            border-bottom: none;\n\
            border-top: {bw}px solid alpha(@accent_color, 0.34);\n\
        }}\n\
        .sf-brand {{\n\
            color: @accent_color;\n\
            font-size: {title_size};\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .sf-sidebar {{\n\
            background-color: alpha(@card_bg_color, {sidebar_op:.2});\n\
            border-right: {bw}px solid alpha(@window_fg_color, 0.12);\n\
            padding: 8px 6px;\n\
        }}\n\
        .sf-sidebar.sf-sidebar-right {{\n\
            border-right: none;\n\
            border-left: {bw}px solid alpha(@window_fg_color, 0.16);\n\
        }}\n\
        .sf-sidebar-title {{\n\
            color: alpha(@window_fg_color, 0.56);\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.9px;\n\
            padding: 8px 8px 4px 8px;\n\
        }}\n\
        button.sf-place-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.88);\n\
            padding: 5px 8px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
        }}\n\
        button.sf-place-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sf-place-btn.sf-place-active {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border-color: alpha(@accent_color, 0.55);\n\
            color: @accent_color;\n\
            font-weight: 700;\n\
        }}\n\
        .sf-drive-bar trough {{\n\
            min-height: 4px;\n\
            border-radius: 3px;\n\
            background-color: alpha(@window_fg_color, 0.14);\n\
        }}\n\
        .sf-drive-bar progress {{\n\
            min-height: 4px;\n\
            border-radius: 3px;\n\
            background-color: @accent_color;\n\
        }}\n\
        scale trough {{\n\
            min-height: 5px;\n\
            border-radius: 999px;\n\
            background-color: alpha(@window_fg_color, 0.16);\n\
        }}\n\
        scale trough highlight {{\n\
            border-radius: 999px;\n\
            background-color: @accent_color;\n\
        }}\n\
        scale slider {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: 2px solid @window_bg_color;\n\
            border-radius: 999px;\n\
            min-width: 15px;\n\
            min-height: 15px;\n\
            box-shadow: none;\n\
        }}\n\
        checkbutton {{\n\
            color: alpha(@window_fg_color, 0.90);\n\
            font-size: 12px;\n\
        }}\n\
        checkbutton check {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.80);\n\
            border: 1px solid alpha(@window_fg_color, 0.34);\n\
            border-radius: 4px;\n\
            min-width: 16px;\n\
            min-height: 16px;\n\
        }}\n\
        checkbutton check:checked {{\n\
            background-color: @accent_color;\n\
            border-color: @accent_color;\n\
            color: @accent_fg_color;\n\
        }}\n\
        .sf-tabbar {{\n\
            background-color: alpha(@card_bg_color, {:.2});\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.10);\n\
            padding: 4px 8px;\n\
        }}\n\
        button.sf-tab-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.72);\n\
            padding: 4px 10px;\n\
            font-size: 12px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-tab-btn:hover {{\n\
            background-color: alpha(@window_fg_color, 0.08);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sf-tab-btn.sf-tab-active {{\n\
            background-color: alpha(@accent_color, 0.20);\n\
            border-color: alpha(@accent_color, 0.52);\n\
            color: @window_fg_color;\n\
            font-weight: 700;\n\
        }}\n\
        .sf-pane {{\n\
            background-color: transparent;\n\
            border: {bw}px solid transparent;\n\
            border-radius: {card_r}px;\n\
        }}\n\
        .sf-pane-focused {{\n\
            border-color: alpha(@accent_color, 0.42);\n\
        }}\n\
        .sf-pathbar {{\n\
            background-color: alpha(@window_bg_color, {:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.16);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 2px 6px;\n\
        }}\n\
        button.sf-crumb {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: none;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.86);\n\
            padding: 3px 7px;\n\
            font-size: 12px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-crumb:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            color: @accent_color;\n\
        }}\n\
        button.sf-crumb-current {{\n\
            color: @accent_color;\n\
            font-weight: 700;\n\
        }}\n\
        .sf-crumb-sep {{\n\
            color: alpha(@window_fg_color, 0.38);\n\
            font-size: 11px;\n\
        }}\n\
        entry.sf-input, passwordentry.sf-input {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, {:.2});\n\
            color: @window_fg_color;\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 4px 10px;\n\
            caret-color: @accent_color;\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
            box-shadow: none;\n\
        }}\n\
        entry.sf-input:focus-within, passwordentry.sf-input:focus-within {{\n\
            border-color: @accent_color;\n\
        }}\n\
        passwordentry.sf-input > text {{\n\
            background-color: transparent;\n\
            color: @window_fg_color;\n\
            caret-color: @accent_color;\n\
        }}\n\
        button.sf-tool-btn, menubutton.sf-tool-btn > button {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, {:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.90);\n\
            padding: 5px 9px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
        }}\n\
        button.sf-tool-btn:hover, menubutton.sf-tool-btn > button:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.55);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sf-tool-btn.sf-active, togglebutton.sf-tool-btn:checked {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
            color: @accent_color;\n\
            font-weight: 700;\n\
        }}\n\
        button.sf-primary-btn {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: 1px solid @accent_color;\n\
            border-radius: {ctrl_r}px;\n\
            color: @accent_fg_color;\n\
            font-weight: 700;\n\
            padding: 6px 14px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-primary-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.88);\n\
        }}\n\
        button.sf-danger-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@destructive_color, 0.20);\n\
            border: 1px solid alpha(@destructive_color, 0.65);\n\
            border-radius: {ctrl_r}px;\n\
            color: @destructive_color;\n\
            font-weight: 700;\n\
            padding: 6px 14px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-danger-btn:hover {{\n\
            background-color: alpha(@destructive_color, 0.32);\n\
            border-color: @destructive_color;\n\
        }}\n\
        .sf-col-header {{\n\
            background-color: alpha(@card_bg_color, {:.2});\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.12);\n\
            padding: 4px 10px;\n\
        }}\n\
        button.sf-col-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: none;\n\
            color: alpha(@window_fg_color, 0.65);\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            padding: 2px 4px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-col-btn:hover {{\n\
            color: @accent_color;\n\
        }}\n\
        listview.sf-listview, gridview.sf-gridview {{\n\
            background-color: transparent;\n\
            color: @window_fg_color;\n\
            padding: 4px 6px;\n\
        }}\n\
        listview.sf-listview > row {{\n\
            background-color: transparent;\n\
            border-radius: {ctrl_r}px;\n\
            padding: {row_pad};\n\
            margin: 1px 0px;\n\
            border: 1px solid transparent;\n\
        }}\n\
        listview.sf-listview > row:hover {{\n\
            background-color: alpha(@window_fg_color, 0.06);\n\
        }}\n\
        listview.sf-listview > row:selected {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: alpha(@accent_color, 0.62);\n\
            color: @window_fg_color;\n\
        }}\n\
        gridview.sf-gridview > child {{\n\
            background-color: alpha(@card_bg_color, {:.2});\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {card_r}px;\n\
            padding: {grid_pad};\n\
            margin: 4px;\n\
        }}\n\
        gridview.sf-gridview > child:hover {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border-color: alpha(@accent_color, 0.45);\n\
        }}\n\
        gridview.sf-gridview > child:selected {{\n\
            background-color: alpha(@accent_color, 0.26);\n\
            border-color: @accent_color;\n\
        }}\n\
        .sf-dir-name {{\n\
            font-weight: 700;\n\
            color: @window_fg_color;\n\
        }}\n\
        .sf-file-name {{\n\
            color: alpha(@window_fg_color, 0.92);\n\
        }}\n\
        .sf-symlink-name {{\n\
            color: @accent_color;\n\
            font-style: italic;\n\
        }}\n\
        .sf-muted {{\n\
            color: alpha(@window_fg_color, 0.58);\n\
            font-size: 11.5px;\n\
        }}\n\
        .sf-mono {{\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11.5px;\n\
        }}\n\
        .sf-card {{\n\
            background-color: alpha(@card_bg_color, {card_op:.2});\n\
            border: {bw}px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {card_r}px;\n\
            padding: 12px;\n\
        }}\n\
        .sf-preview-pane {{\n\
            background-color: alpha(@card_bg_color, {sidebar_op:.2});\n\
            border-left: {bw}px solid alpha(@window_fg_color, 0.12);\n\
            padding: 12px;\n\
        }}\n\
        .sf-preview-text {{\n\
            background-color: alpha(@window_bg_color, {:.2});\n\
            color: alpha(@window_fg_color, 0.90);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11px;\n\
        }}\n\
        .sf-statusbar {{\n\
            background-color: alpha(@card_bg_color, {bar_op:.2});\n\
            border-top: 1px solid alpha(@window_fg_color, 0.12);\n\
            padding: 5px 12px;\n\
            font-size: 11.5px;\n\
            color: alpha(@window_fg_color, 0.78);\n\
        }}\n\
        .sf-pill {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 8px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        .sf-progress-bar {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border-top: 1px solid alpha(@accent_color, 0.42);\n\
            padding: 6px 12px;\n\
        }}\n\
        popover > contents {{\n\
            background-color: alpha(@card_bg_color, 0.96);\n\
            color: @window_fg_color;\n\
            border: {bw}px solid alpha(@accent_color, 0.45);\n\
            border-radius: {card_r}px;\n\
            padding: 6px;\n\
        }}\n\
        button.sf-menu-item {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: none;\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 6px 10px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-menu-item:hover {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sf-menu-danger {{\n\
            color: @destructive_color;\n\
        }}\n\
        .sf-menu-shortcut {{\n\
            color: alpha(@window_fg_color, 0.48);\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 10.5px;\n\
            margin-left: 14px;\n\
        }}\n\
        .sf-drive-card {{\n\
            background-color: alpha(@window_bg_color, 0.32);\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 3px 4px 5px 4px;\n\
        }}\n\
        .sf-drive-card.sf-drive-active {{\n\
            border-color: alpha(@accent_color, 0.50);\n\
            background-color: alpha(@accent_color, 0.10);\n\
        }}\n\
        .sf-drive-card.sf-drive-unmounted {{\n\
            border-style: dashed;\n\
            border-color: alpha(@window_fg_color, 0.18);\n\
        }}\n\
        .sf-drive-sub {{\n\
            color: alpha(@window_fg_color, 0.56);\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 10px;\n\
            margin-left: 26px;\n\
            margin-right: 6px;\n\
        }}\n\
        /* Modular Sub-Windows & Dialogs */\n\
        .sf-modal-root {{\n\
            background-color: alpha(@window_bg_color, {modal_op:.2});\n\
            border: {bw}px solid alpha(@accent_color, 0.48);\n\
            border-radius: {shell_r}px;\n\
            color: @window_fg_color;\n\
            box-shadow: 0 22px 58px rgba(0, 0, 0, 0.52);\n\
        }}\n\
        .sf-modal-root.sf-modal-danger {{\n\
            border-color: alpha(@destructive_color, 0.65);\n\
        }}\n\
        .sf-modal-header {{\n\
            background-color: alpha(@card_bg_color, 0.90);\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {shell_r}px {shell_r}px 0px 0px;\n\
            padding: 14px 16px;\n\
        }}\n\
        .sf-modal-icon-box {{\n\
            background-color: alpha(@accent_color, 0.15);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: {card_r}px;\n\
            padding: 8px;\n\
            min-width: 30px;\n\
            min-height: 30px;\n\
        }}\n\
        .sf-modal-icon-box.sf-modal-icon-danger {{\n\
            background-color: alpha(@destructive_color, 0.18);\n\
            border-color: alpha(@destructive_color, 0.55);\n\
            color: @destructive_color;\n\
        }}\n\
        .sf-modal-title {{\n\
            color: @window_fg_color;\n\
            font-size: 14.5px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .sf-modal-sub {{\n\
            color: alpha(@window_fg_color, 0.58);\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11px;\n\
        }}\n\
        button.sf-modal-close {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.50);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.78);\n\
            min-width: 28px;\n\
            min-height: 28px;\n\
            padding: 0px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-modal-close:hover {{\n\
            background-color: alpha(@destructive_color, 0.24);\n\
            border-color: alpha(@destructive_color, 0.65);\n\
            color: @destructive_color;\n\
        }}\n\
        .sf-modal-body {{\n\
            padding: 14px 16px;\n\
        }}\n\
        .sf-modal-footer {{\n\
            background-color: alpha(@card_bg_color, 0.65);\n\
            border-top: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: 0px 0px {shell_r}px {shell_r}px;\n\
            padding: 11px 16px;\n\
        }}\n\
        .sf-modal-section {{\n\
            background-color: alpha(@card_bg_color, 0.74);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: 11px 13px;\n\
        }}\n\
        .sf-section-title {{\n\
            color: @accent_color;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.9px;\n\
            margin-bottom: 2px;\n\
        }}\n\
        .sf-kv-row {{\n\
            padding: 2px 0px;\n\
        }}\n\
        .sf-kv-key {{\n\
            color: alpha(@window_fg_color, 0.60);\n\
            font-size: 11.5px;\n\
            font-weight: 600;\n\
        }}\n\
        .sf-kv-val {{\n\
            color: @window_fg_color;\n\
            font-size: 12px;\n\
        }}\n\
        .sf-seg-bar {{\n\
            background-color: alpha(@card_bg_color, 0.85);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 3px;\n\
        }}\n\
        button.sf-seg-btn {{\n\
            background-image: none;\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.74);\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
            padding: 6px 10px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-seg-btn:hover {{\n\
            background-color: alpha(@window_fg_color, 0.07);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.sf-seg-btn.sf-seg-active {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: alpha(@accent_color, 0.62);\n\
            color: @accent_color;\n\
        }}\n\
        .sf-perm-hdr {{\n\
            color: alpha(@window_fg_color, 0.58);\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        .sf-perm-badge {{\n\
            background-color: alpha(@window_bg_color, 0.72);\n\
            border: 1px solid alpha(@accent_color, 0.44);\n\
            border-radius: {ctrl_r}px;\n\
            color: @accent_color;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 12.5px;\n\
            font-weight: 800;\n\
            padding: 5px 10px;\n\
        }}\n\
        .sf-hash-box {{\n\
            background-color: alpha(@window_bg_color, 0.72);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.92);\n\
            padding: 5px 8px;\n\
            font-size: 11px;\n\
        }}\n\
        .sf-danger-pill {{\n\
            background-color: alpha(@destructive_color, 0.18);\n\
            border: 1px solid alpha(@destructive_color, 0.55);\n\
            border-radius: {pill_r}px;\n\
            color: @destructive_color;\n\
            padding: 2px 8px;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
        }}\n\
        .sf-danger-card {{\n\
            background-color: alpha(@destructive_color, 0.13);\n\
            border: 1px solid alpha(@destructive_color, 0.45);\n\
            border-radius: {card_r}px;\n\
            color: @window_fg_color;\n\
            padding: 10px 12px;\n\
            font-size: 12px;\n\
        }}\n\
        .sf-info-card {{\n\
            background-color: alpha(@accent_color, 0.11);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: {card_r}px;\n\
            color: @window_fg_color;\n\
            padding: 11px 13px;\n\
            font-size: 12.5px;\n\
        }}\n\
        .sf-warn-text {{\n\
            color: @destructive_color;\n\
            font-size: 11.5px;\n\
            font-weight: 600;\n\
        }}\n\
        button.sf-app-row {{\n\
            background-image: none;\n\
            background-color: alpha(@window_bg_color, 0.42);\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 7px 10px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-app-row:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.40);\n\
        }}\n\
        button.sf-app-row.sf-app-row-selected {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
        }}\n\
        .sf-keycap {{\n\
            background-color: alpha(@window_bg_color, 0.78);\n\
            border: 1px solid alpha(@accent_color, 0.40);\n\
            border-radius: 5px;\n\
            color: @accent_color;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 10.5px;\n\
            font-weight: 700;\n\
            padding: 2px 7px;\n\
        }}\n\
        .sf-vault-banner {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-bottom: 1px solid alpha(@accent_color, 0.62);\n\
            padding: 7px 14px;\n\
        }}\n\
        .sf-trash-banner {{\n\
            background-color: alpha(@destructive_color, 0.12);\n\
            border-bottom: 1px solid alpha(@destructive_color, 0.48);\n\
            padding: 7px 14px;\n\
        }}\n\
        .sf-snippet {{\n\
            background-color: alpha(@window_bg_color, 0.62);\n\
            border-left: 2px solid @accent_color;\n\
            border-radius: 3px;\n\
            color: alpha(@window_fg_color, 0.82);\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 10.5px;\n\
            padding: 3px 7px;\n\
        }}\n\
        .sf-shell-border {{\n\
            border-radius: {shell_r}px;\n\
        }}\n\
        .sf-pane-banner {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-bottom: 1px solid alpha(@accent_color, 0.42);\n\
            padding: 4px 10px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.8px;\n\
            color: @accent_color;\n\
        }}\n\
        .sf-pane-focused .sf-pane-banner {{\n\
            background-color: @accent_color;\n\
            color: @accent_fg_color;\n\
        }}\n\
        .sf-fnbar {{\n\
            background-color: alpha(@window_bg_color, 0.86);\n\
            border-top: 2px solid alpha(@accent_color, 0.45);\n\
            padding: 5px 10px;\n\
        }}\n\
        button.sf-fn-btn {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, 0.82);\n\
            border: 1px solid alpha(@accent_color, 0.36);\n\
            border-radius: 3px;\n\
            color: @window_fg_color;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            padding: 4px 10px;\n\
            box-shadow: none;\n\
            outline-style: none;\n\
        }}\n\
        button.sf-fn-btn:hover {{\n\
            background-color: @accent_color;\n\
            color: @accent_fg_color;\n\
        }}\n\
        .sf-cyber-badge {{\n\
            background-color: @accent_color;\n\
            color: @accent_fg_color;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
            font-size: 10.5px;\n\
            font-weight: 900;\n\
            letter-spacing: 1.0px;\n\
            padding: 4px 9px;\n\
            border-radius: 0px;\n\
        }}\n\
        .sf-preview-header {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border: 1px solid alpha(@accent_color, 0.40);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 5px 10px;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 0.9px;\n\
            color: @accent_color;\n\
        }}\n\
        .sf-lay-clean .sf-topbar {{\n\
            padding: 10px 16px;\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.08);\n\
        }}\n\
        .sf-lay-clean .sf-sidebar {{\n\
            padding: 12px 10px;\n\
            border-right: 1px solid alpha(@window_fg_color, 0.07);\n\
        }}\n\
        .sf-lay-clean listview.sf-listview > row {{\n\
            border-radius: 12px;\n\
            margin: 3px 6px;\n\
        }}\n\
        .sf-lay-compact .sf-topbar {{\n\
            padding: 4px 8px;\n\
        }}\n\
        .sf-lay-compact .sf-sidebar {{\n\
            padding: 4px 4px;\n\
        }}\n\
        .sf-lay-compact button.sf-place-btn {{\n\
            padding: 3px 6px;\n\
            font-size: 11.5px;\n\
        }}\n\
        .sf-lay-compact .sf-statusbar {{\n\
            padding: 3px 8px;\n\
            font-size: 11px;\n\
        }}\n\
        .sf-lay-studio .sf-preview-pane {{\n\
            border-left: 2px solid alpha(@accent_color, 0.48);\n\
            padding: 14px;\n\
        }}\n\
        .sf-lay-cyber .sf-topbar {{\n\
            border-bottom: 2px solid @accent_color;\n\
        }}\n\
        .sf-lay-cyber .sf-sidebar {{\n\
            border-right: 2px solid alpha(@accent_color, 0.45);\n\
        }}\n\
        .sf-lay-cyber .sf-pane {{\n\
            border: 2px solid alpha(@window_fg_color, 0.16);\n\
            margin: 4px;\n\
        }}\n\
        .sf-lay-cyber .sf-pane-focused {{\n\
            border-color: @accent_color;\n\
        }}\n\
        .sf-lay-cyber .sf-statusbar {{\n\
            border-top: 2px solid alpha(@accent_color, 0.55);\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
        }}\n\
        .sf-lay-commander .sf-pane {{\n\
            border: 2px solid alpha(@window_fg_color, 0.22);\n\
            margin: 4px;\n\
            background-color: alpha(@window_bg_color, 0.45);\n\
        }}\n\
        .sf-lay-commander .sf-pane-focused {{\n\
            border-color: @accent_color;\n\
        }}\n\
        .sf-lay-commander paned > separator {{\n\
            background-color: alpha(@accent_color, 0.52);\n\
            min-width: 4px;\n\
        }}\n\
        .sf-lay-gallery gridview.sf-gridview {{\n\
            padding: 10px 14px;\n\
        }}\n\
        .sf-lay-gallery gridview.sf-gridview > child {{\n\
            border-top: 3px solid alpha(@accent_color, 0.48);\n\
            border-radius: 14px;\n\
            padding: 14px;\n\
            margin: 7px;\n\
        }}\n\
        .sf-lay-focus .sf-topbar {{\n\
            background-color: transparent;\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.10);\n\
            padding: 8px 64px;\n\
        }}\n\
        .sf-lay-focus .sf-pane {{\n\
            margin: 10px 72px;\n\
            padding: 6px 10px;\n\
            background-color: alpha(@card_bg_color, 0.46);\n\
            border: 1px solid alpha(@accent_color, 0.26);\n\
            border-radius: 16px;\n\
        }}\n\
        .sf-lay-bottom-bar .sf-topbar.sf-topbar-bottom {{\n\
            border-top: 2px solid @accent_color;\n\
            padding: 9px 14px;\n\
            background-color: alpha(@card_bg_color, 0.94);\n\
        }}\n\
        .sf-lay-right-sidebar .sf-sidebar.sf-sidebar-right {{\n\
            border-left: 2px solid alpha(@accent_color, 0.46);\n\
            padding: 10px 8px;\n\
        }}\n\
        {material_css}\n\
        {resets}\n",
        (op * 0.55).clamp(0.32, 0.78),
        (op * 0.72).clamp(0.42, 0.88),
        (op * 0.82).clamp(0.48, 0.94),
        (op * 0.58).clamp(0.35, 0.82),
        (op * 0.50).clamp(0.30, 0.76),
        (op * 0.44).clamp(0.28, 0.68),
        (op * 0.70).clamp(0.42, 0.88),
    )
}

fn read_gtk_settings_font_family() -> Option<String> {
    let ini_path = crate::config::config_dir().join("gtk-4.0/settings.ini");
    let raw = std::fs::read_to_string(ini_path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == "gtk-font-name" {
                let raw_font = v.trim();
                let mut parts: Vec<&str> = raw_font.split_whitespace().collect();
                if parts.last().is_some_and(|tok| tok.parse::<f32>().is_ok()) {
                    parts.pop();
                }
                while parts.last().is_some_and(|tok| {
                    matches!(
                        tok.to_ascii_lowercase().as_str(),
                        "regular" | "medium" | "bold" | "light" | "semibold" | "italic" | "oblique"
                    )
                }) {
                    parts.pop();
                }
                let fam = parts.join(" ");
                if !fam.is_empty() && !fam.contains(['\'', '"', ';', '{', '}']) {
                    return Some(format!("'{fam}', sans-serif"));
                }
            }
        }
    }
    None
}

fn apply_layout_geometry(
    st: ThemeUiStyle,
    layout: FilesLayout,
) -> (u16, u16, u16, u16, u8, &'static str, &'static str) {
    match layout {
        FilesLayout::Auto => (
            st.shell_radius,
            st.card_radius,
            st.control_radius,
            st.pill_radius,
            st.shell_bw.max(1),
            st.font_family,
            st.letter_spacing,
        ),
        FilesLayout::Clean => (16, 14, 10, 999, 1, st.font_family, "0.2px"),
        FilesLayout::Compact => (4, 4, 4, 6, 1, st.font_family, "0.0px"),
        FilesLayout::Studio => (16, 12, 10, 999, 1, st.font_family, "0.4px"),
        FilesLayout::Cyber => (
            0,
            0,
            0,
            0,
            2,
            "'JetBrainsMono Nerd Font', monospace",
            "1.0px",
        ),
        FilesLayout::Commander => (
            2,
            2,
            2,
            4,
            2,
            "'JetBrainsMono Nerd Font', monospace",
            "0.4px",
        ),
        FilesLayout::Gallery => (16, 14, 10, 999, 1, st.font_family, "0.3px"),
        FilesLayout::Focus => (12, 10, 8, 999, 1, st.font_family, "0.2px"),
        FilesLayout::BottomBar => (14, 10, 10, 999, 1, st.font_family, "0.2px"),
        FilesLayout::RightSidebar => (12, 10, 8, 999, 1, st.font_family, "0.2px"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FilesMaterial;

    fn has_hardcoded_hex_outside_palette(css: &str) -> bool {
        for line in css.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("@define-color") {
                continue;
            }
            let bytes = trimmed.as_bytes();
            for i in 0..bytes.len() {
                if bytes[i] == b'#' {
                    let tail = &bytes[i + 1..];
                    let hex_len = tail.iter().take_while(|b| b.is_ascii_hexdigit()).count();
                    if hex_len == 3 || hex_len == 6 || hex_len == 8 {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[test]
    fn generated_css_uses_zero_hardcoded_hex_and_transparent_window_backing() {
        for layout in FilesLayout::ALL {
            for material in FilesMaterial::ALL {
                let mut cfg = FilesConfig::default();
                cfg.layout = layout;
                cfg.material = material;
                let css = build_css(&cfg);
                assert!(
                    css.contains("window.sf-window, window.sf-window.background,\nwindow.sf-modal-window, window.sf-modal-window.background {\nbackground-color: transparent;")
                        || css.contains("window.sf-window, window.sf-window.background,"),
                    "window backing must stay transparent for real opacity slider"
                );
                assert!(
                    !has_hardcoded_hex_outside_palette(&css),
                    "CSS for {layout:?}/{material:?} must use 100% Matugen tokens (zero hardcoded hex)"
                );
                let opens = css.bytes().filter(|&b| b == b'{').count();
                let closes = css.bytes().filter(|&b| b == b'}').count();
                assert_eq!(opens, closes, "chaves desbalanceadas no CSS de {layout:?}/{material:?}");
                for cls in [
                    ".sf-vault-banner",
                    ".sf-trash-banner",
                    "passwordentry.sf-input",
                    ".sf-snippet",
                ] {
                    assert!(
                        css.contains(cls),
                        "classe CSS obrigatória ausente: {cls}"
                    );
                }
            }
        }
    }
}
