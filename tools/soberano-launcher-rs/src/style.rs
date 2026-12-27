//! Adaptive 48-theme + 20-layout + 11-material GTK4 CSS generator for soberano-launcher-rs.
//! Zero hardcoded theme hex colors: 100% driven by Matugen tokens + `soberano-theme-style`.

use soberano_theme_style::{
    load_matugen_gtk_css, LauncherLayout, LauncherMaterial, ThemeUiStyle,
};

pub fn build_css(layout: LauncherLayout, material: Option<LauncherMaterial>) -> String {
    let base = ThemeUiStyle::active();
    let colors = load_matugen_gtk_css();
    let (st, texture) = match material {
        Some(mat) => mat.apply_to_style(base, ".launcher-shell", ".launcher-row"),
        None => (
            base,
            base.texture_css(".launcher-shell", ".launcher-row"),
        ),
    };
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");

    let border_col = if st.neutral_shell_border {
        format!("alpha(@window_fg_color, {:.2})", st.shell_border_alpha)
    } else {
        format!("alpha(@accent_color, {:.2})", st.shell_border_alpha)
    };

    let shell_bg = format!("alpha(@window_bg_color, {:.2})", st.shell_bg_alpha);
    let shell_bw = st.shell_bw;
    let shell_r = st.shell_radius;
    let card_r = st.card_radius;
    let ctrl_r = st.control_radius;
    let pill_r = st.pill_radius;
    let thumb_r = st.thumb_radius;
    let font = st.font_family;
    let ls = st.letter_spacing;

    let backdrop_alpha = match layout {
        LauncherLayout::GnomeGrid => "0.78",
        LauncherLayout::CommandBar | LauncherLayout::BottomStrip => "0.18",
        LauncherLayout::CornerPad | LauncherLayout::DynamicIsland => "0.22",
        LauncherLayout::StartTray | LauncherLayout::DockRail | LauncherLayout::RightSheet => "0.26",
        LauncherLayout::AndroidDrawer | LauncherLayout::DualShelf => "0.34",
        LauncherLayout::CategoryHub | LauncherLayout::TacticalHud => "0.44",
        LauncherLayout::TerminalDeck => "0.46",
        LauncherLayout::StageHero => "0.48",
        LauncherLayout::RadialOrbit => "0.60",
        LauncherLayout::ArcadeStrip => "0.68",
        LauncherLayout::HaloSearch => "0.72",
        _ => "0.42",
    };

    format!(
        "{colors}\n\
        window, window.background {{ background-color: transparent; }}\n\
        .launcher-backdrop {{ background-color: rgba(0, 0, 0, {backdrop_alpha}); }}\n\
        .launcher-shell {{\n\
            background-color: {shell_bg};\n\
            border: {shell_bw}px solid {border_col};\n\
            border-radius: {shell_r}px;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            padding: 14px;\n\
        }}\n\
        /* Layout-specific shell structural geometry */\n\
        .launcher-shell.layout-spotlight {{\n\
            padding: 14px;\n\
        }}\n\
        .launcher-shell.layout-gnome-grid {{\n\
            background-color: alpha(@window_bg_color, 0.84);\n\
            border: none;\n\
            border-radius: 0px;\n\
            box-shadow: none;\n\
            padding: 36px 56px 28px 56px;\n\
        }}\n\
        .launcher-shell.layout-start-tray {{\n\
            padding: 0px;\n\
        }}\n\
        .launcher-shell.layout-android-drawer {{\n\
            border-radius: 26px 26px 0px 0px;\n\
            border-bottom: none;\n\
            padding: 12px 22px 16px 22px;\n\
        }}\n\
        .launcher-shell.layout-split-inspector {{\n\
            padding: 16px;\n\
        }}\n\
        .launcher-shell.layout-dock-rail {{\n\
            border-radius: 0px;\n\
            border-left: none;\n\
            border-top: none;\n\
            border-bottom: none;\n\
            padding: 18px 14px;\n\
        }}\n\
        .launcher-shell.layout-command-bar {{\n\
            border-radius: 0px;\n\
            border-left: none;\n\
            border-right: none;\n\
            border-top: none;\n\
            padding: 10px 24px 12px 24px;\n\
        }}\n\
        .launcher-shell.layout-bento-deck {{\n\
            padding: 16px;\n\
        }}\n\
        .launcher-shell.layout-terminal-deck {{\n\
            border-radius: 8px;\n\
            padding: 0px;\n\
            font-family: 'JetBrainsMono Nerd Font', 'Symbols Nerd Font', monospace;\n\
            box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);\n\
        }}\n\
        .term-titlebar {{\n\
            background-color: alpha(@window_fg_color, 0.09);\n\
            border-bottom: 1px solid alpha(@window_fg_color, 0.14);\n\
            padding: 8px 12px;\n\
            border-radius: 8px 8px 0px 0px;\n\
        }}\n\
        .term-dot {{\n\
            min-width: 9px;\n\
            min-height: 9px;\n\
            border-radius: 999px;\n\
            background-color: alpha(@window_fg_color, 0.26);\n\
        }}\n\
        .term-dot-active {{ background-color: @accent_color; }}\n\
        .term-title {{\n\
            color: alpha(@window_fg_color, 0.66);\n\
            font-size: 11px;\n\
            letter-spacing: 0.4px;\n\
        }}\n\
        .term-index {{\n\
            color: alpha(@accent_color, 0.85);\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            min-width: 20px;\n\
        }}\n\
        .layout-terminal-deck .launcher-header {{ margin: 12px 14px 8px 14px; }}\n\
        .layout-terminal-deck .launcher-tabs {{ margin: 0px 14px 8px 14px; }}\n\
        .layout-terminal-deck .launcher-search-box {{\n\
            background-color: transparent;\n\
            border: none;\n\
            border-bottom: 1px solid alpha(@accent_color, 0.38);\n\
            border-radius: 0px;\n\
            padding: 4px 2px;\n\
        }}\n\
        .layout-terminal-deck .launcher-search-box:focus-within {{\n\
            border-bottom-color: @accent_color;\n\
        }}\n\
        .layout-terminal-deck entry.launcher-entry {{ font-size: 14px; }}\n\
        .layout-terminal-deck .calc-banner {{ margin: 4px 14px; border-radius: 4px; }}\n\
        .layout-terminal-deck list.launcher-list {{ margin: 0px 14px; }}\n\
        .layout-terminal-deck .launcher-row {{\n\
            background-color: transparent;\n\
            border: none;\n\
            border-left: 2px solid transparent;\n\
            border-radius: 0px;\n\
            padding: 7px 10px;\n\
        }}\n\
        .layout-terminal-deck list.launcher-list > row:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.10);\n\
            border-left-color: alpha(@accent_color, 0.50);\n\
        }}\n\
        .layout-terminal-deck list.launcher-list > row:selected .launcher-row,\n\
        .layout-terminal-deck list.launcher-list > row:selected:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-left-color: @accent_color;\n\
        }}\n\
        .layout-terminal-deck .launcher-footer {{\n\
            margin: 8px 14px 10px 14px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
        }}\n\
        .launcher-shell.layout-corner-pad {{\n\
            padding: 12px;\n\
            box-shadow: 0 18px 46px rgba(0, 0, 0, 0.44);\n\
        }}\n\
        .layout-corner-pad .launcher-header {{ margin-bottom: 6px; }}\n\
        .layout-corner-pad .launcher-tabs {{ margin-top: 4px; margin-bottom: 6px; }}\n\
        .layout-corner-pad button.mode-pill {{ padding: 3px 9px; font-size: 10px; }}\n\
        .layout-corner-pad .launcher-footer {{ margin-top: 5px; padding-top: 4px; font-size: 10px; }}\n\
        .layout-corner-pad .grid-tile {{ padding: 8px 6px; }}\n\
        .launcher-shell.layout-right-sheet {{\n\
            border-radius: 0px;\n\
            border-right: none;\n\
            border-top: none;\n\
            border-bottom: none;\n\
            border-left: 1px solid alpha(@window_fg_color, 0.18);\n\
            padding: 18px 14px;\n\
            box-shadow: -18px 0 48px rgba(0, 0, 0, 0.42);\n\
        }}\n\
        .layout-right-sheet .launcher-row {{ padding: 7px 11px; }}\n\
        .launcher-shell.layout-halo-search {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            border-radius: 0px;\n\
            box-shadow: none;\n\
            padding: 0px;\n\
        }}\n\
        .layout-halo-search .launcher-search-box {{\n\
            background-color: alpha(@window_bg_color, 0.88);\n\
            border: 2px solid alpha(@accent_color, 0.55);\n\
            border-radius: 999px;\n\
            padding: 14px 22px;\n\
            box-shadow: 0 14px 44px rgba(0, 0, 0, 0.42);\n\
        }}\n\
        .layout-halo-search .launcher-search-box:focus-within {{ border-color: @accent_color; }}\n\
        .layout-halo-search .launcher-prompt {{ font-size: 22px; margin-right: 12px; }}\n\
        .layout-halo-search entry.launcher-entry {{ font-size: 22px; min-height: 34px; }}\n\
        .layout-halo-search .launcher-tabs {{ margin-top: 14px; margin-bottom: 12px; }}\n\
        .layout-halo-search .launcher-row {{\n\
            background-color: alpha(@window_bg_color, 0.72);\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: 999px;\n\
            padding: 10px 18px;\n\
        }}\n\
        .layout-halo-search list.launcher-list > row:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: alpha(@accent_color, 0.55);\n\
        }}\n\
        .layout-halo-search list.launcher-list > row:selected .launcher-row,\n\
        .layout-halo-search list.launcher-list > row:selected:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.28);\n\
            border-color: @accent_color;\n\
        }}\n\
        .layout-halo-search .launcher-footer {{ border-top: none; }}\n\
        .layout-halo-search .calc-banner {{ border-radius: 999px; }}\n\
        .launcher-shell.layout-stage-hero {{ padding: 16px; }}\n\
        .stage-hero-pane {{\n\
            background-color: alpha(@card_bg_color, 0.62);\n\
            border: 1px solid alpha(@accent_color, 0.34);\n\
            border-radius: {card_r}px;\n\
            padding: 14px 16px;\n\
            margin-bottom: 10px;\n\
        }}\n\
        .stage-hero-pane .inspector-icon-box {{ padding: 12px; margin-bottom: 0px; min-width: 64px; }}\n\
        .stage-hero-pane .inspector-title {{ font-size: 20px; }}\n\
        .stage-hero-pane .inspector-desc {{ font-size: 12.5px; }}\n\
        .stage-hero-pane .inspector-meta {{\n\
            background-color: transparent;\n\
            border: none;\n\
            padding: 2px 0px;\n\
        }}\n\
        /* Category Hub (KDE/Pop!_OS category rail + 4-col grid) */\n\
        .launcher-shell.layout-category-hub {{\n\
            padding: 0px;\n\
        }}\n\
        .cat-sidebar {{\n\
            background-color: alpha(@card_bg_color, 0.50);\n\
            border-right: 1px solid alpha(@window_fg_color, 0.12);\n\
            padding: 14px 10px;\n\
        }}\n\
        button.cat-nav-btn {{\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.78);\n\
            padding: 7px 10px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        button.cat-nav-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.cat-nav-btn.active {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: alpha(@accent_color, 0.76);\n\
            color: @accent_color;\n\
        }}\n\
        /* Dual Shelf (Win11/SteamOS bottom-center 3-tier shelf) */\n\
        .launcher-shell.layout-dual-shelf {{\n\
            padding: 16px 18px 12px 18px;\n\
            border-radius: 20px;\n\
        }}\n\
        .shelf-bottom-bar {{\n\
            margin-top: 8px;\n\
            padding-top: 8px;\n\
            border-top: 1px solid alpha(@window_fg_color, 0.12);\n\
        }}\n\
        .shelf-user-chip {{\n\
            background-color: alpha(@card_bg_color, 0.60);\n\
            border: 1px solid alpha(@accent_color, 0.28);\n\
            border-radius: 999px;\n\
            padding: 4px 12px;\n\
            font-size: 11.5px;\n\
            font-weight: 700;\n\
            color: @window_fg_color;\n\
        }}\n\
        button.shelf-icon-btn {{\n\
            background-color: alpha(@card_bg_color, 0.56);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: 999px;\n\
            color: alpha(@window_fg_color, 0.85);\n\
            padding: 4px 11px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        button.shelf-icon-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
            color: @accent_color;\n\
        }}\n\
        button.shelf-pin-card {{\n\
            background-color: alpha(@card_bg_color, 0.52);\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 8px;\n\
        }}\n\
        button.shelf-pin-card:hover {{\n\
            background-color: alpha(@accent_color, 0.20);\n\
            border-color: @accent_color;\n\
        }}\n\
        /* Dynamic Island (top-center capsule expanding into 5-col icon ribbon) */\n\
        .launcher-shell.layout-dynamic-island {{\n\
            border-radius: 28px;\n\
            padding: 12px 18px 14px 18px;\n\
            box-shadow: 0 22px 58px rgba(0, 0, 0, 0.58);\n\
        }}\n\
        .island-pulse-dot {{\n\
            min-width: 10px;\n\
            min-height: 10px;\n\
            border-radius: 999px;\n\
            background-color: @accent_color;\n\
            margin-right: 4px;\n\
        }}\n\
        .layout-dynamic-island .launcher-search-box {{\n\
            border-radius: 999px;\n\
            padding: 5px 16px;\n\
        }}\n\
        .layout-dynamic-island .grid-tile {{\n\
            border-radius: 18px;\n\
            padding: 10px 8px;\n\
        }}\n\
        /* Arcade Strip (panoramic console letterbox band) */\n\
        .launcher-shell.layout-arcade-strip {{\n\
            border-radius: 0px;\n\
            border-left: none;\n\
            border-right: none;\n\
            border-top: 2px solid alpha(@accent_color, 0.65);\n\
            border-bottom: 2px solid alpha(@accent_color, 0.65);\n\
            padding: 22px 54px 18px 54px;\n\
        }}\n\
        .layout-arcade-strip .stage-hero-pane {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border: 1px solid alpha(@accent_color, 0.52);\n\
            padding: 14px 20px;\n\
            margin-bottom: 14px;\n\
        }}\n\
        .grid-tile.arcade-tile {{\n\
            padding: 16px 12px;\n\
            min-height: 112px;\n\
        }}\n\
        /* Radial Orbit (concentric Cairo orbital rings + circular medallions) */\n\
        .launcher-shell.layout-radial-orbit {{\n\
            border-radius: 36px;\n\
            padding: 20px 24px 16px 24px;\n\
        }}\n\
        .layout-radial-orbit .launcher-search-box {{\n\
            border-radius: 999px;\n\
            border: 2px solid alpha(@accent_color, 0.68);\n\
            padding: 8px 20px;\n\
        }}\n\
        .grid-tile.radial-tile {{\n\
            border-radius: 26px;\n\
            padding: 12px 10px;\n\
        }}\n\
        .radial-icon-ring {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-radius: 999px;\n\
            padding: 10px;\n\
        }}\n\
        /* Tactical HUD (live /proc telemetry header + numbered command grid) */\n\
        .launcher-shell.layout-tactical-hud {{\n\
            border-radius: 4px;\n\
            padding: 0px;\n\
            font-family: 'JetBrainsMono Nerd Font', 'Symbols Nerd Font', monospace;\n\
        }}\n\
        .tac-header {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-bottom: 1px solid alpha(@accent_color, 0.48);\n\
            padding: 8px 14px;\n\
        }}\n\
        .tac-brand {{\n\
            color: @accent_color;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            letter-spacing: 1.4px;\n\
        }}\n\
        .tac-chip {{\n\
            background-color: alpha(@window_bg_color, 0.62);\n\
            border: 1px solid alpha(@accent_color, 0.34);\n\
            border-radius: 2px;\n\
            color: alpha(@window_fg_color, 0.88);\n\
            padding: 2px 8px;\n\
            font-size: 10.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .tac-body {{\n\
            padding: 12px 14px 10px 14px;\n\
        }}\n\
        /* Bottom Strip (compact horizontal strip anchored to bottom edge) */\n\
        .launcher-shell.layout-bottom-strip {{\n\
            border-radius: 0px;\n\
            border-left: none;\n\
            border-right: none;\n\
            border-bottom: none;\n\
            padding: 10px 24px 12px 24px;\n\
        }}\n\
        .drawer-handle {{\n\
            background-color: alpha(@window_fg_color, 0.28);\n\
            border-radius: 999px;\n\
            min-width: 56px;\n\
            min-height: 5px;\n\
            margin-bottom: 10px;\n\
        }}\n\
        .launcher-header {{ margin-bottom: 10px; }}\n\
        .launcher-search-box {{\n\
            background-color: alpha(@card_bg_color, 0.85);\n\
            border: 1px solid alpha(@accent_color, 0.38);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 6px 14px;\n\
        }}\n\
        .launcher-search-box:focus-within {{\n\
            border-color: alpha(@accent_color, 0.92);\n\
        }}\n\
        .launcher-shell.layout-gnome-grid .launcher-search-box {{\n\
            border-radius: 999px;\n\
            padding: 8px 20px;\n\
        }}\n\
        .launcher-prompt {{\n\
            color: @accent_color;\n\
            font-weight: 700;\n\
            font-size: 13px;\n\
            letter-spacing: {ls};\n\
            margin-right: 8px;\n\
        }}\n\
        entry.launcher-entry {{\n\
            background: transparent;\n\
            border: none;\n\
            box-shadow: none;\n\
            color: @window_fg_color;\n\
            font-size: 15px;\n\
            font-weight: 500;\n\
            min-height: 28px;\n\
        }}\n\
        .launcher-tabs {{ margin-top: 8px; margin-bottom: 8px; }}\n\
        button.mode-pill {{\n\
            background-color: alpha(@card_bg_color, 0.55);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {pill_r}px;\n\
            color: alpha(@window_fg_color, 0.78);\n\
            padding: 4px 12px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            letter-spacing: {ls};\n\
        }}\n\
        button.mode-pill:hover {{\n\
            background-color: alpha(@accent_color, 0.16);\n\
            border-color: alpha(@accent_color, 0.45);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.mode-pill.active {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
            color: @accent_color;\n\
        }}\n\
        button.danger-pill {{\n\
            background-color: alpha(@destructive_color, 0.14);\n\
            border: 1px solid alpha(@destructive_color, 0.45);\n\
            border-radius: {pill_r}px;\n\
            color: @destructive_color;\n\
            padding: 4px 10px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        button.danger-pill:hover {{ background-color: alpha(@destructive_color, 0.26); }}\n\
        button.gnome-close-btn {{\n\
            background-color: alpha(@card_bg_color, 0.65);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: 999px;\n\
            color: alpha(@window_fg_color, 0.80);\n\
            min-width: 32px;\n\
            min-height: 32px;\n\
            padding: 0px;\n\
            font-weight: 700;\n\
        }}\n\
        button.gnome-close-btn:hover {{\n\
            background-color: alpha(@destructive_color, 0.24);\n\
            border-color: @destructive_color;\n\
            color: @destructive_color;\n\
        }}\n\
        /* Start Tray (Kickoff) sidebar */\n\
        .start-sidebar {{\n\
            background-color: alpha(@card_bg_color, 0.48);\n\
            border-right: 1px solid alpha(@window_fg_color, 0.12);\n\
            padding: 14px 10px;\n\
        }}\n\
        .start-main-pane {{\n\
            padding: 14px 16px;\n\
        }}\n\
        .start-brand {{\n\
            color: @accent_color;\n\
            font-size: 11px;\n\
            font-weight: 800;\n\
            letter-spacing: 1.4px;\n\
            margin-bottom: 6px;\n\
            padding: 2px 6px;\n\
        }}\n\
        button.start-nav-btn {{\n\
            background-color: transparent;\n\
            border: 1px solid transparent;\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.80);\n\
            padding: 8px 10px;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        button.start-nav-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            color: @window_fg_color;\n\
        }}\n\
        button.start-nav-btn.active {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border-color: alpha(@accent_color, 0.72);\n\
            color: @accent_color;\n\
        }}\n\
        button.start-action-btn {{\n\
            background-color: alpha(@window_bg_color, 0.45);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {ctrl_r}px;\n\
            color: alpha(@window_fg_color, 0.78);\n\
            padding: 6px 10px;\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
        }}\n\
        button.start-action-btn:hover {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border-color: alpha(@accent_color, 0.50);\n\
            color: @window_fg_color;\n\
        }}\n\
        /* Split Inspector right panel */\n\
        .inspector-pane {{\n\
            background-color: alpha(@card_bg_color, 0.56);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: 18px 16px;\n\
            margin-left: 12px;\n\
        }}\n\
        .inspector-icon-box {{\n\
            background-color: alpha(@window_bg_color, 0.55);\n\
            border: 1px solid alpha(@accent_color, 0.28);\n\
            border-radius: {card_r}px;\n\
            padding: 14px;\n\
            margin-bottom: 8px;\n\
        }}\n\
        .inspector-title {{\n\
            color: @window_fg_color;\n\
            font-size: 16px;\n\
            font-weight: 800;\n\
        }}\n\
        .inspector-desc {{\n\
            color: alpha(@window_fg_color, 0.72);\n\
            font-size: 12px;\n\
        }}\n\
        .inspector-meta {{\n\
            background-color: alpha(@window_bg_color, 0.55);\n\
            border: 1px solid alpha(@window_fg_color, 0.10);\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 10px;\n\
            color: alpha(@window_fg_color, 0.68);\n\
            font-size: 11px;\n\
        }}\n\
        button.inspector-launch-btn {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            color: @accent_fg_color;\n\
            border: none;\n\
            border-radius: {ctrl_r}px;\n\
            padding: 8px 14px;\n\
            font-size: 12px;\n\
            font-weight: 800;\n\
            box-shadow: none;\n\
        }}\n\
        button.inspector-launch-btn:hover {{\n\
            background-image: none;\n\
            background-color: alpha(@accent_color, 0.86);\n\
        }}\n\
        /* Bento Deck frecency top strip */\n\
        .bento-section-lbl {{\n\
            color: alpha(@window_fg_color, 0.58);\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
            letter-spacing: 1.1px;\n\
            margin-top: 2px;\n\
            margin-bottom: 4px;\n\
        }}\n\
        button.bento-hero-card {{\n\
            background-color: alpha(@card_bg_color, 0.66);\n\
            border: 1px solid alpha(@accent_color, 0.30);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        button.bento-hero-card:hover {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border-color: @accent_color;\n\
        }}\n\
        /* FlowBox Grid Tiles (Gnome Grid, Android Drawer, StartTray, Bento, CommandBar) */\n\
        flowbox.launcher-grid {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            box-shadow: none;\n\
        }}\n\
        flowbox.launcher-grid flowboxchild,\n\
        flowbox.launcher-grid flowboxchild:hover,\n\
        flowbox.launcher-grid flowboxchild:active,\n\
        flowbox.launcher-grid flowboxchild:focus,\n\
        flowbox.launcher-grid flowboxchild:focus-visible,\n\
        flowbox.launcher-grid flowboxchild:selected,\n\
        flowbox.launcher-grid flowboxchild:selected:hover,\n\
        flowbox.launcher-grid flowboxchild:selected:focus,\n\
        flowbox.launcher-grid flowboxchild:selected:active {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            box-shadow: none;\n\
            border-radius: {card_r}px;\n\
            padding: 0px;\n\
            outline: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
        }}\n\
        .grid-tile {{\n\
            background-color: alpha(@card_bg_color, 0.44);\n\
            border: 1px solid alpha(@window_fg_color, 0.09);\n\
            border-radius: {card_r}px;\n\
            padding: 12px 10px;\n\
        }}\n\
        .grid-tile.compact-tile {{\n\
            padding: 8px 10px;\n\
        }}\n\
        .grid-tile.cmd-pill-tile {{\n\
            padding: 5px 11px;\n\
            border-radius: {pill_r}px;\n\
        }}\n\
        flowbox.launcher-grid flowboxchild:hover .grid-tile {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.42);\n\
        }}\n\
        flowbox.launcher-grid flowboxchild:selected .grid-tile,\n\
        flowbox.launcher-grid flowboxchild:selected:hover .grid-tile {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border-color: @accent_color;\n\
        }}\n\
        .grid-tile-title {{\n\
            color: @window_fg_color;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        .calc-banner {{\n\
            background-color: alpha(@accent_color, 0.15);\n\
            border: 1px solid alpha(@accent_color, 0.60);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 14px;\n\
            margin-bottom: 8px;\n\
        }}\n\
        .calc-big-value {{\n\
            color: @accent_color;\n\
            font-size: 26px;\n\
            font-weight: 800;\n\
        }}\n\
        .calc-inline-value {{\n\
            color: @accent_color;\n\
            font-size: 19px;\n\
            font-weight: 800;\n\
        }}\n\
        .calc-base-pill {{\n\
            background-color: alpha(@window_bg_color, 0.65);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {pill_r}px;\n\
            padding: 2px 8px;\n\
            font-size: 11px;\n\
            color: alpha(@window_fg_color, 0.85);\n\
        }}\n\
        list.launcher-list {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            box-shadow: none;\n\
        }}\n\
        list.launcher-list > row,\n\
        list.launcher-list > row:hover,\n\
        list.launcher-list > row:active,\n\
        list.launcher-list > row:focus,\n\
        list.launcher-list > row:focus-visible,\n\
        list.launcher-list > row:selected,\n\
        list.launcher-list > row:selected:hover,\n\
        list.launcher-list > row:selected:focus,\n\
        list.launcher-list > row:selected:active,\n\
        list.launcher-list > row.activatable,\n\
        list.launcher-list > row.activatable:hover,\n\
        list.launcher-list > row.activatable:active,\n\
        list.launcher-list > row.activatable:selected,\n\
        list.launcher-list > row.activatable:selected:hover,\n\
        list.launcher-list > row.activatable:selected:focus {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            box-shadow: none;\n\
            outline: none;\n\
            outline-width: 0px;\n\
            outline-color: transparent;\n\
            padding: 2px 0;\n\
            border-radius: 0px;\n\
        }}\n\
        .launcher-row {{\n\
            background-color: alpha(@card_bg_color, 0.42);\n\
            border: 1px solid alpha(@window_fg_color, 0.08);\n\
            border-radius: {card_r}px;\n\
            padding: 8px 12px;\n\
        }}\n\
        list.launcher-list > row:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.12);\n\
            border-color: alpha(@accent_color, 0.35);\n\
        }}\n\
        list.launcher-list > row:selected .launcher-row,\n\
        list.launcher-list > row:selected:hover .launcher-row {{\n\
            background-color: alpha(@accent_color, 0.22);\n\
            border-color: @accent_color;\n\
        }}\n\
        .row-title {{\n\
            color: @window_fg_color;\n\
            font-size: 13.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .row-sub {{\n\
            color: alpha(@window_fg_color, 0.64);\n\
            font-size: 11.5px;\n\
        }}\n\
        .row-badge {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.40);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 8px;\n\
            font-size: 10.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .clip-thumb {{\n\
            border-radius: {thumb_r}px;\n\
            border: 1px solid alpha(@window_fg_color, 0.22);\n\
        }}\n\
        .clip-swatch {{\n\
            border-radius: {pill_r}px;\n\
            border: 1px solid alpha(@window_fg_color, 0.35);\n\
            min-width: 28px;\n\
            min-height: 28px;\n\
        }}\n\
        .launcher-footer {{\n\
            margin-top: 8px;\n\
            padding-top: 6px;\n\
            border-top: 1px solid alpha(@window_fg_color, 0.10);\n\
            color: alpha(@window_fg_color, 0.58);\n\
            font-size: 11px;\n\
        }}\n\
        .empty-hint {{\n\
            color: alpha(@window_fg_color, 0.56);\n\
            font-size: 13px;\n\
            padding: 26px 12px;\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_uses_valid_gtk4_list_node_and_clears_activatable_row_highlights() {
        for meta in soberano_theme_style::LAUNCHER_LAYOUTS {
            let css = build_css(meta.layout, None);
            assert!(
                !css.contains("listbox."),
                "layout {:?} emitted invalid GTK4 node 'listbox.' instead of 'list.'",
                meta.layout
            );
            assert!(css.contains("list.launcher-list > row.activatable:hover"));
            assert!(css.contains("list.launcher-list > row:selected:hover"));
            assert!(css.contains("flowbox.launcher-grid flowboxchild:hover"));
            assert!(css.contains("flowbox.launcher-grid flowboxchild:selected:hover"));
        }
    }
}
