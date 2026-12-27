//! Native GTK4 + gtk4-layer-shell Visual Theme & Wayle Bar Studio for Soberano (Desktop Wayland em Rust).
//! Features:
//! - Live Matugen CSS adaptation (~/.config/gtk-4.0/colors.css)
//! - Instant startup (<40ms) with background cached 260x132 WebP wallpaper thumbnails
//! - Dual-tab switcher: 23 Unified Theme Bundles & 26 Wayle Bar Presets
//! - Live search filter, Esc / click-outside close, single-instance Unix socket toggle
//! - Cgroup-isolated apply via `systemd-run --user --scope`

use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::graphene::Point;
use gtk4::prelude::*;
use gtk4::{
    gdk, Application, Box as GtkBox, Button, ContentFit, CssProvider, EventControllerKey, FlowBox,
    GestureClick, Image, Label, Orientation, Picture, ScrolledWindow, SearchEntry, Stack, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::engine::{
    cache_dir, dotfiles_dir, home_dir, read_active_preset_id, read_active_theme_id, runtime_dir,
    spawn_self_detached, sync_greeter_cache_now,
};
use crate::lock_cfg::{
    describe_lock_selection, load_lock_settings, lock_profile_meta, resolve_external_lock_profile,
    save_lock_settings, spawn_lock_test_detached, LockScreenSettings,
};
use crate::preview::{
    draw_launcher_preview, draw_lock_preview, draw_preset_preview, draw_steam_preview,
    draw_suite_material_preview, PreviewPalette,
};
use crate::specs::{resolve_preset, PRESETS, THEMES};
use crate::store::{
    cache_symbolic_svg, download_store_emblem, download_store_preview, fetch_registry,
    format_size_mb, install_store_theme, is_version_newer, list_installed_external_themes,
    remove_external_theme, resolve_registry_url, store_emblems_dir,
    upgrade_installed_store_themes, StoreEntry, StoreRegistry, StoreUpgradeReport,
};

const APP_ID: &str = "org.soberano.theme_studio";
const THUMB_W: i32 = 264;
const THUMB_H: i32 = 132;
const THUMB_CACHE_W: i32 = 400;
const THUMB_CACHE_H: i32 = 200;
const STUDIO_FULLSCREEN_FILE: &str = "soberano_studio_fullscreen.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StudioGridLayout {
    standard_cols: u32,
    apps_mat_cols: u32,
    steam_cols: u32,
    wide_cols: u32,
    app_pills_min: u32,
    app_pills_max: u32,
    menu_mats_max: u32,
    thumb_h: i32,
    steam_canvas_h: i32,
    apps_canvas_h: i32,
    store_thumb_h: i32,
}

fn compute_studio_grid_layout(monitor_width: i32, fullscreen: bool) -> StudioGridLayout {
    if !fullscreen {
        return StudioGridLayout {
            standard_cols: 3,
            apps_mat_cols: 3,
            steam_cols: 2,
            wide_cols: 2,
            app_pills_min: 3,
            app_pills_max: 6,
            menu_mats_max: 6,
            thumb_h: THUMB_H,
            steam_canvas_h: THUMB_H + 18,
            apps_canvas_h: 96,
            store_thumb_h: 168,
        };
    }
    let w = if monitor_width >= 800 { monitor_width } else { 1920 };
    let usable = (w - 56).max(960);
    let standard_cols = ((usable + 12) / 370).clamp(3, 7) as u32;
    let wide_cols = ((usable + 12) / 560).clamp(2, 5) as u32;
    let apps_mat_cols = wide_cols.clamp(3, 5);
    let steam_cols = if w >= 2400 { 4 } else { 2 };
    let app_pills_max = if w >= 1600 { 12 } else { 6 };
    let app_pills_min = if w >= 1600 { 6 } else { 3 };
    let menu_mats_max = if w >= 1600 { 11 } else { 6 };
    StudioGridLayout {
        standard_cols,
        apps_mat_cols,
        steam_cols,
        wide_cols,
        app_pills_min,
        app_pills_max,
        menu_mats_max,
        thumb_h: 156,
        steam_canvas_h: 210,
        apps_canvas_h: 128,
        store_thumb_h: 212,
    }
}

fn parse_fullscreen_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "fullscreen"
    )
}

fn read_studio_fullscreen_pref() -> bool {
    fs::read_to_string(cache_dir().join(STUDIO_FULLSCREEN_FILE))
        .map(|s| parse_fullscreen_flag(&s))
        .unwrap_or(false)
}

fn write_studio_fullscreen_pref(fullscreen: bool) -> std::io::Result<()> {
    let dir = cache_dir();
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join(STUDIO_FULLSCREEN_FILE),
        if fullscreen { "1\n" } else { "0\n" },
    )
}

fn detect_monitor_width(window: &Window) -> i32 {
    let w = window.width();
    if w >= 800 {
        return w;
    }
    if let Some(display) = gdk::Display::default() {
        if let Some(surface) = window.surface() {
            if let Some(mon) = display.monitor_at_surface(&surface) {
                let mw = mon.geometry().width();
                if mw >= 800 {
                    return mw;
                }
            }
        }
        if let Some(obj) = display.monitors().item(0) {
            if let Ok(mon) = obj.downcast::<gdk::Monitor>() {
                let mw = mon.geometry().width();
                if mw >= 800 {
                    return mw;
                }
            }
        }
    }
    1920
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickerTab {
    Themes,
    Presets,
    Menu,
    Lock,
    Steam,
    Apps,
    Store,
}

fn spawn_suite_app_detached(slug: &str, bin_name: &str) {
    let bin = dotfiles_dir().join("scripts").join(bin_name);
    let mut cmd = std::process::Command::new("setsid");
    cmd.arg("-f").arg(bin);
    match slug {
        "audio" => {
            cmd.arg("gui");
        }
        "overview" => {
            cmd.arg("--open");
        }
        "polkit" => {
            cmd.arg("--preview");
        }
        "shot" => {
            cmd.arg("--full");
        }
        _ => {}
    }
    let _ = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn spawn_steam_detached() {
    let bin = dotfiles_dir().join("scripts/soberano-steam-rs");
    let _ = std::process::Command::new("setsid")
        .arg("-f")
        .arg(bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn spawn_launcher_test_detached() {
    let bin = dotfiles_dir().join("scripts/soberano-launcher-rs");
    let _ = std::process::Command::new("setsid")
        .arg("-f")
        .arg(bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join("soberano_theme_picker.sock")
}

fn load_matugen_css() -> String {
    let path = home_dir().join(".config/gtk-4.0/colors.css");
    fs::read_to_string(&path).unwrap_or_else(|_| {
        "@define-color window_bg_color #11131a;\n\
         @define-color card_bg_color #1a1e29;\n\
         @define-color window_fg_color #e6ebf5;\n\
         @define-color accent_color #88c0d0;\n\
         @define-color accent_fg_color #0b0e14;\n"
            .to_string()
    })
}

struct StudioThemeStyle {
    studio_title: &'static str,
    shell_bg: &'static str,
    shell_border: &'static str,
    shell_bw: u8,
    shell_radius: u8,
    card_radius: u8,
    thumb_radius: u8,
    tab_radius: u16,
    chip_radius: u8,
    font_family: &'static str,
    title_transform: &'static str,
    extra_css: &'static str,
}

fn studio_style(theme_id: u8) -> StudioThemeStyle {
    match theme_id {
        1 => StudioThemeStyle {
            studio_title: "NORDIC STUDIO // TEMAS",
            shell_bg: "alpha(@window_bg_color, 0.95)",
            shell_border: "alpha(@accent_color, 0.48)",
            shell_bw: 1,
            shell_radius: 10,
            card_radius: 8,
            thumb_radius: 5,
            tab_radius: 7,
            chip_radius: 5,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "none",
            extra_css: ".ts-shell { border-top: 2px solid @accent_color; }",
        },
        2 => StudioThemeStyle {
            studio_title: "SYS // NIGHT-CITY THEME DECK",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.82)",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: repeating-linear-gradient(-45deg, alpha(@accent_color, 0.045) 0px, alpha(@accent_color, 0.045) 4px, transparent 4px, transparent 10px);
                    border-top: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.30);
                    outline-offset: 2px;
                }
                button.ts-card, button.ts-preset-card { border-left: 3px solid alpha(@accent_color, 0.85); }
            ",
        },
        3 => StudioThemeStyle {
            studio_title: "Velvet Studio • Temas",
            shell_bg: "alpha(@window_bg_color, 0.93)",
            shell_border: "alpha(@accent_color, 0.44)",
            shell_bw: 1,
            shell_radius: 22,
            card_radius: 16,
            thumb_radius: 11,
            tab_radius: 999,
            chip_radius: 8,
            font_family: "'Noto Sans', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(180deg, alpha(white, 0.07) 0%, transparent 32%);
                    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.62), inset 0 1px 0 alpha(white, 0.22);
                }
            ",
        },
        4 => StudioThemeStyle {
            studio_title: "和 · SHOJI STUDIO",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@window_fg_color, 0.22)",
            shell_bw: 1,
            shell_radius: 4,
            card_radius: 3,
            thumb_radius: 2,
            tab_radius: 3,
            chip_radius: 2,
            font_family: "'Noto Sans', 'Noto Sans CJK JP', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    border-left: 4px solid @accent_color;
                    outline: 1px solid alpha(@window_fg_color, 0.12);
                    outline-offset: -6px;
                }
            ",
        },
        5 => StudioThemeStyle {
            studio_title: "Everforest Grove • Temas",
            shell_bg: "alpha(@window_bg_color, 0.94)",
            shell_border: "alpha(@accent_color, 0.42)",
            shell_bw: 1,
            shell_radius: 16,
            card_radius: 12,
            thumb_radius: 8,
            tab_radius: 10,
            chip_radius: 7,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "none",
            extra_css: ".ts-shell { background-image: radial-gradient(circle at 12% 10%, alpha(@accent_color, 0.12), transparent 52%); }",
        },
        6 => StudioThemeStyle {
            studio_title: "OPS // ECLIPSE CORONA STUDIO",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.78)",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(180deg, alpha(@accent_color, 0.14) 0%, transparent 36%);
                    border-top: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.34);
                    outline-offset: -5px;
                }
            ",
        },
        7 => StudioThemeStyle {
            studio_title: "Aurora Soundstage • Studio",
            shell_bg: "alpha(@window_bg_color, 0.91)",
            shell_border: "alpha(@accent_color, 0.58)",
            shell_bw: 1,
            shell_radius: 18,
            card_radius: 12,
            thumb_radius: 8,
            tab_radius: 12,
            chip_radius: 8,
            font_family: "'JetBrainsMono Nerd Font', 'Noto Sans', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(125deg, alpha(@accent_color, 0.14) 0%, transparent 48%, alpha(@accent_color, 0.09) 100%);
                    border-top: 2px solid @accent_color;
                }
            ",
        },
        8 => StudioThemeStyle {
            studio_title: "Tokyo Sakura • Pavilion",
            shell_bg: "alpha(@window_bg_color, 0.91)",
            shell_border: "alpha(@accent_color, 0.48)",
            shell_bw: 1,
            shell_radius: 18,
            card_radius: 14,
            thumb_radius: 10,
            tab_radius: 999,
            chip_radius: 8,
            font_family: "'Noto Sans', 'Noto Sans CJK JP', sans-serif",
            title_transform: "none",
            extra_css: ".ts-shell { background-image: radial-gradient(circle at 86% 12%, alpha(@accent_color, 0.16), transparent 52%); }",
        },
        9 => StudioThemeStyle {
            studio_title: "Arctic Frost • Crystal Studio",
            shell_bg: "alpha(@window_bg_color, 0.80)",
            shell_border: "alpha(white, 0.34)",
            shell_bw: 1,
            shell_radius: 20,
            card_radius: 14,
            thumb_radius: 10,
            tab_radius: 12,
            chip_radius: 8,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(180deg, alpha(@accent_color, 0.16) 0%, transparent 36%);
                    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.50), inset 0 1px 0 alpha(white, 0.42);
                }
            ",
        },
        10 => StudioThemeStyle {
            studio_title: "ARMORY // ROG THEME HUD",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.88)",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: repeating-linear-gradient(-55deg, alpha(@accent_color, 0.055) 0px, alpha(@accent_color, 0.055) 6px, transparent 6px, transparent 14px);
                    border-top: 3px solid @accent_color;
                    border-bottom: 2px solid alpha(@accent_color, 0.78);
                }
                button.ts-card, button.ts-preset-card { border-left: 3px solid @accent_color; }
            ",
        },
        11 => StudioThemeStyle {
            studio_title: "SWISS EDITORIAL // CATÁLOGO 23",
            shell_bg: "alpha(@window_bg_color, 0.97)",
            shell_border: "alpha(@window_fg_color, 0.34)",
            shell_bw: 1,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell { border-left: 6px solid @accent_color; }
                button.ts-card, button.ts-preset-card { border-left: 3px solid @accent_color; }
            ",
        },
        12 => StudioThemeStyle {
            studio_title: "[ MAINFRAME // THEME-TTY ]",
            shell_bg: "alpha(@window_bg_color, 0.97)",
            shell_border: "@accent_color",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: repeating-linear-gradient(180deg, rgba(0, 0, 0, 0.22) 0px, rgba(0, 0, 0, 0.22) 1px, transparent 1px, transparent 3px);
                    outline: 1px solid alpha(@accent_color, 0.42);
                    outline-offset: -5px;
                }
                button.ts-card, button.ts-preset-card { border-style: dashed; }
            ",
        },
        13 | 14 => StudioThemeStyle {
            studio_title: if theme_id == 14 { "Central de Temas" } else { "Archipelago Studio" },
            shell_bg: "alpha(@window_bg_color, 0.88)",
            shell_border: "alpha(white, 0.22)",
            shell_bw: 1,
            shell_radius: 20,
            card_radius: 14,
            thumb_radius: 10,
            tab_radius: 12,
            chip_radius: 8,
            font_family: "'SF Pro Display', 'Noto Sans', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(180deg, alpha(white, 0.08) 0%, transparent 28%);
                    box-shadow: 0 24px 58px rgba(0, 0, 0, 0.58), inset 0 1px 0 alpha(white, 0.24);
                }
            ",
        },
        15 => StudioThemeStyle {
            studio_title: "[ NOIR // STEALTH STUDIO ]",
            shell_bg: "alpha(@window_bg_color, 0.97)",
            shell_border: "alpha(@accent_color, 0.36)",
            shell_bw: 1,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: ".ts-shell { border-top: 2px solid alpha(@accent_color, 0.70); }",
        },
        16 => StudioThemeStyle {
            studio_title: "PRANCHA CAD // CATÁLOGO SOB-016",
            shell_bg: "alpha(@window_bg_color, 0.95)",
            shell_border: "alpha(@accent_color, 0.85)",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image:
                        repeating-linear-gradient(0deg, alpha(@accent_color, 0.05) 0px, alpha(@accent_color, 0.05) 1px, transparent 1px, transparent 28px),
                        repeating-linear-gradient(90deg, alpha(@accent_color, 0.05) 0px, alpha(@accent_color, 0.05) 1px, transparent 1px, transparent 28px);
                    outline: 1px solid alpha(@accent_color, 0.38);
                    outline-offset: -6px;
                }
                .ts-header { border-bottom-style: dashed; }
            ",
        },
        17 => StudioThemeStyle {
            studio_title: "BANCADA C-137 // MULTIVERSO",
            shell_bg: "alpha(@window_bg_color, 0.94)",
            shell_border: "alpha(@accent_color, 0.80)",
            shell_bw: 2,
            shell_radius: 12,
            card_radius: 9,
            thumb_radius: 6,
            tab_radius: 8,
            chip_radius: 6,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: radial-gradient(circle at 12% 14%, alpha(@accent_color, 0.18), transparent 52%);
                    border-bottom: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.36);
                    outline-offset: 2px;
                }
                button.ts-card, button.ts-preset-card { border-left: 2px solid alpha(@accent_color, 0.76); }
            ",
        },
        18 => StudioThemeStyle {
            studio_title: "GRIMÓRIO // SANCTUM TEMAS",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.82)",
            shell_bw: 2,
            shell_radius: 3,
            card_radius: 2,
            thumb_radius: 2,
            tab_radius: 2,
            chip_radius: 2,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: radial-gradient(circle at 50% 0%, alpha(@accent_color, 0.18), transparent 58%);
                    border-bottom: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.42);
                    outline-offset: -6px;
                }
                button.ts-card, button.ts-preset-card { border-left: 2px solid alpha(@accent_color, 0.65); }
            ",
        },
        19 => StudioThemeStyle {
            studio_title: "CHRONOS OBSERVATORY // ASTROLABE",
            shell_bg: "alpha(@window_bg_color, 0.95)",
            shell_border: "alpha(@accent_color, 0.78)",
            shell_bw: 2,
            shell_radius: 14,
            card_radius: 10,
            thumb_radius: 7,
            tab_radius: 999,
            chip_radius: 6,
            font_family: "'JetBrainsMono Nerd Font', 'Noto Sans', serif",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: radial-gradient(circle at 50% 0%, alpha(@accent_color, 0.18), transparent 56%);
                    border-top: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.38);
                    outline-offset: -6px;
                }
                button.ts-card, button.ts-preset-card { border-top: 2px solid alpha(@accent_color, 0.48); }
            ",
        },
        20 => StudioThemeStyle {
            studio_title: "RADAR SONAR // ESCOPO ABISSAL",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.84)",
            shell_bw: 2,
            shell_radius: 2,
            card_radius: 2,
            thumb_radius: 1,
            tab_radius: 2,
            chip_radius: 2,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: repeating-linear-gradient(0deg, alpha(@accent_color, 0.045) 0px, alpha(@accent_color, 0.045) 1px, transparent 1px, transparent 8px);
                    border-top: 3px solid @accent_color;
                    outline: 1px solid alpha(@accent_color, 0.34);
                    outline-offset: 2px;
                }
                button.ts-card, button.ts-preset-card { border-left: 3px solid alpha(@accent_color, 0.82); }
            ",
        },
        21 => StudioThemeStyle {
            studio_title: "ORIGAMI STUDIO // DOBRAS & φ",
            shell_bg: "alpha(@window_bg_color, 0.96)",
            shell_border: "alpha(@accent_color, 0.74)",
            shell_bw: 2,
            shell_radius: 0,
            card_radius: 0,
            thumb_radius: 0,
            tab_radius: 0,
            chip_radius: 0,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(135deg, alpha(@accent_color, 0.16) 0%, transparent 42%);
                    border-left: 4px solid @accent_color;
                    outline: 1px solid alpha(@window_fg_color, 0.16);
                    outline-offset: -6px;
                }
                button.ts-card, button.ts-preset-card { border-bottom: 2px solid alpha(@accent_color, 0.56); }
            ",
        },
        22 => StudioThemeStyle {
            studio_title: "MASTERING DECK // SYNTHWAVE TAPE",
            shell_bg: "alpha(@window_bg_color, 0.95)",
            shell_border: "alpha(@accent_color, 0.80)",
            shell_bw: 2,
            shell_radius: 6,
            card_radius: 5,
            thumb_radius: 3,
            tab_radius: 4,
            chip_radius: 3,
            font_family: "'JetBrainsMono Nerd Font', monospace",
            title_transform: "uppercase",
            extra_css: "
                .ts-shell {
                    background-image: linear-gradient(180deg, alpha(@accent_color, 0.15) 0%, transparent 28%, alpha(@accent_color, 0.08) 100%);
                    border-top: 3px solid @accent_color;
                    border-bottom: 2px solid alpha(@accent_color, 0.72);
                }
                button.ts-card, button.ts-preset-card { border-top: 1px solid alpha(@window_fg_color, 0.20); }
            ",
        },
        23 => StudioThemeStyle {
            studio_title: "Biolum Sanctuary • Recife",
            shell_bg: "alpha(@window_bg_color, 0.89)",
            shell_border: "alpha(@accent_color, 0.62)",
            shell_bw: 1,
            shell_radius: 22,
            card_radius: 16,
            thumb_radius: 12,
            tab_radius: 999,
            chip_radius: 9,
            font_family: "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
            title_transform: "none",
            extra_css: "
                .ts-shell {
                    background-image: radial-gradient(circle at 82% 14%, alpha(@accent_color, 0.24), transparent 56%);
                    box-shadow: 0 26px 68px rgba(0, 0, 0, 0.66), inset 0 1px 0 alpha(@accent_color, 0.36);
                }
                button.ts-card, button.ts-preset-card {
                    background-image: linear-gradient(155deg, alpha(@accent_color, 0.12), alpha(@window_fg_color, 0.02) 72%);
                }
            ",
        },
        _ => studio_style(1),
    }
}

fn build_css(theme_id: u8) -> String {
    let colors = load_matugen_css();
    let ext_ui = if soberano_theme_style::active_external_slug().is_some() {
        Some(soberano_theme_style::ThemeUiStyle::active())
    } else {
        None
    };
    let studio_ov = soberano_theme_style::read_app_theme_override("studio");
    let (studio_override_ui, studio_mat_css) = if !studio_ov.is_default() {
        let mut base_ui =
            ext_ui.unwrap_or_else(|| soberano_theme_style::ThemeUiStyle::for_theme(theme_id));
        let has_op = studio_ov.opacity.is_some();
        if let Some(op) = studio_ov.opacity {
            base_ui.shell_bg_alpha = (op.clamp(65, 100) as f32) / 100.0;
        }
        let (m_ui, m_css) = studio_ov.material.apply_to_suite_style_inner(
            base_ui,
            ".ts-shell",
            "button.ts-card, button.ts-preset-card, .ts-store-bar",
            "@accent_color",
            "@window_fg_color",
            soberano_theme_style::is_light_theme_active(),
            has_op,
        );
        (Some(m_ui), m_css)
    } else {
        (ext_ui, String::new())
    };
    let st = studio_style(studio_override_ui.map(|u| u.theme_id).unwrap_or(theme_id));
    let shell_bg_eff = if let Some(op) = studio_ov.opacity {
        format!("alpha(@window_bg_color, {:.2})", (op.clamp(65, 100) as f32) / 100.0)
    } else if !studio_ov.is_default() {
        if let Some(m_ui) = studio_override_ui {
            format!("alpha(@window_bg_color, {:.2})", m_ui.shell_bg_alpha)
        } else {
            st.shell_bg.to_string()
        }
    } else {
        st.shell_bg.to_string()
    };
    let merged_extra = if studio_mat_css.is_empty() {
        st.extra_css.to_string()
    } else {
        format!("{}\n{}", st.extra_css, studio_mat_css)
    };
    format!(
        "{colors}
        window {{ background-color: transparent; }}
        .ts-backdrop {{ background-color: rgba(0, 0, 0, 0.42); }}
        .ts-shell {{
            background-color: {shell_bg};
            border: {shell_bw}px solid {shell_border};
            border-radius: {shell_radius}px;
            padding: 16px 18px;
            box-shadow: 0 24px 64px rgba(0, 0, 0, 0.68);
            font-family: {font_family};
        }}
        .ts-header {{
            padding-bottom: 10px;
            border-bottom: 1px solid alpha(@accent_color, 0.24);
        }}
        .ts-hero-emblem {{
            background-image: linear-gradient(155deg, alpha(@accent_color, 0.26), alpha(@accent_color, 0.08));
            border: 1px solid alpha(@accent_color, 0.54);
            border-radius: {card_radius}px;
            padding: 7px;
            color: @accent_color;
        }}
        .ts-title {{
            font-size: 15.5px;
            font-weight: 800;
            color: @window_fg_color;
            letter-spacing: 0.45px;
            text-transform: {title_transform};
        }}
        .ts-sub {{
            font-size: 11px;
            font-weight: 700;
            color: alpha(@accent_color, 0.90);
        }}
        button.ts-tab-btn {{
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.09), alpha(@window_fg_color, 0.04));
            background-color: transparent;
            border: 1px solid alpha(@window_fg_color, 0.16);
            border-radius: {tab_radius}px;
            padding: 6px 11px;
            font-size: 11.5px;
            font-weight: 700;
            color: alpha(@window_fg_color, 0.86);
            box-shadow: none;
            outline-color: alpha(@accent_color, 0.72);
        }}
        button.ts-tab-btn:hover {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.24), alpha(@accent_color, 0.12));
            border-color: alpha(@accent_color, 0.72);
            color: @window_fg_color;
        }}
        button.ts-tab-btn.ts-tab-active {{
            background-image: none;
            background-color: @accent_color;
            border-color: @accent_color;
            color: @accent_fg_color;
        }}
        button.ts-tab-btn.ts-mat-btn {{
            padding: 4px 10px;
            font-size: 11px;
        }}
        .ts-mat-flow flowboxchild {{
            padding: 0;
            margin: 0;
            background: transparent;
            border: none;
            outline: none;
        }}
        button.ts-close {{
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.09), alpha(@window_fg_color, 0.04));
            background-color: transparent;
            border: 1px solid alpha(@window_fg_color, 0.16);
            border-radius: {tab_radius}px;
            padding: 5px 11px;
            font-weight: 800;
            color: @window_fg_color;
            box-shadow: none;
            outline-color: alpha(@accent_color, 0.72);
        }}
        button.ts-close:hover {{
            background-image: none;
            background-color: alpha(@accent_color, 0.28);
            border-color: @accent_color;
        }}
        entry.ts-search, .ts-search {{
            background-image: none;
            background-color: alpha(@card_bg_color, 0.84);
            border: 1px solid alpha(@accent_color, 0.42);
            border-radius: {card_radius}px;
            padding: 6px 12px;
            color: @window_fg_color;
            caret-color: @accent_color;
            font-size: 12.5px;
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        entry.ts-search:focus-within, .ts-search:focus-within {{
            border: 1px solid @accent_color;
            box-shadow: inset 0 0 0 1px alpha(@accent_color, 0.32);
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        entry.ts-search > text, .ts-search > text {{
            caret-color: @accent_color;
        }}
        entry.ts-search > text > selection, .ts-search > text > selection {{
            background-color: alpha(@accent_color, 0.35);
            color: @window_fg_color;
        }}
        button.ts-card {{
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.07), alpha(@window_fg_color, 0.02));
            background-color: alpha(@card_bg_color, 0.76);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: {card_radius}px;
            padding: 8px;
            box-shadow: inset 0 1px 0 alpha(white, 0.06), 0 4px 12px rgba(0, 0, 0, 0.28);
            outline-color: alpha(@accent_color, 0.72);
            transition: border-color 140ms ease, background-color 140ms ease;
        }}
        button.ts-card:hover {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.22), alpha(@accent_color, 0.09));
            background-color: alpha(@card_bg_color, 0.88);
            border-color: alpha(@accent_color, 0.86);
        }}
        button.ts-card.ts-card-active {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.26), alpha(@accent_color, 0.12));
            background-color: alpha(@card_bg_color, 0.90);
            border: 2px solid @accent_color;
        }}
        .ts-thumb-wrap {{
            background-color: alpha(@window_bg_color, 0.94);
            border-radius: {thumb_radius}px;
            border: 1px solid alpha(@window_fg_color, 0.12);
            min-width: 264px;
            min-height: 132px;
        }}
        .ts-card-name {{
            font-size: 13px;
            font-weight: 800;
            color: @window_fg_color;
        }}
        .ts-card-sub {{
            font-size: 10.5px;
            color: alpha(@window_fg_color, 0.72);
        }}
        .ts-chip {{
            background-color: alpha(@window_fg_color, 0.10);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: {chip_radius}px;
            padding: 2px 6px;
            font-family: 'JetBrainsMono Nerd Font', monospace;
            font-size: 9.5px;
            font-weight: 700;
            color: alpha(@window_fg_color, 0.86);
        }}
        .ts-chip-accent {{
            background-color: alpha(@accent_color, 0.24);
            border: 1px solid alpha(@accent_color, 0.62);
            color: @accent_color;
        }}
        .ts-emblem {{
            color: @accent_color;
        }}
        button.ts-preset-card {{
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.07), alpha(@window_fg_color, 0.02));
            background-color: alpha(@card_bg_color, 0.76);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: {card_radius}px;
            padding: 8px;
            box-shadow: inset 0 1px 0 alpha(white, 0.05), 0 3px 10px rgba(0, 0, 0, 0.24);
            outline-color: alpha(@accent_color, 0.72);
        }}
        button.ts-preset-card:hover {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.22), alpha(@accent_color, 0.10));
            background-color: alpha(@card_bg_color, 0.88);
            border-color: alpha(@accent_color, 0.84);
        }}
        button.ts-preset-card.ts-preset-active {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.26), alpha(@accent_color, 0.12));
            background-color: alpha(@card_bg_color, 0.90);
            border: 2px solid @accent_color;
        }}
        .ts-store-bar {{
            background-color: alpha(@card_bg_color, 0.72);
            border: 1px solid alpha(@accent_color, 0.26);
            border-radius: {card_radius}px;
            padding: 8px 12px;
        }}
        .ts-store-status {{
            font-size: 11.5px;
            font-weight: 700;
            color: alpha(@window_fg_color, 0.84);
        }}
        .ts-store-card {{
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.06), alpha(@window_fg_color, 0.02));
            background-color: alpha(@card_bg_color, 0.80);
            border: 1px solid alpha(@window_fg_color, 0.16);
            border-radius: {card_radius}px;
            padding: 10px;
            box-shadow: inset 0 1px 0 alpha(white, 0.05), 0 4px 14px rgba(0, 0, 0, 0.30);
        }}
        .ts-store-card.ts-store-installed {{
            border-color: alpha(@accent_color, 0.65);
        }}
        button.ts-action-primary {{
            background-image: none;
            background-color: @accent_color;
            border: 1px solid @accent_color;
            border-radius: {tab_radius}px;
            padding: 5px 12px;
            font-size: 11.5px;
            font-weight: 800;
            color: @accent_fg_color;
            box-shadow: none;
            outline-color: alpha(@accent_color, 0.72);
        }}
        button.ts-action-primary:hover {{
            background-image: none;
            opacity: 0.92;
        }}
        button.ts-action-secondary {{
            background-image: none;
            background-color: alpha(@window_fg_color, 0.08);
            border: 1px solid alpha(@accent_color, 0.42);
            border-radius: {tab_radius}px;
            padding: 5px 11px;
            font-size: 11.5px;
            font-weight: 700;
            color: @window_fg_color;
            box-shadow: none;
            outline-color: alpha(@accent_color, 0.72);
        }}
        button.ts-action-secondary:hover {{
            background-image: none;
            background-color: alpha(@accent_color, 0.22);
            border-color: @accent_color;
        }}
        button.ts-variant-btn {{
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.22), alpha(@accent_color, 0.08));
            background-color: alpha(@card_bg_color, 0.74);
            border: 1px solid alpha(@accent_color, 0.58);
            border-radius: {tab_radius}px;
            padding: 5px 10px;
            font-size: 11px;
            font-weight: 800;
            color: @accent_color;
            box-shadow: none;
            outline-color: alpha(@accent_color, 0.72);
            transition: background-color 140ms ease, border-color 140ms ease;
        }}
        button.ts-variant-btn:hover {{
            background-image: none;
            background-color: alpha(@accent_color, 0.32);
            border-color: @accent_color;
            color: @window_fg_color;
        }}
        button.ts-action-danger {{
            background-image: none;
            background-color: alpha(@window_fg_color, 0.06);
            border: 1px solid alpha(@window_fg_color, 0.24);
            border-radius: {tab_radius}px;
            padding: 5px 10px;
            font-size: 11px;
            font-weight: 700;
            color: alpha(@window_fg_color, 0.80);
            box-shadow: none;
        }}
        button.ts-action-danger:hover {{
            background-image: none;
            background-color: alpha(@accent_color, 0.22);
            border-color: @accent_color;
            color: @window_fg_color;
        }}
        .ts-store-empty {{
            background-color: alpha(@card_bg_color, 0.64);
            border: 1px dashed alpha(@accent_color, 0.36);
            border-radius: {card_radius}px;
            padding: 24px 20px;
            color: alpha(@window_fg_color, 0.82);
            font-size: 12.5px;
        }}
        scrollbar slider {{
            background-color: alpha(@accent_color, 0.36);
            border-radius: {chip_radius}px;
            min-width: 6px;
        }}
        scrollbar slider:hover {{
            background-color: alpha(@accent_color, 0.72);
        }}
        {extra_css}
        .ts-backdrop.ts-backdrop-fullscreen {{
            background-color: transparent;
        }}
        .ts-shell.ts-shell-fullscreen {{
            border-radius: 0px;
            border: none;
            outline: none;
            box-shadow: none;
            padding: 20px 28px;
        }}
        .ts-shell.ts-shell-fullscreen .ts-thumb-wrap {{
            min-width: 220px;
        }}
        button.ts-fullscreen-btn {{
            padding: 5px 9px;
        }}
        button.ts-fullscreen-btn.ts-fullscreen-active {{
            background-image: none;
            background-color: alpha(@accent_color, 0.24);
            border-color: @accent_color;
            color: @accent_color;
        }}
        .ts-sidebar {{
            background-color: alpha(@card_bg_color, 0.72);
            border: 1px solid alpha(@accent_color, 0.28);
            border-radius: {card_radius}px;
            padding: 10px;
        }}
        .ts-bottom-dock {{
            background-color: alpha(@card_bg_color, 0.78);
            border: 1px solid alpha(@accent_color, 0.30);
            border-radius: {card_radius}px;
            padding: 8px 12px;
        }}
        .ts-studio-compact button.ts-card,
        .ts-studio-compact button.ts-preset-card {{
            padding: 5px;
        }}
        .ts-studio-minimal .ts-hdr {{
            margin-bottom: 0px;
        }}
        ",
        shell_bg = shell_bg_eff,
        shell_bw = studio_override_ui.map(|u| u.shell_bw).unwrap_or(st.shell_bw),
        shell_border = st.shell_border,
        shell_radius = studio_override_ui.map(|u| u.shell_radius as u8).unwrap_or(st.shell_radius),
        font_family = studio_override_ui.map(|u| u.font_family).unwrap_or(st.font_family),
        card_radius = studio_override_ui.map(|u| u.card_radius as u8).unwrap_or(st.card_radius),
        title_transform = studio_override_ui.map(|u| u.title_transform).unwrap_or(st.title_transform),
        tab_radius = studio_override_ui.map(|u| u.control_radius).unwrap_or(st.tab_radius),
        thumb_radius = studio_override_ui.map(|u| u.thumb_radius as u8).unwrap_or(st.thumb_radius),
        chip_radius = studio_override_ui.map(|u| u.pill_radius.min(12) as u8).unwrap_or(st.chip_radius),
        extra_css = merged_extra,
    )
}

/// Official theme card thumbnail source: prefer the bespoke per-theme preview
/// captured from the live desktop (`assets/theme-previews/theme-NN.webp`),
/// falling back to the shared wallpaper on installs without the preview pack.
fn official_theme_preview_path(dotfiles: &Path, id: u8, wallpaper_file: &str) -> PathBuf {
    let preview = dotfiles
        .join("assets/theme-previews")
        .join(format!("theme-{id:02}.webp"));
    if preview.is_file() {
        preview
    } else {
        dotfiles.join("wallpapers").join(wallpaper_file)
    }
}

fn official_theme_light_wallpaper_path(dotfiles: &Path, wallpaper_file: &str) -> PathBuf {
    let stem = Path::new(wallpaper_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let light = dotfiles
        .join("wallpapers")
        .join(format!("{stem}-light.webp"));
    if light.is_file() {
        light
    } else {
        dotfiles.join("wallpapers").join(wallpaper_file)
    }
}

fn ensure_thumb_named(wp_path: &Path, thumb_dir: &Path, key: &str) -> Option<PathBuf> {
    let dst = thumb_dir.join(format!("{key}.png"));
    let fresh = fs::metadata(&dst)
        .and_then(|dm| {
            let sm = fs::metadata(wp_path)?;
            Ok(dm.modified()? >= sm.modified()?)
        })
        .unwrap_or(false);
    if fresh {
        return Some(dst);
    }
    let pb = Pixbuf::from_file_at_scale(wp_path, THUMB_CACHE_W, THUMB_CACHE_H, false).ok()?;
    let _ = fs::create_dir_all(thumb_dir);
    pb.savev(&dst, "png", &[]).ok()?;
    Some(dst)
}

fn make_chip(text: &str, accent: bool) -> Label {
    let lbl = Label::new(Some(text));
    lbl.add_css_class("ts-chip");
    if accent {
        lbl.add_css_class("ts-chip-accent");
    }
    lbl
}

fn load_emblem_image_sized(
    dotfiles: &Path,
    slug_hint: Option<&str>,
    custom_svg: Option<&Path>,
    icon_name: &str,
    size: i32,
) -> Image {
    let mut resolved: Option<PathBuf> = None;

    if let Some(p) = custom_svg {
        if p.is_file() {
            let is_sym = p
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.ends_with("-symbolic.svg"))
                .unwrap_or(false);
            resolved = if is_sym {
                Some(p.to_path_buf())
            } else {
                cache_symbolic_svg(slug_hint.unwrap_or("ext"), p)
            };
        }
    }

    if resolved.is_none() && !icon_name.is_empty() {
        let stem = icon_name.strip_suffix(".svg").unwrap_or(icon_name);
        let candidate = dotfiles.join("config/wayle/icons").join(format!("{stem}.svg"));
        if candidate.is_file() {
            resolved = Some(candidate);
        }
    }

    if resolved.is_none() {
        let beastie = dotfiles.join("config/wayle/icons/cm-beastie-symbolic.svg");
        if beastie.is_file() {
            resolved = Some(beastie);
        }
    }

    let img = match resolved {
        Some(path) => Image::from_file(path),
        None => Image::from_icon_name("applications-system-symbolic"),
    };
    img.set_pixel_size(size);
    img.add_css_class("ts-emblem");
    img
}

fn load_emblem_image(dotfiles: &Path, icon_name: &str) -> Image {
    load_emblem_image_sized(dotfiles, None, None, icon_name, 18)
}

pub fn launch_picker(initial_tab: PickerTab, fullscreen_override: Option<bool>) -> glib::ExitCode {
    launch_picker_with_tool(initial_tab, fullscreen_override, None)
}

pub fn launch_picker_with_tool(
    initial_tab: PickerTab,
    fullscreen_override: Option<bool>,
    initial_tool: Option<String>,
) -> glib::ExitCode {
    if std::env::var_os("GTK_A11Y").is_none() {
        std::env::set_var("GTK_A11Y", "none");
    }

    let sock = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&sock) {
        let _ = stream.write_all(b"toggle\n");
        return glib::ExitCode::SUCCESS;
    }
    let _ = fs::remove_file(&sock);

    let initial_fullscreen = fullscreen_override.unwrap_or_else(read_studio_fullscreen_pref);
    let app = Application::builder().application_id(APP_ID).build();
    let sock_ui = sock.clone();
    app.connect_activate(move |app| {
        build_picker_ui(
            app,
            initial_tab,
            initial_fullscreen,
            initial_tool.clone(),
            sock_ui.clone(),
        );
    });
    let code = app.run_with_args(&Vec::<String>::new());
    let _ = fs::remove_file(&sock);
    code
}

fn build_picker_ui(
    app: &Application,
    initial_tab: PickerTab,
    initial_fullscreen: bool,
    initial_tool: Option<String>,
    sock_path: PathBuf,
) {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }

    let dotfiles = dotfiles_dir();
    let active_theme = read_active_theme_id();
    let active_preset = read_active_preset_id();
    let active_ext_slug = soberano_theme_style::active_external_slug();
    let installed_ext = list_installed_external_themes();
    let active_ext = active_ext_slug
        .as_deref()
        .and_then(|slug| installed_ext.iter().find(|e| e.slug == slug));
    let active_variant_dark = crate::store::active_variant_dark();
    let theme_style = studio_style(active_theme);

    let provider = CssProvider::new();
    provider.load_from_string(&build_css(active_theme));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    let window = Window::builder()
        .application(app)
        .title("Soberano Theme Studio")
        .build();
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_exclusive_zone(-1);
    window.set_namespace(Some("soberano-theme-studio"));
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }

    let shell = GtkBox::new(Orientation::Vertical, 12);
    shell.add_css_class("ts-shell");
    shell.set_halign(gtk4::Align::Center);
    shell.set_valign(gtk4::Align::Center);
    shell.set_size_request(960, 636);

    // Header row with active theme SVG emblem & adaptive themed studio identity
    let hdr = GtkBox::new(Orientation::Horizontal, 10);
    hdr.add_css_class("ts-header");
    let cur_spec = THEMES.iter().find(|t| t.id == active_theme).unwrap_or(&THEMES[0]);
    let hero_emblem = GtkBox::new(Orientation::Horizontal, 0);
    hero_emblem.add_css_class("ts-hero-emblem");
    hero_emblem.set_valign(gtk4::Align::Center);
    let (hero_slug_hint, hero_custom_svg, hero_icon_name) = if let Some(ext) = active_ext {
        (
            Some(ext.slug.as_str()),
            Some(ext.dir.join(&ext.dash_icon)),
            ext.dash_icon.as_str(),
        )
    } else {
        (None, None, cur_spec.dash_icon)
    };
    let hero_img = load_emblem_image_sized(
        &dotfiles,
        hero_slug_hint,
        hero_custom_svg.as_deref(),
        hero_icon_name,
        24,
    );
    hero_emblem.append(&hero_img);

    let title_col = GtkBox::new(Orientation::Vertical, 2);
    let header_title_text = active_ext
        .and_then(|e| e.studio_title.as_deref().or(Some(e.name.as_str())))
        .unwrap_or(theme_style.studio_title);
    let title = Label::new(Some(header_title_text));
    title.add_css_class("ts-title");
    title.set_halign(gtk4::Align::Start);
    let sub_text = if let Some(ext) = active_ext {
        let mode_lbl = if active_variant_dark {
            "Modo Escuro"
        } else {
            "Modo Claro"
        };
        format!(
            "Ativo: Loja • {} ({})  •  {}  •  Preset #{:02}  •  100% Adaptável via Matugen",
            ext.name, ext.slug, mode_lbl, active_preset
        )
    } else {
        let mode_lbl = if active_variant_dark {
            "Modo Escuro"
        } else {
            "Modo Claro"
        };
        format!(
            "Ativo: #{:02} {}  •  {}  •  Preset #{:02}  •  100% Adaptável via Matugen",
            active_theme, cur_spec.name, mode_lbl, active_preset
        )
    };
    let sub = Label::new(Some(&sub_text));
    sub.add_css_class("ts-sub");
    sub.set_halign(gtk4::Align::Start);
    title_col.append(&title);
    title_col.append(&sub);
    title_col.set_hexpand(true);

    let total_local_themes = THEMES.len() + installed_ext.len();
    let tab_themes = Button::with_label(&format!("Temas · {total_local_themes}"));
    tab_themes.add_css_class("ts-tab-btn");
    let tab_presets = Button::with_label("Barras · 26");
    tab_presets.add_css_class("ts-tab-btn");
    let tab_menu = Button::with_label(&format!(
        "Menu · {}",
        soberano_theme_style::LAUNCHER_LAYOUTS.len()
    ));
    tab_menu.add_css_class("ts-tab-btn");
    let tab_lock = Button::with_label("Bloqueio · 23");
    tab_lock.add_css_class("ts-tab-btn");
    let tab_steam = Button::with_label(&format!(
        "Steam · {}",
        soberano_theme_style::STEAM_MATERIALS.len()
    ));
    tab_steam.add_css_class("ts-tab-btn");
    let tab_apps = Button::with_label(&format!(
        "+ Ferramentas · {}",
        soberano_theme_style::SUITE_APPS.len()
    ));
    tab_apps.add_css_class("ts-tab-btn");
    tab_apps.set_tooltip_text(Some(
        "Ferramentas Soberanas — além de Menu, Bloqueio e Steam, personalize cada uma das 12 ferramentas nativas",
    ));
    let tab_store = Button::with_label("Loja");
    tab_store.add_css_class("ts-tab-btn");

    let tabs_box = GtkBox::new(Orientation::Horizontal, 6);
    for tb in [
        &tab_themes,
        &tab_presets,
        &tab_menu,
        &tab_lock,
        &tab_steam,
        &tab_apps,
        &tab_store,
    ] {
        tabs_box.append(tb);
    }

    let is_fullscreen = Rc::new(Cell::new(initial_fullscreen));

    let btn_fullscreen = Button::from_icon_name(if initial_fullscreen {
        "view-restore-symbolic"
    } else {
        "view-fullscreen-symbolic"
    });
    btn_fullscreen.add_css_class("ts-close");
    btn_fullscreen.add_css_class("ts-fullscreen-btn");
    btn_fullscreen.set_tooltip_text(Some(if initial_fullscreen {
        "Voltar para janela compacta (F11)"
    } else {
        "Abrir em tela cheia (F11)"
    }));

    let btn_close = Button::with_label("✕");
    btn_close.add_css_class("ts-close");
    btn_close.set_tooltip_text(Some("Fechar (Esc)"));

    hdr.append(&hero_emblem);
    hdr.append(&title_col);
    hdr.append(&tabs_box);
    hdr.append(&btn_fullscreen);
    hdr.append(&btn_close);
    shell.append(&hdr);

    // Body split supports live Studio "Barra Lateral Esquerda" layout!
    let studio_body_split = GtkBox::new(Orientation::Horizontal, 14);
    studio_body_split.set_vexpand(true);
    studio_body_split.set_hexpand(true);

    let studio_sidebar = GtkBox::new(Orientation::Vertical, 8);
    studio_sidebar.add_css_class("ts-sidebar");
    studio_sidebar.set_width_request(196);
    studio_sidebar.set_visible(false);

    let studio_main_col = GtkBox::new(Orientation::Vertical, 10);
    studio_main_col.set_vexpand(true);
    studio_main_col.set_hexpand(true);

    // Live Search Bar
    let search = SearchEntry::new();
    search.add_css_class("ts-search");
    search.set_placeholder_text(Some(
        "Buscar tema, barra, menu, bloqueio, ferramenta soberana ou loja (ex: gnome, glass, oled, audio, files)...",
    ));
    studio_main_col.append(&search);

    // Stack with Themes Grid + Presets Grid + Store Tab
    let stack = Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    // --- Tab 1: 23 Built-in Themes + Installed Store Themes Visual Grid ---
    let theme_flow = FlowBox::new();
    theme_flow.set_valign(gtk4::Align::Start);
    theme_flow.set_max_children_per_line(3);
    theme_flow.set_min_children_per_line(3);
    theme_flow.set_homogeneous(true);
    theme_flow.set_column_spacing(10);
    theme_flow.set_row_spacing(10);
    theme_flow.set_selection_mode(gtk4::SelectionMode::None);

    let mut thumb_slots: Vec<(String, PathBuf, Picture)> =
        Vec::with_capacity(THEMES.len() + installed_ext.len());
    let mut theme_cards: Vec<(String, gtk4::FlowBoxChild)> =
        Vec::with_capacity(THEMES.len() + installed_ext.len());

    let app_for_close = app.clone();
    let sock_for_close = sock_path.clone();
    let close_window = Rc::new(move || {
        let _ = fs::remove_file(&sock_for_close);
        app_for_close.quit();
    });

    // Installed Store themes appear first with a crisp `LOJA` badge
    for ext in &installed_ext {
        let is_active = active_ext_slug.as_deref() == Some(ext.slug.as_str());
        let has_variant = ext.has_variant();
        let base_dark = !ext.matugen_light;
        let current_dark = if is_active { active_variant_dark } else { base_dark };
        let btn = Button::new();
        btn.add_css_class("ts-card");
        btn.set_hexpand(true);
        if is_active {
            btn.add_css_class("ts-card-active");
        }

        let card = GtkBox::new(Orientation::Vertical, 6);
        let pic = Picture::new();
        pic.set_content_fit(ContentFit::Cover);
        pic.set_size_request(THUMB_W, THUMB_H);
        pic.set_hexpand(true);
        pic.set_vexpand(false);
        pic.set_valign(gtk4::Align::Start);
        pic.add_css_class("ts-thumb-wrap");
        pic.set_can_shrink(true);
        card.append(&pic);

        let top_meta = GtkBox::new(Orientation::Horizontal, 6);
        let ext_svg_path = ext.dir.join(&ext.dash_icon);
        top_meta.append(&load_emblem_image_sized(
            &dotfiles,
            Some(&ext.slug),
            Some(&ext_svg_path),
            &ext.dash_icon,
            18,
        ));
        let name_lbl = Label::new(Some(&ext.name));
        name_lbl.add_css_class("ts-card-name");
        name_lbl.set_halign(gtk4::Align::Start);
        name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_lbl.set_hexpand(true);
        top_meta.append(&name_lbl);
        if has_variant {
            top_meta.append(&make_chip(
                if current_dark { "ESCURO" } else { "CLARO" },
                is_active && current_dark,
            ));
        }
        if is_active {
            top_meta.append(&make_chip("ATIVO", true));
        } else {
            top_meta.append(&make_chip("LOJA", true));
        }
        card.append(&top_meta);

        let chips = GtkBox::new(Orientation::Horizontal, 4);
        let base_p = resolve_preset(&ext.base_preset.to_string()).unwrap_or(&PRESETS[1]);
        chips.append(&make_chip(
            ext.wayle_location.as_deref().unwrap_or(base_p.location.label_pt()),
            false,
        ));
        chips.append(&make_chip(&format!("v{}", ext.version), false));
        if let Some(first_tag) = ext.tags.first() {
            chips.append(&make_chip(first_tag, false));
        }
        card.append(&chips);

        btn.set_child(Some(&card));

        let arg = format!("ext:{}", ext.slug);
        let closer = Rc::clone(&close_window);
        btn.connect_clicked(move |_| {
            closer();
            spawn_self_detached(std::slice::from_ref(&arg));
        });

        let wrap = GtkBox::new(Orientation::Vertical, 6);
        wrap.set_hexpand(true);
        wrap.append(&btn);
        if has_variant {
            let target_dark = if is_active { !current_dark } else { !base_dark };
            let label = if is_active {
                if current_dark {
                    "☀ Modo claro"
                } else {
                    "🌙 Modo escuro"
                }
            } else if target_dark {
                "🌙 Aplicar no escuro"
            } else {
                "☀ Aplicar no claro"
            };
            let btn_variant = Button::with_label(label);
            btn_variant.add_css_class("ts-variant-btn");
            btn_variant.set_tooltip_text(Some(if target_dark {
                "Aplicar a variante escura deste tema"
            } else {
                "Aplicar a variante clara deste tema"
            }));
            let slug_v = ext.slug.clone();
            let closer_v = Rc::clone(&close_window);
            btn_variant.connect_clicked(move |_| {
                closer_v();
                let target = if target_dark { "dark" } else { "light" };
                spawn_self_detached(&[format!("ext:{slug_v}"), target.to_string()]);
            });
            wrap.append(&btn_variant);
        }

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&wrap));
        theme_flow.insert(&child, -1);

        let hay = format!(
            "loja ext {} {} {} {} {} claro escuro light dark",
            ext.slug,
            ext.name,
            ext.tagline,
            ext.author,
            ext.tags.join(" ")
        )
        .to_ascii_lowercase();
        theme_cards.push((hay, child));
        let thumb_key = format!(
            "ext-{}-{}",
            ext.slug,
            if current_dark { "dark" } else { "light" }
        );
        let thumb_path = if is_active {
            ext.preview_path_for(current_dark)
        } else {
            ext.preview_path()
        };
        thumb_slots.push((thumb_key, thumb_path, pic));
    }

    for t in THEMES {
        let preset = resolve_preset(&t.wayle_preset.to_string()).unwrap_or(&PRESETS[1]);
        let is_active = active_ext_slug.is_none() && t.id == active_theme;
        let current_dark = if is_active { active_variant_dark } else { true };
        let btn = Button::new();
        btn.add_css_class("ts-card");
        if is_active {
            btn.add_css_class("ts-card-active");
        }

        let card = GtkBox::new(Orientation::Vertical, 6);
        let pic = Picture::new();
        pic.set_content_fit(ContentFit::Cover);
        pic.set_size_request(THUMB_W, THUMB_H);
        pic.set_hexpand(true);
        pic.set_vexpand(false);
        pic.set_valign(gtk4::Align::Start);
        pic.add_css_class("ts-thumb-wrap");
        pic.set_can_shrink(true);
        card.append(&pic);

        let top_meta = GtkBox::new(Orientation::Horizontal, 6);
        top_meta.append(&load_emblem_image(&dotfiles, t.dash_icon));
        let name_lbl = Label::new(Some(&format!("{:02} · {}", t.id, t.name)));
        name_lbl.add_css_class("ts-card-name");
        name_lbl.set_halign(gtk4::Align::Start);
        name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_lbl.set_hexpand(true);
        top_meta.append(&name_lbl);
        top_meta.append(&make_chip(
            if current_dark { "ESCURO" } else { "CLARO" },
            is_active && current_dark,
        ));
        if is_active {
            top_meta.append(&make_chip("ATIVO", true));
        }
        card.append(&top_meta);

        let chips = GtkBox::new(Orientation::Horizontal, 4);
        chips.append(&make_chip(preset.location.label_pt(), false));
        chips.append(&make_chip(preset.hud_companion.badge(), false));
        if t.shader != "off" {
            chips.append(&make_chip(t.shader, false));
        }
        card.append(&chips);

        btn.set_child(Some(&card));

        let tid = t.id;
        let closer = Rc::clone(&close_window);
        btn.connect_clicked(move |_| {
            closer();
            spawn_self_detached(&[tid.to_string()]);
        });

        let wrap = GtkBox::new(Orientation::Vertical, 6);
        wrap.set_hexpand(true);
        wrap.append(&btn);
        {
            let target_dark = !current_dark;
            let label = if is_active {
                if current_dark {
                    "☀ Modo claro"
                } else {
                    "🌙 Modo escuro"
                }
            } else {
                "☀ Aplicar no claro"
            };
            let btn_variant = Button::with_label(label);
            btn_variant.add_css_class("ts-variant-btn");
            btn_variant.set_tooltip_text(Some(if target_dark {
                "Aplicar a variante escura deste tema"
            } else {
                "Aplicar a variante clara deste tema"
            }));
            let tid_v = t.id;
            let closer_v = Rc::clone(&close_window);
            btn_variant.connect_clicked(move |_| {
                closer_v();
                let target = if target_dark { "dark" } else { "light" };
                spawn_self_detached(&[tid_v.to_string(), target.to_string()]);
            });
            wrap.append(&btn_variant);
        }

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&wrap));
        theme_flow.insert(&child, -1);

        let hay = format!(
            "{:02} {} {} {} {} {} {} claro escuro light dark",
            t.id,
            t.name,
            t.tagline,
            t.shader,
            preset.location.label_pt(),
            preset.title,
            t.aliases.join(" ")
        )
        .to_ascii_lowercase();
        theme_cards.push((hay, child));
        let show_light_thumb = is_active && !current_dark;
        let thumb_key = if show_light_thumb {
            format!("theme-{:02}-light", t.id)
        } else {
            format!("theme-{:02}", t.id)
        };
        let thumb_path = if show_light_thumb {
            official_theme_light_wallpaper_path(&dotfiles, t.wallpaper_file)
        } else {
            official_theme_preview_path(&dotfiles, t.id, t.wallpaper_file)
        };
        thumb_slots.push((thumb_key, thumb_path, pic));
    }

    let theme_scroll = ScrolledWindow::new();
    theme_scroll.set_vexpand(true);
    theme_scroll.set_hexpand(true);
    theme_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    theme_scroll.set_child(Some(&theme_flow));
    stack.add_named(&theme_scroll, Some("themes"));

    // --- Tab 2: 26 Wayle Bar Presets Grid ---
    let preview_palette = PreviewPalette::from_css(&load_matugen_css());
    let preset_flow = FlowBox::new();
    preset_flow.set_valign(gtk4::Align::Start);
    preset_flow.set_max_children_per_line(3);
    preset_flow.set_min_children_per_line(3);
    preset_flow.set_homogeneous(true);
    preset_flow.set_column_spacing(10);
    preset_flow.set_row_spacing(10);
    preset_flow.set_selection_mode(gtk4::SelectionMode::None);

    let mut preset_cards: Vec<(String, gtk4::FlowBoxChild)> = Vec::with_capacity(PRESETS.len());
    let mut preset_canvases: Vec<gtk4::DrawingArea> = Vec::with_capacity(PRESETS.len());
    for p in PRESETS {
        let btn = Button::new();
        btn.add_css_class("ts-preset-card");
        if p.id == active_preset {
            btn.add_css_class("ts-preset-active");
        }

        let col = GtkBox::new(Orientation::Vertical, 5);

        let thumb_wrap = GtkBox::new(Orientation::Vertical, 0);
        thumb_wrap.add_css_class("ts-thumb-wrap");
        thumb_wrap.set_overflow(gtk4::Overflow::Hidden);
        let canvas = gtk4::DrawingArea::new();
        canvas.set_content_width(THUMB_W);
        canvas.set_content_height(THUMB_H);
        canvas.set_hexpand(true);
        canvas.set_draw_func(move |_area, cr, w, h| {
            draw_preset_preview(cr, w as f64, h as f64, p, preview_palette);
        });
        preset_canvases.push(canvas.clone());
        thumb_wrap.append(&canvas);
        col.append(&thumb_wrap);

        let row1 = GtkBox::new(Orientation::Horizontal, 6);
        let lbl = Label::new(Some(&format!("#{:02} · {}", p.id, p.title)));
        lbl.add_css_class("ts-card-name");
        lbl.set_halign(gtk4::Align::Start);
        lbl.set_hexpand(true);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row1.append(&lbl);
        if p.id == active_preset {
            row1.append(&make_chip("ATIVO", true));
        }
        col.append(&row1);

        let desc = Label::new(Some(p.summary));
        desc.add_css_class("ts-card-sub");
        desc.set_halign(gtk4::Align::Start);
        desc.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        col.append(&desc);

        let chips = GtkBox::new(Orientation::Horizontal, 3);
        chips.append(&make_chip(p.location.label_pt(), true));
        chips.append(&make_chip(p.hud_companion.badge(), false));
        chips.append(&make_chip(&format!("R:{}px", p.hypr.rounding), false));
        chips.append(&make_chip(&format!("G:{}px", p.hypr.gaps_in), false));
        col.append(&chips);

        btn.set_child(Some(&col));
        let pid = p.id;
        let closer = Rc::clone(&close_window);
        btn.connect_clicked(move |_| {
            closer();
            spawn_self_detached(&["preset".to_string(), pid.to_string()]);
        });

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&btn));
        preset_flow.insert(&child, -1);

        let hay = format!(
            "{:02} {} {} {} {} {}",
            p.id,
            p.title,
            p.short_name,
            p.summary,
            p.location.label_pt(),
            p.scss_partial
        )
        .to_ascii_lowercase();
        preset_cards.push((hay, child));
    }

    let preset_scroll = ScrolledWindow::new();
    preset_scroll.set_vexpand(true);
    preset_scroll.set_hexpand(true);
    preset_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    preset_scroll.set_child(Some(&preset_flow));
    stack.add_named(&preset_scroll, Some("presets"));

    // --- Tab 3: Launcher Menu Layouts & Materials (13 Architectures + Surface Materials) ---
    let menu_layout_state: Rc<RefCell<String>> = Rc::new(RefCell::new(
        soberano_theme_style::read_launcher_layout_setting(),
    ));
    let menu_material_state: Rc<RefCell<String>> = Rc::new(RefCell::new(
        soberano_theme_style::read_launcher_material_setting(),
    ));
    let menu_sound_state: Rc<Cell<bool>> = Rc::new(Cell::new(
        soberano_theme_style::read_launcher_sound_enabled(),
    ));

    let menu_page = GtkBox::new(Orientation::Vertical, 10);
    menu_page.set_vexpand(true);
    menu_page.set_hexpand(true);

    let describe_menu = move |layout_key: &str, mat_key: &str| -> String {
        let resolved_l = if layout_key == "auto" {
            format!(
                "Auto ({})",
                soberano_theme_style::LauncherLayout::default_for_theme(active_theme)
                    .meta()
                    .title
            )
        } else {
            soberano_theme_style::LauncherLayout::from_slug(layout_key)
                .map(|l| l.meta().title.to_string())
                .unwrap_or_else(|| layout_key.to_string())
        };
        let resolved_m = if mat_key == "auto" {
            "Seguir Tema".to_string()
        } else {
            soberano_theme_style::LauncherMaterial::from_slug(mat_key)
                .map(|m| m.meta().title.to_string())
                .unwrap_or_else(|| mat_key.to_string())
        };
        format!(
            "✓ Layout: {resolved_l}  •  Material: {resolved_m}  •  Paleta Matugen do Tema Ativo"
        )
    };

    let menu_bar = GtkBox::new(Orientation::Horizontal, 6);
    menu_bar.add_css_class("ts-store-bar");

    let menu_status_lbl = Label::new(Some(&describe_menu(
        &menu_layout_state.borrow(),
        &menu_material_state.borrow(),
    )));
    menu_status_lbl.add_css_class("ts-store-status");
    menu_status_lbl.set_halign(gtk4::Align::Start);
    menu_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    menu_status_lbl.set_hexpand(true);

    let btn_menu_sound = Button::with_label(if menu_sound_state.get() {
        "Som: ON"
    } else {
        "Som: OFF"
    });
    btn_menu_sound.add_css_class("ts-action-secondary");

    let btn_menu_test = Button::with_label("Testar Menu");
    btn_menu_test.add_css_class("ts-action-primary");

    menu_bar.append(&menu_status_lbl);
    menu_bar.append(&btn_menu_sound);
    menu_bar.append(&btn_menu_test);
    menu_page.append(&menu_bar);

    // Independent Surface Material Selector Bar (11 options wrapped cleanly across 2 rows; morphs all miniatures live!)
    let mat_bar = GtkBox::new(Orientation::Horizontal, 10);
    mat_bar.add_css_class("ts-store-bar");
    let mat_title = Label::new(Some("Material:"));
    mat_title.add_css_class("ts-store-status");
    mat_title.set_valign(gtk4::Align::Start);
    mat_title.set_margin_top(5);
    mat_bar.append(&mat_title);

    let mat_flow = FlowBox::new();
    mat_flow.add_css_class("ts-mat-flow");
    mat_flow.set_hexpand(true);
    mat_flow.set_valign(gtk4::Align::Start);
    mat_flow.set_selection_mode(gtk4::SelectionMode::None);
    mat_flow.set_homogeneous(false);
    mat_flow.set_min_children_per_line(4);
    mat_flow.set_max_children_per_line(6);
    mat_flow.set_column_spacing(6);
    mat_flow.set_row_spacing(6);

    let mat_btn_handles: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let menu_canvases: Rc<RefCell<Vec<gtk4::DrawingArea>>> = Rc::new(RefCell::new(Vec::new()));
    let menu_card_handles: Rc<RefCell<Vec<(String, Button, Label)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let refresh_menu_ui: Rc<dyn Fn()> = {
        let l_st = Rc::clone(&menu_layout_state);
        let m_st = Rc::clone(&menu_material_state);
        let s_st = Rc::clone(&menu_sound_state);
        let status_lbl = menu_status_lbl.clone();
        let b_snd = btn_menu_sound.clone();
        let l_handles = Rc::clone(&menu_card_handles);
        let m_handles = Rc::clone(&mat_btn_handles);
        let canvases = Rc::clone(&menu_canvases);
        Rc::new(move || {
            let l_key = l_st.borrow().clone();
            let m_key = m_st.borrow().clone();
            let _ = soberano_theme_style::write_launcher_layout_setting(&l_key);
            let _ = soberano_theme_style::write_launcher_material_setting(&m_key);
            let _ = soberano_theme_style::write_launcher_sound_enabled(s_st.get());
            status_lbl.set_text(&describe_menu(&l_key, &m_key));
            b_snd.set_label(if s_st.get() { "Som: ON" } else { "Som: OFF" });
            for (key, btn, badge) in l_handles.borrow().iter() {
                let sel = *key == l_key;
                if sel {
                    btn.add_css_class("ts-preset-active");
                } else {
                    btn.remove_css_class("ts-preset-active");
                }
                badge.set_visible(sel);
            }
            for (key, btn) in m_handles.borrow().iter() {
                if *key == m_key {
                    btn.add_css_class("ts-tab-active");
                } else {
                    btn.remove_css_class("ts-tab-active");
                }
            }
            for cv in canvases.borrow().iter() {
                cv.queue_draw();
            }
        })
    };

    {
        let mut mat_entries: Vec<(String, String)> = vec![("auto".to_string(), "Seguir Tema".to_string())];
        for mm in soberano_theme_style::LAUNCHER_MATERIALS {
            mat_entries.push((mm.slug.to_string(), mm.title.to_string()));
        }
        for (key, label) in mat_entries {
            let b = Button::with_label(&label);
            b.add_css_class("ts-tab-btn");
            b.add_css_class("ts-mat-btn");
            if *menu_material_state.borrow() == key {
                b.add_css_class("ts-tab-active");
            }
            let k_click = key.clone();
            let m_st = Rc::clone(&menu_material_state);
            let ref_fn = Rc::clone(&refresh_menu_ui);
            b.connect_clicked(move |_| {
                *m_st.borrow_mut() = k_click.clone();
                ref_fn();
            });
            let cell = gtk4::FlowBoxChild::new();
            cell.set_focusable(false);
            cell.set_child(Some(&b));
            mat_flow.insert(&cell, -1);
            mat_btn_handles.borrow_mut().push((key, b));
        }
    }
    mat_bar.append(&mat_flow);
    menu_page.append(&mat_bar);

    {
        let s_st = Rc::clone(&menu_sound_state);
        let ref_fn = Rc::clone(&refresh_menu_ui);
        btn_menu_sound.connect_clicked(move |_| {
            s_st.set(!s_st.get());
            ref_fn();
        });
    }
    {
        let closer = Rc::clone(&close_window);
        btn_menu_test.connect_clicked(move |_| {
            closer();
            spawn_launcher_test_detached();
        });
    }

    let menu_flow = FlowBox::new();
    menu_flow.set_valign(gtk4::Align::Start);
    menu_flow.set_max_children_per_line(3);
    menu_flow.set_min_children_per_line(3);
    menu_flow.set_homogeneous(true);
    menu_flow.set_column_spacing(10);
    menu_flow.set_row_spacing(10);
    menu_flow.set_selection_mode(gtk4::SelectionMode::None);

    let mut menu_cards: Vec<(String, gtk4::FlowBoxChild)> =
        Vec::with_capacity(soberano_theme_style::LAUNCHER_LAYOUTS.len() + 1);

    let mut add_menu_card = |key: String,
                             title_text: String,
                             subtitle_text: String,
                             chips_arr: [&str; 3],
                             haystack: String| {
        let is_selected = *menu_layout_state.borrow() == key;
        let btn = Button::new();
        btn.add_css_class("ts-preset-card");
        if is_selected {
            btn.add_css_class("ts-preset-active");
        }

        let col = GtkBox::new(Orientation::Vertical, 5);
        let thumb_wrap = GtkBox::new(Orientation::Vertical, 0);
        thumb_wrap.add_css_class("ts-thumb-wrap");
        thumb_wrap.set_overflow(gtk4::Overflow::Hidden);
        let canvas = gtk4::DrawingArea::new();
        canvas.set_content_width(THUMB_W);
        canvas.set_content_height(THUMB_H);
        canvas.set_hexpand(true);
        let k_draw = key.clone();
        let m_draw = Rc::clone(&menu_material_state);
        canvas.set_draw_func(move |_area, cr, w, h| {
            let mat_key = m_draw.borrow().clone();
            draw_launcher_preview(cr, w as f64, h as f64, &k_draw, &mat_key, preview_palette);
        });
        menu_canvases.borrow_mut().push(canvas.clone());
        thumb_wrap.append(&canvas);
        col.append(&thumb_wrap);

        let row1 = GtkBox::new(Orientation::Horizontal, 6);
        let lbl = Label::new(Some(&title_text));
        lbl.add_css_class("ts-card-name");
        lbl.set_halign(gtk4::Align::Start);
        lbl.set_hexpand(true);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row1.append(&lbl);
        let active_badge = make_chip("ATIVO", true);
        active_badge.set_visible(is_selected);
        row1.append(&active_badge);
        col.append(&row1);

        let desc = Label::new(Some(&subtitle_text));
        desc.add_css_class("ts-card-sub");
        desc.set_halign(gtk4::Align::Start);
        desc.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        col.append(&desc);

        let chips = GtkBox::new(Orientation::Horizontal, 3);
        chips.append(&make_chip(chips_arr[0], true));
        chips.append(&make_chip(chips_arr[1], false));
        chips.append(&make_chip(chips_arr[2], false));
        col.append(&chips);

        btn.set_child(Some(&col));
        let k_click = key.clone();
        let l_st = Rc::clone(&menu_layout_state);
        let ref_fn = Rc::clone(&refresh_menu_ui);
        btn.connect_clicked(move |_| {
            *l_st.borrow_mut() = k_click.clone();
            ref_fn();
        });

        menu_card_handles
            .borrow_mut()
            .push((key, btn.clone(), active_badge));

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&btn));
        menu_flow.insert(&child, -1);
        menu_cards.push((haystack.to_ascii_lowercase(), child));
    };

    let auto_default_title = soberano_theme_style::LauncherLayout::default_for_theme(active_theme)
        .meta()
        .title;
    add_menu_card(
        "auto".to_string(),
        "Auto · Seguir Tema".to_string(),
        format!("Adapta automaticamente ao DNA do tema ativo (hoje: {auto_default_title})"),
        ["Automático", "DNA Tema", "Matugen"],
        "auto automatico seguir tema padrao default launcher menu".to_string(),
    );
    for lm in soberano_theme_style::LAUNCHER_LAYOUTS {
        add_menu_card(
            lm.slug.to_string(),
            lm.title.to_string(),
            lm.summary.to_string(),
            lm.chips,
            format!(
                "{} {} {} {} {} {} menu launcher dmenu",
                lm.slug, lm.title, lm.summary, lm.chips[0], lm.chips[1], lm.chips[2]
            ),
        );
    }

    let menu_scroll = ScrolledWindow::new();
    menu_scroll.set_vexpand(true);
    menu_scroll.set_hexpand(true);
    menu_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    menu_scroll.set_child(Some(&menu_flow));
    menu_page.append(&menu_scroll);
    stack.add_named(&menu_page, Some("menu"));

    // --- Tab 4: Lockscreen Architecture Picker (Independent or Follow Desktop) ---
    let lock_state: Rc<RefCell<LockScreenSettings>> = Rc::new(RefCell::new(load_lock_settings()));
    let lock_page = GtkBox::new(Orientation::Vertical, 10);
    lock_page.set_vexpand(true);
    lock_page.set_hexpand(true);

    let lock_bar = GtkBox::new(Orientation::Horizontal, 6);
    lock_bar.add_css_class("ts-store-bar");

    let lock_status_lbl = Label::new(Some(&describe_lock_selection(
        &lock_state.borrow(),
        active_theme,
        active_ext,
        &installed_ext,
    )));
    lock_status_lbl.add_css_class("ts-store-status");
    lock_status_lbl.set_halign(gtk4::Align::Start);
    lock_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    lock_status_lbl.set_hexpand(true);

    let btn_lock_anim = Button::with_label(if lock_state.borrow().ambient {
        "GPU: ON"
    } else {
        "GPU: OFF"
    });
    btn_lock_anim.add_css_class("ts-action-secondary");

    let btn_lock_fps = Button::with_label(&format!("{} FPS", lock_state.borrow().fps));
    btn_lock_fps.add_css_class("ts-action-secondary");

    let lock_mode_label = |m: &str| -> &'static str {
        match m {
            "image" => "Fundo: Imagem",
            "color" => "Fundo: Cor",
            "video" => "Fundo: Vídeo",
            _ => "Fundo: Auto",
        }
    };
    let btn_lock_mode = Button::with_label(lock_mode_label(&lock_state.borrow().bg_mode));
    btn_lock_mode.add_css_class("ts-action-secondary");

    let btn_lock_audio = Button::with_label(if lock_state.borrow().audio_enabled {
        "Som: ON"
    } else {
        "Som: OFF"
    });
    btn_lock_audio.add_css_class("ts-action-secondary");

    let greeter_active = fs::read_to_string("/etc/greetd/config.toml")
        .map(|s| s.contains("soberano-greeter-run"))
        .unwrap_or(false)
        && Path::new("/usr/local/bin/soberano-greeter").is_file();
    let btn_lock_greeter = Button::with_label(if greeter_active {
        "✓ Login Ativo"
    } else {
        "Ativar no Login"
    });
    btn_lock_greeter.add_css_class("ts-action-secondary");

    let btn_lock_test = Button::with_label("Testar agora");
    btn_lock_test.add_css_class("ts-action-primary");

    lock_bar.append(&lock_status_lbl);
    lock_bar.append(&btn_lock_anim);
    lock_bar.append(&btn_lock_fps);
    lock_bar.append(&btn_lock_mode);
    lock_bar.append(&btn_lock_audio);
    lock_bar.append(&btn_lock_greeter);
    lock_bar.append(&btn_lock_test);
    lock_page.append(&lock_bar);

    let lock_flow = FlowBox::new();
    lock_flow.set_valign(gtk4::Align::Start);
    lock_flow.set_max_children_per_line(3);
    lock_flow.set_min_children_per_line(3);
    lock_flow.set_homogeneous(true);
    lock_flow.set_column_spacing(10);
    lock_flow.set_row_spacing(10);
    lock_flow.set_selection_mode(gtk4::SelectionMode::None);

    let lock_card_handles: Rc<RefCell<Vec<(String, Button, Label)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let lock_canvases: Rc<RefCell<Vec<gtk4::DrawingArea>>> = Rc::new(RefCell::new(Vec::new()));
    let mut lock_cards: Vec<(String, gtk4::FlowBoxChild)> =
        Vec::with_capacity(THEMES.len() + installed_ext.len() + 1);

    let installed_ext_for_lock = installed_ext.clone();
    let active_ext_slug_for_lock = active_ext_slug.clone();
    let persist_and_refresh_lock = {
        let state = Rc::clone(&lock_state);
        let handles = Rc::clone(&lock_card_handles);
        let status_lbl = lock_status_lbl.clone();
        let b_anim = btn_lock_anim.clone();
        let b_fps = btn_lock_fps.clone();
        let b_mode = btn_lock_mode.clone();
        let b_audio = btn_lock_audio.clone();
        Rc::new(move || {
            let cfg = state.borrow().clone();
            let active_ext_ref = active_ext_slug_for_lock
                .as_deref()
                .and_then(|s| installed_ext_for_lock.iter().find(|e| e.slug == s));
            let desc = describe_lock_selection(
                &cfg,
                active_theme,
                active_ext_ref,
                &installed_ext_for_lock,
            );
            match save_lock_settings(&cfg) {
                Ok(_) => {
                    sync_greeter_cache_now();
                    status_lbl.set_text(&format!("✓ {desc}"));
                }
                Err(err) => status_lbl.set_text(&format!("✗ {err}")),
            }
            b_anim.set_label(if cfg.ambient { "GPU: ON" } else { "GPU: OFF" });
            b_fps.set_label(&format!("{} FPS", cfg.fps));
            b_mode.set_label(match cfg.bg_mode.as_str() {
                "image" => "Fundo: Imagem",
                "color" => "Fundo: Cor",
                "video" => "Fundo: Vídeo",
                _ => "Fundo: Auto",
            });
            b_audio.set_label(if cfg.audio_enabled { "Som: ON" } else { "Som: OFF" });
            for (key, btn, badge) in handles.borrow().iter() {
                let selected = *key == cfg.theme;
                if selected {
                    btn.add_css_class("ts-preset-active");
                } else {
                    btn.remove_css_class("ts-preset-active");
                }
                badge.set_visible(selected);
            }
        })
    };

    {
        let state = Rc::clone(&lock_state);
        let refresh = Rc::clone(&persist_and_refresh_lock);
        btn_lock_anim.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.ambient = !st.ambient;
            }
            refresh();
        });
    }
    {
        let state = Rc::clone(&lock_state);
        let refresh = Rc::clone(&persist_and_refresh_lock);
        btn_lock_fps.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.fps = if st.fps >= 60 { 30 } else { 60 };
            }
            refresh();
        });
    }
    {
        let state = Rc::clone(&lock_state);
        let refresh = Rc::clone(&persist_and_refresh_lock);
        btn_lock_mode.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.bg_mode = match st.bg_mode.as_str() {
                    "auto" => "image".to_string(),
                    "image" => "color".to_string(),
                    _ => "auto".to_string(),
                };
            }
            refresh();
        });
    }
    {
        let state = Rc::clone(&lock_state);
        let refresh = Rc::clone(&persist_and_refresh_lock);
        btn_lock_audio.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.audio_enabled = !st.audio_enabled;
            }
            refresh();
        });
    }
    {
        let closer = Rc::clone(&close_window);
        btn_lock_greeter.connect_clicked(move |_| {
            closer();
            let script = dotfiles_dir().join("scripts/soberano-setup-greeter.sh");
            let cmd = format!(
                "bash '{}' ; echo ''; read -n1 -r -p 'Pressione qualquer tecla para fechar...'",
                script.display()
            );
            let _ = std::process::Command::new("setsid")
                .args(["-f", "kitty", "-e", "bash", "-c", &cmd])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        });
    }
    {
        let closer = Rc::clone(&close_window);
        btn_lock_test.connect_clicked(move |_| {
            closer();
            spawn_lock_test_detached();
        });
    }

    let mut add_lock_card = |key: String,
                             preview_style: &'static str,
                             card_pal: PreviewPalette,
                             store_emblem: bool,
                             title_text: String,
                             subtitle_text: String,
                             chip1: String,
                             chip2: String,
                             chip3: String,
                             haystack: String| {
        let is_selected = lock_state.borrow().theme == key;
        let btn = Button::new();
        btn.add_css_class("ts-preset-card");
        if is_selected {
            btn.add_css_class("ts-preset-active");
        }

        let col = GtkBox::new(Orientation::Vertical, 5);
        let thumb_wrap = GtkBox::new(Orientation::Vertical, 0);
        thumb_wrap.add_css_class("ts-thumb-wrap");
        thumb_wrap.set_overflow(gtk4::Overflow::Hidden);
        let canvas = gtk4::DrawingArea::new();
        canvas.set_content_width(THUMB_W);
        canvas.set_content_height(THUMB_H);
        canvas.set_hexpand(true);
        canvas.set_draw_func(move |_area, cr, w, h| {
            draw_lock_preview(cr, w as f64, h as f64, preview_style, card_pal);
            if store_emblem {
                // Subtle top-right Store diamond emblem indicating an external Store theme
                let ex = w as f64 - 13.0;
                let ey = 13.0;
                cr.new_path();
                cr.move_to(ex, ey - 5.5);
                cr.line_to(ex + 5.5, ey);
                cr.line_to(ex, ey + 5.5);
                cr.line_to(ex - 5.5, ey);
                cr.close_path();
                card_pal.accent.set_rgba(cr, 0.94);
                let _ = cr.fill();
            }
        });
        lock_canvases.borrow_mut().push(canvas.clone());
        thumb_wrap.append(&canvas);
        col.append(&thumb_wrap);

        let row1 = GtkBox::new(Orientation::Horizontal, 6);
        let lbl = Label::new(Some(&title_text));
        lbl.add_css_class("ts-card-name");
        lbl.set_halign(gtk4::Align::Start);
        lbl.set_hexpand(true);
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row1.append(&lbl);
        let active_badge = make_chip("ATIVO", true);
        active_badge.set_visible(is_selected);
        row1.append(&active_badge);
        col.append(&row1);

        let desc = Label::new(Some(&subtitle_text));
        desc.add_css_class("ts-card-sub");
        desc.set_halign(gtk4::Align::Start);
        desc.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        col.append(&desc);

        let chips = GtkBox::new(Orientation::Horizontal, 3);
        chips.append(&make_chip(&chip1, true));
        chips.append(&make_chip(&chip2, false));
        chips.append(&make_chip(&chip3, false));
        col.append(&chips);

        btn.set_child(Some(&col));
        let key_click = key.clone();
        let state_click = Rc::clone(&lock_state);
        let refresh_click = Rc::clone(&persist_and_refresh_lock);
        btn.connect_clicked(move |_| {
            state_click.borrow_mut().theme = key_click.clone();
            refresh_click();
        });

        lock_card_handles
            .borrow_mut()
            .push((key, btn.clone(), active_badge));

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&btn));
        lock_flow.insert(&child, -1);
        lock_cards.push((haystack.to_ascii_lowercase(), child));
    };

    // Card 0: Follow active desktop theme automatically
    add_lock_card(
        "auto".to_string(),
        "auto",
        preview_palette,
        false,
        "Auto · Seguir Desktop".to_string(),
        "Sincroniza automaticamente com o tema e Wallpaper Engine ativos".to_string(),
        "Sincronizado".to_string(),
        "Matugen".to_string(),
        "Live WP".to_string(),
        "auto automatico seguir desktop sincronizado padrao default wallpaper engine".to_string(),
    );

    // All 23 built-in living lockscreen architectures FIRST (100% distinct silhouettes)
    for t in THEMES {
        let lp = lock_profile_meta(t.id);
        add_lock_card(
            t.id.to_string(),
            lp.style,
            preview_palette,
            false,
            format!("#{:02} · {}", t.id, t.name),
            lp.architecture.to_string(),
            lp.fx_badge.to_string(),
            lp.material_badge.to_string(),
            "DSP .opus".to_string(),
            format!(
                "{:02} {} {} {} {} {} {}",
                t.id,
                t.name,
                t.aliases.join(" "),
                lp.style,
                lp.architecture,
                lp.fx_badge,
                lp.material_badge
            ),
        );
    }

    // Installed Store external themes rendered with their REAL resolved lockscreen silhouette & polarity
    for ext in &installed_ext {
        let lp = resolve_external_lock_profile(ext);
        let ext_pal = preview_palette.with_polarity(ext.matugen_light);
        let subtitle = if ext.dir.join("lock.toml").is_file() {
            format!("{} • custom Loja v{}", lp.architecture, ext.version)
        } else {
            format!("{} • Loja ({})", lp.architecture, ext.author)
        };
        let polarity_chip = if ext.matugen_light { "Claro" } else { "Escuro" };
        add_lock_card(
            ext.slug.clone(),
            lp.style,
            ext_pal,
            true,
            format!("Loja · {}", ext.name),
            subtitle,
            "LOJA".to_string(),
            polarity_chip.to_string(),
            lp.material_badge.to_string(),
            format!(
                "loja store {} {} {} {} {}",
                ext.slug, ext.name, ext.author, lp.style, lp.architecture
            ),
        );
    }

    let lock_scroll = ScrolledWindow::new();
    lock_scroll.set_vexpand(true);
    lock_scroll.set_hexpand(true);
    lock_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    lock_scroll.set_child(Some(&lock_flow));
    lock_page.append(&lock_scroll);
    stack.add_named(&lock_page, Some("lock"));

    // --- Tab 5: Soberano Steam Layouts & 8 Matugen Materials (Live Hot-Reload Sync) ---
    let steam_page = GtkBox::new(Orientation::Vertical, 8);
    let steam_layout_state = Rc::new(RefCell::new(
        soberano_theme_style::read_steam_layout_setting().unwrap_or_else(|| "classic".to_string()),
    ));
    let steam_material_state = Rc::new(RefCell::new(
        soberano_theme_style::read_steam_material_setting().unwrap_or_else(|| "auto".to_string()),
    ));
    let steam_scale_state = Rc::new(Cell::new(
        soberano_theme_style::read_steam_scale_setting().unwrap_or(100),
    ));
    let steam_opacity_state = Rc::new(Cell::new(
        soberano_theme_style::read_steam_opacity_setting().unwrap_or(86),
    ));

    let describe_steam = |l_key: &str, m_key: &str, sc: u32, op: u32| -> String {
        let l_title = soberano_theme_style::STEAM_LAYOUTS
            .iter()
            .find(|x| x.slug == l_key)
            .map(|x| x.title)
            .unwrap_or("Steam Clássico");
        let m_title = soberano_theme_style::STEAM_MATERIALS
            .iter()
            .find(|x| x.slug == m_key)
            .map(|x| x.title)
            .unwrap_or("Tema do Sistema");
        format!(
            "✓ Soberano Steam · Layout: {l_title}  •  Material: {m_title}  •  Capas {sc}% · Vidro {op}% (hot-reload ao vivo)"
        )
    };

    let steam_bar = GtkBox::new(Orientation::Horizontal, 6);
    steam_bar.add_css_class("ts-store-bar");
    let steam_status_lbl = Label::new(Some(&describe_steam(
        &steam_layout_state.borrow(),
        &steam_material_state.borrow(),
        steam_scale_state.get(),
        steam_opacity_state.get(),
    )));
    steam_status_lbl.add_css_class("ts-store-status");
    steam_status_lbl.set_halign(gtk4::Align::Start);
    steam_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    steam_status_lbl.set_hexpand(true);

    let read_steam_optin = || -> bool {
        let cfg_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        fs::read_to_string(cfg_home.join("soberano/features.conf"))
            .map(|raw| {
                raw.lines().any(|line| {
                    let l = line.trim();
                    matches!(
                        l,
                        "SOBERANO_STEAM=enabled"
                            | "SOBERANO_STEAM=true"
                            | "SOBERANO_STEAM=1"
                            | "SOBERANO_STEAM=on"
                    )
                })
            })
            .unwrap_or(false)
    };
    let steam_optin_state = Rc::new(Cell::new(read_steam_optin()));
    let btn_steam_optin = Button::with_label(if steam_optin_state.get() {
        "✓ No Menu: ON"
    } else {
        "Ativar no Menu"
    });
    btn_steam_optin.add_css_class("ts-action-secondary");
    btn_steam_optin.set_tooltip_text(Some(
        "Ativa ou remove o Soberano Steam do menu e das compilações nativas (~/.config/soberano/features.conf)",
    ));

    let btn_open_steam = Button::with_label("Abrir Soberano Steam");
    btn_open_steam.add_css_class("ts-action-primary");
    steam_bar.append(&steam_status_lbl);
    steam_bar.append(&btn_steam_optin);
    steam_bar.append(&btn_open_steam);
    steam_page.append(&steam_bar);

    let steam_mat_bar = GtkBox::new(Orientation::Horizontal, 10);
    steam_mat_bar.add_css_class("ts-store-bar");
    let steam_mat_title = Label::new(Some("Material:"));
    steam_mat_title.add_css_class("ts-store-status");
    steam_mat_title.set_valign(gtk4::Align::Start);
    steam_mat_title.set_margin_top(5);
    steam_mat_bar.append(&steam_mat_title);

    let steam_mat_flow = FlowBox::new();
    steam_mat_flow.add_css_class("ts-mat-flow");
    steam_mat_flow.set_hexpand(true);
    steam_mat_flow.set_valign(gtk4::Align::Start);
    steam_mat_flow.set_selection_mode(gtk4::SelectionMode::None);
    steam_mat_flow.set_homogeneous(false);
    steam_mat_flow.set_min_children_per_line(4);
    steam_mat_flow.set_max_children_per_line(8);
    steam_mat_flow.set_column_spacing(6);
    steam_mat_flow.set_row_spacing(6);

    let steam_mat_handles: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let steam_scale_handles: Rc<RefCell<Vec<(u32, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let steam_op_handles: Rc<RefCell<Vec<(u32, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let steam_canvases: Rc<RefCell<Vec<gtk4::DrawingArea>>> = Rc::new(RefCell::new(Vec::new()));
    let steam_card_handles: Rc<RefCell<Vec<(String, Button, Label)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let refresh_steam_ui: Rc<dyn Fn()> = {
        let l_st = Rc::clone(&steam_layout_state);
        let m_st = Rc::clone(&steam_material_state);
        let sc_st = Rc::clone(&steam_scale_state);
        let op_st = Rc::clone(&steam_opacity_state);
        let st_lbl = steam_status_lbl.clone();
        let l_handles = Rc::clone(&steam_card_handles);
        let m_handles = Rc::clone(&steam_mat_handles);
        let sc_handles = Rc::clone(&steam_scale_handles);
        let op_handles = Rc::clone(&steam_op_handles);
        let canvases = Rc::clone(&steam_canvases);
        Rc::new(move || {
            let l_key = l_st.borrow().clone();
            let m_key = m_st.borrow().clone();
            let sc = sc_st.get();
            let op = op_st.get();
            let _ = soberano_theme_style::write_steam_layout_setting(&l_key);
            let _ = soberano_theme_style::write_steam_material_setting(&m_key);
            let _ = soberano_theme_style::write_steam_scale_setting(sc);
            let _ = soberano_theme_style::write_steam_opacity_setting(op);
            st_lbl.set_text(&describe_steam(&l_key, &m_key, sc, op));
            for (key, btn, badge) in l_handles.borrow().iter() {
                let sel = *key == l_key;
                if sel {
                    btn.add_css_class("ts-preset-active");
                } else {
                    btn.remove_css_class("ts-preset-active");
                }
                badge.set_visible(sel);
            }
            for (key, btn) in m_handles.borrow().iter() {
                if *key == m_key {
                    btn.add_css_class("ts-tab-active");
                } else {
                    btn.remove_css_class("ts-tab-active");
                }
            }
            for (val, btn) in sc_handles.borrow().iter() {
                if *val == sc {
                    btn.add_css_class("ts-tab-active");
                } else {
                    btn.remove_css_class("ts-tab-active");
                }
            }
            for (val, btn) in op_handles.borrow().iter() {
                if *val == op {
                    btn.add_css_class("ts-tab-active");
                } else {
                    btn.remove_css_class("ts-tab-active");
                }
            }
            for cv in canvases.borrow().iter() {
                cv.queue_draw();
            }
        })
    };

    for mm in soberano_theme_style::STEAM_MATERIALS {
        let b = Button::with_label(mm.title);
        b.add_css_class("ts-tab-btn");
        b.add_css_class("ts-mat-btn");
        if *steam_material_state.borrow() == mm.slug {
            b.add_css_class("ts-tab-active");
        }
        let sl = mm.slug.to_string();
        let m_st = Rc::clone(&steam_material_state);
        let ref_fn = Rc::clone(&refresh_steam_ui);
        b.connect_clicked(move |_| {
            *m_st.borrow_mut() = sl.clone();
            ref_fn();
        });
        let cell = gtk4::FlowBoxChild::new();
        cell.set_focusable(false);
        cell.set_child(Some(&b));
        steam_mat_flow.insert(&cell, -1);
        steam_mat_handles.borrow_mut().push((mm.slug.to_string(), b));
    }
    steam_mat_bar.append(&steam_mat_flow);
    steam_page.append(&steam_mat_bar);

    // Quick Scale & Glass Opacity bar
    let steam_tune_bar = GtkBox::new(Orientation::Horizontal, 6);
    steam_tune_bar.add_css_class("ts-store-bar");
    let sc_lbl = Label::new(Some("Capas:"));
    sc_lbl.add_css_class("ts-store-status");
    steam_tune_bar.append(&sc_lbl);
    for (val, txt) in [(85u32, "85%"), (100, "100%"), (115, "115%"), (130, "130%")] {
        let b = Button::with_label(txt);
        b.add_css_class("ts-tab-btn");
        if steam_scale_state.get() == val {
            b.add_css_class("ts-tab-active");
        }
        let sc_st = Rc::clone(&steam_scale_state);
        let ref_fn = Rc::clone(&refresh_steam_ui);
        b.connect_clicked(move |_| {
            sc_st.set(val);
            ref_fn();
        });
        steam_tune_bar.append(&b);
        steam_scale_handles.borrow_mut().push((val, b));
    }
    let op_lbl = Label::new(Some("  •  Superfície:"));
    op_lbl.add_css_class("ts-store-status");
    steam_tune_bar.append(&op_lbl);
    for (val, txt) in [(70u32, "70% Vidro"), (86, "86% Equil."), (94, "94% Fosco"), (100, "100% Sólido")] {
        let b = Button::with_label(txt);
        b.add_css_class("ts-tab-btn");
        if steam_opacity_state.get() == val {
            b.add_css_class("ts-tab-active");
        }
        let op_st = Rc::clone(&steam_opacity_state);
        let ref_fn = Rc::clone(&refresh_steam_ui);
        b.connect_clicked(move |_| {
            op_st.set(val);
            ref_fn();
        });
        steam_tune_bar.append(&b);
        steam_op_handles.borrow_mut().push((val, b));
    }
    steam_page.append(&steam_tune_bar);

    {
        let opt_st = Rc::clone(&steam_optin_state);
        let b_opt = btn_steam_optin.clone();
        let st_lbl = steam_status_lbl.clone();
        btn_steam_optin.connect_clicked(move |_| {
            let next = !opt_st.get();
            let script = dotfiles_dir().join("scripts/soberano-steam-feature.sh");
            let arg = if next { "enable" } else { "disable" };
            let ok = std::process::Command::new("bash")
                .arg(&script)
                .arg(arg)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                opt_st.set(next);
                b_opt.set_label(if next {
                    "✓ No Menu: ON"
                } else {
                    "Ativar no Menu"
                });
                st_lbl.set_text(if next {
                    "✓ Soberano Steam ativado no menu (.desktop + soberano-steam no PATH)."
                } else {
                    "• Soberano Steam removido do menu (salvo em features.conf — não perguntará novamente)."
                });
            } else {
                st_lbl.set_text("✗ Falha ao atualizar ~/.config/soberano/features.conf");
            }
        });
    }

    {
        let closer = Rc::clone(&close_window);
        btn_open_steam.connect_clicked(move |_| {
            closer();
            spawn_steam_detached();
        });
    }

    let steam_flow = FlowBox::new();
    steam_flow.set_valign(gtk4::Align::Start);
    steam_flow.set_max_children_per_line(2);
    steam_flow.set_min_children_per_line(2);
    steam_flow.set_homogeneous(true);
    steam_flow.set_column_spacing(10);
    steam_flow.set_row_spacing(10);
    steam_flow.set_selection_mode(gtk4::SelectionMode::None);

    let mut steam_cards: Vec<(String, gtk4::FlowBoxChild)> =
        Vec::with_capacity(soberano_theme_style::STEAM_LAYOUTS.len());

    for lm in soberano_theme_style::STEAM_LAYOUTS {
        let is_selected = *steam_layout_state.borrow() == lm.slug;
        let btn = Button::new();
        btn.add_css_class("ts-preset-card");
        if is_selected {
            btn.add_css_class("ts-preset-active");
        }
        let col = GtkBox::new(Orientation::Vertical, 6);
        let thumb_wrap = GtkBox::new(Orientation::Vertical, 0);
        thumb_wrap.add_css_class("ts-thumb-wrap");
        thumb_wrap.set_overflow(gtk4::Overflow::Hidden);
        let canvas = gtk4::DrawingArea::new();
        canvas.set_content_width(THUMB_W);
        canvas.set_content_height(THUMB_H + 18);
        canvas.set_hexpand(true);
        let k_draw = lm.slug.to_string();
        let m_draw = Rc::clone(&steam_material_state);
        canvas.set_draw_func(move |_area, cr, w, h| {
            let mat_key = m_draw.borrow().clone();
            draw_steam_preview(cr, w as f64, h as f64, &k_draw, &mat_key, preview_palette);
        });
        steam_canvases.borrow_mut().push(canvas.clone());
        thumb_wrap.append(&canvas);
        col.append(&thumb_wrap);

        let row1 = GtkBox::new(Orientation::Horizontal, 6);
        let lbl = Label::new(Some(&format!("{}  {}", lm.icon, lm.title)));
        lbl.add_css_class("ts-card-name");
        lbl.set_halign(gtk4::Align::Start);
        lbl.set_hexpand(true);
        let active_badge = make_chip("ATIVO", true);
        active_badge.set_visible(is_selected);
        row1.append(&lbl);
        row1.append(&active_badge);
        col.append(&row1);

        let desc = Label::new(Some(lm.summary));
        desc.add_css_class("ts-card-sub");
        desc.set_halign(gtk4::Align::Start);
        desc.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        col.append(&desc);

        let chips = GtkBox::new(Orientation::Horizontal, 4);
        chips.append(&make_chip("0% CEF", true));
        chips.append(&make_chip("100% Matugen", false));
        chips.append(&make_chip("Hot-Reload", false));
        col.append(&chips);

        btn.set_child(Some(&col));
        let k_click = lm.slug.to_string();
        let l_st = Rc::clone(&steam_layout_state);
        let ref_fn = Rc::clone(&refresh_steam_ui);
        btn.connect_clicked(move |_| {
            *l_st.borrow_mut() = k_click.clone();
            ref_fn();
        });
        steam_card_handles
            .borrow_mut()
            .push((lm.slug.to_string(), btn.clone(), active_badge));

        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&btn));
        steam_flow.insert(&child, -1);
        steam_cards.push((
            format!("steam {} {} {}", lm.slug, lm.title, lm.summary).to_ascii_lowercase(),
            child,
        ));
    }

    let steam_scroll = ScrolledWindow::new();
    steam_scroll.set_vexpand(true);
    steam_scroll.set_hexpand(true);
    steam_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    steam_scroll.set_child(Some(&steam_flow));
    steam_page.append(&steam_scroll);
    stack.add_named(&steam_page, Some("steam"));

    // --- Tab: + Ferramentas · 12 (49 Layouts Estruturais Reais + 9 Materiais + Transparência) ---
    let apps_page = GtkBox::new(Orientation::Vertical, 10);
    apps_page.set_vexpand(true);
    apps_page.set_hexpand(true);

    let init_tool_slug = initial_tool
        .as_deref()
        .and_then(|s| {
            let low = s.trim().to_ascii_lowercase();
            soberano_theme_style::SUITE_APPS
                .iter()
                .find(|a| a.slug == low)
                .map(|a| a.slug.to_string())
        })
        .unwrap_or_else(|| "files".to_string());
    let selected_app_slug: Rc<RefCell<String>> = Rc::new(RefCell::new(init_tool_slug));
    let selected_app_material: Rc<Cell<soberano_theme_style::SuiteMaterial>> =
        Rc::new(Cell::new(soberano_theme_style::SuiteMaterial::Auto));
    let selected_app_opacity: Rc<Cell<Option<u8>>> = Rc::new(Cell::new(None));
    let apps_status_lbl = Label::new(None);
    apps_status_lbl.add_css_class("ts-store-status");
    apps_status_lbl.set_halign(gtk4::Align::Start);
    apps_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    apps_status_lbl.set_hexpand(true);

    let apps_bar = GtkBox::new(Orientation::Horizontal, 8);
    apps_bar.add_css_class("ts-store-bar");
    let btn_open_app = Button::with_label("🚀 Abrir Ferramenta");
    btn_open_app.add_css_class("ts-action-primary");
    let btn_reset_one = Button::with_label("↩ Usar tema do sistema");
    btn_reset_one.add_css_class("ts-action-secondary");
    let btn_reset_all_apps = Button::with_label("↺ Resetar todas");
    btn_reset_all_apps.add_css_class("ts-action-danger");
    apps_bar.append(&apps_status_lbl);
    apps_bar.append(&btn_open_app);
    apps_bar.append(&btn_reset_one);
    apps_bar.append(&btn_reset_all_apps);
    apps_page.append(&apps_bar);

    // Row of 12 Ferramentas Soberanas selector buttons
    let app_selector_flow = FlowBox::new();
    app_selector_flow.set_valign(gtk4::Align::Start);
    app_selector_flow.set_max_children_per_line(6);
    app_selector_flow.set_min_children_per_line(3);
    app_selector_flow.set_column_spacing(6);
    app_selector_flow.set_row_spacing(6);
    app_selector_flow.set_selection_mode(gtk4::SelectionMode::None);

    let app_pill_handles: Rc<RefCell<Vec<(&'static str, &'static str, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));

    // Material pill row (9 materials — exact same ergonomic bar as Menu & Steam, morphs all layout cards live!)
    let tool_mat_bar = GtkBox::new(Orientation::Horizontal, 8);
    tool_mat_bar.add_css_class("ts-store-bar");
    let tm_lbl = Label::new(Some("Material:"));
    tm_lbl.add_css_class("ts-store-status");
    tm_lbl.set_valign(gtk4::Align::Start);
    tm_lbl.set_margin_top(4);
    tool_mat_bar.append(&tm_lbl);

    let tool_mat_flow = FlowBox::new();
    tool_mat_flow.add_css_class("ts-mat-flow");
    tool_mat_flow.set_hexpand(true);
    tool_mat_flow.set_valign(gtk4::Align::Start);
    tool_mat_flow.set_selection_mode(gtk4::SelectionMode::None);
    tool_mat_flow.set_homogeneous(false);
    tool_mat_flow.set_min_children_per_line(4);
    tool_mat_flow.set_max_children_per_line(9);
    tool_mat_flow.set_column_spacing(6);
    tool_mat_flow.set_row_spacing(6);
    tool_mat_bar.append(&tool_mat_flow);

    let tool_mat_btn_handles: Rc<RefCell<Vec<(soberano_theme_style::SuiteMaterial, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));

    // Opacity selector row
    let app_op_bar = GtkBox::new(Orientation::Horizontal, 6);
    app_op_bar.add_css_class("ts-store-bar");
    let aop_lbl = Label::new(Some("Transparência da janela:"));
    aop_lbl.add_css_class("ts-store-status");
    app_op_bar.append(&aop_lbl);
    let app_op_handles: Rc<RefCell<Vec<(Option<u8>, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    // Main Visual Gallery: BIG Cairo cards showing each real structural LAYOUT of the selected Ferramenta!
    let apps_mat_flow = FlowBox::new();
    apps_mat_flow.set_valign(gtk4::Align::Start);
    apps_mat_flow.set_max_children_per_line(2);
    apps_mat_flow.set_min_children_per_line(2);
    apps_mat_flow.set_homogeneous(true);
    apps_mat_flow.set_column_spacing(10);
    apps_mat_flow.set_row_spacing(10);
    apps_mat_flow.set_selection_mode(gtk4::SelectionMode::None);

    let app_layout_canvases: Rc<RefCell<Vec<gtk4::DrawingArea>>> = Rc::new(RefCell::new(Vec::new()));
    let studio_live_relayout: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let mut apps_search_cards: Vec<(String, gtk4::FlowBoxChild)> = Vec::new();
    let last_rendered_tool: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let app_layout_card_handles: Rc<
        RefCell<Vec<(&'static str, &'static str, Button, Label, gtk4::DrawingArea)>>,
    > = Rc::new(RefCell::new(Vec::new()));

    let refresh_apps_ui_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let refresh_apps_ui: Rc<dyn Fn()> = {
        let sel_slug = Rc::clone(&selected_app_slug);
        let sel_mat = Rc::clone(&selected_app_material);
        let sel_op = Rc::clone(&selected_app_opacity);
        let st_lbl = apps_status_lbl.clone();
        let pills = Rc::clone(&app_pill_handles);
        let mat_pills = Rc::clone(&tool_mat_btn_handles);
        let op_btns = Rc::clone(&app_op_handles);
        let layout_flow = apps_mat_flow.clone();
        let layout_handles = Rc::clone(&app_layout_card_handles);
        let layout_canvases = Rc::clone(&app_layout_canvases);
        let last_tool = Rc::clone(&last_rendered_tool);
        let fs_flag_ref = Rc::clone(&is_fullscreen);
        let relayout_studio = Rc::clone(&studio_live_relayout);
        let self_slot = Rc::clone(&refresh_apps_ui_slot);
        let prov = provider.clone();
        Rc::new(move || {
            let cur = sel_slug.borrow().clone();
            let all_ov = soberano_theme_style::read_all_app_theme_overrides();
            let ov = all_ov
                .iter()
                .find(|(s, _)| s == &cur)
                .map(|(_, o)| o.clone())
                .unwrap_or_default();
            sel_mat.set(ov.material);
            sel_op.set(ov.opacity);

            let meta = soberano_theme_style::SUITE_APPS
                .iter()
                .find(|a| a.slug == cur)
                .unwrap_or(&soberano_theme_style::SUITE_APPS[0]);
            let cur_lay_slug = ov.layout.as_deref().unwrap_or("auto");
            let layouts = soberano_theme_style::tool_layouts(&cur);
            let lay_title = layouts
                .iter()
                .find(|l| l.slug == cur_lay_slug)
                .map(|l| l.title)
                .unwrap_or("Padrão");
            let mat_title = soberano_theme_style::SUITE_MATERIALS
                .iter()
                .find(|m| m.material == ov.material)
                .map(|m| m.title)
                .unwrap_or("Tema do Sistema");
            let op_txt = ov
                .opacity
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "Automática".to_string());
            let status_txt = if ov.is_default() {
                format!(
                    "{} — Layout: {lay_title} • Tema do Sistema • {} ferramenta(s) personalizada(s)",
                    meta.title,
                    all_ov.len()
                )
            } else {
                format!(
                    "{} — Layout: {lay_title} • Material: {mat_title} • Transparência: {op_txt}",
                    meta.title
                )
            };
            st_lbl.set_text(&status_txt);

            for (slug, title, b) in pills.borrow().iter() {
                let is_custom = all_ov.iter().any(|(s, o)| s == slug && !o.is_default());
                b.set_label(&if is_custom {
                    format!("✦ {title}")
                } else {
                    (*title).to_string()
                });
                if *slug == cur {
                    b.add_css_class("ts-tab-active");
                } else {
                    b.remove_css_class("ts-tab-active");
                }
            }

            for (mat, b) in mat_pills.borrow().iter() {
                if *mat == ov.material {
                    b.add_css_class("ts-tab-active");
                } else {
                    b.remove_css_class("ts-tab-active");
                }
            }

            for (op_val, b) in op_btns.borrow().iter() {
                if *op_val == ov.opacity {
                    b.add_css_class("ts-tab-active");
                } else {
                    b.remove_css_class("ts-tab-active");
                }
            }

            // Rebuild visual layout cards whenever user switches to a different Ferramenta Soberana
            if *last_tool.borrow() != cur {
                *last_tool.borrow_mut() = cur.clone();
                while let Some(child) = layout_flow.first_child() {
                    layout_flow.remove(&child);
                }
                layout_handles.borrow_mut().clear();
                layout_canvases.borrow_mut().clear();

                let cols = if layouts.len() >= 5 { 3 } else { 2 };
                layout_flow.set_min_children_per_line(cols);
                layout_flow.set_max_children_per_line(cols);
                let cv_h = if fs_flag_ref.get() { 164 } else { 118 };

                for lm in layouts {
                    let btn = Button::new();
                    btn.add_css_class("ts-preset-card");
                    let col = GtkBox::new(Orientation::Vertical, 6);

                    let canvas = gtk4::DrawingArea::new();
                    canvas.set_content_width(264);
                    canvas.set_content_height(cv_h);
                    canvas.set_hexpand(true);
                    let tool_for_draw = cur.clone();
                    let lay_slug_draw = lm.slug;
                    let mat_draw = Rc::clone(&sel_mat);
                    let op_draw = Rc::clone(&sel_op);
                    canvas.set_draw_func(move |_, cr, w, h| {
                        draw_suite_material_preview(
                            cr,
                            w as f64,
                            h as f64,
                            &tool_for_draw,
                            Some(lay_slug_draw),
                            mat_draw.get().slug(),
                            op_draw.get(),
                            preview_palette,
                        );
                    });
                    col.append(&canvas);

                    let top_r = GtkBox::new(Orientation::Horizontal, 6);
                    let name_lbl = Label::new(Some(lm.title));
                    name_lbl.add_css_class("ts-card-name");
                    name_lbl.set_halign(gtk4::Align::Start);
                    name_lbl.set_hexpand(true);
                    let badge = Label::new(Some(lm.badge));
                    badge.add_css_class("ts-chip");
                    top_r.append(&name_lbl);
                    top_r.append(&badge);

                    let desc_lbl = Label::new(Some(lm.summary));
                    desc_lbl.add_css_class("ts-card-sub");
                    desc_lbl.set_halign(gtk4::Align::Start);
                    desc_lbl.set_wrap(true);
                    desc_lbl.set_xalign(0.0);

                    col.append(&top_r);
                    col.append(&desc_lbl);
                    btn.set_child(Some(&col));

                    let tool_click = cur.clone();
                    let l_click = lm.slug;
                    let self_ref = Rc::clone(&self_slot);
                    btn.connect_clicked(move |_| {
                        let mut next_ov =
                            soberano_theme_style::read_app_theme_override(&tool_click);
                        next_ov.layout = if l_click == "auto" {
                            None
                        } else {
                            Some(l_click.to_string())
                        };
                        let _ =
                            soberano_theme_style::write_app_theme_override(&tool_click, &next_ov);
                        if let Some(f) = self_ref.borrow().as_ref() {
                            f();
                        }
                    });

                    layout_handles.borrow_mut().push((
                        lm.slug,
                        lm.badge,
                        btn.clone(),
                        badge,
                        canvas.clone(),
                    ));
                    layout_canvases.borrow_mut().push(canvas);

                    let child = gtk4::FlowBoxChild::new();
                    child.set_child(Some(&btn));
                    layout_flow.insert(&child, -1);
                }
            }

            for (l_slug, default_badge, b, badge, canvas) in layout_handles.borrow().iter() {
                let active = *l_slug == cur_lay_slug;
                if active {
                    b.add_css_class("ts-preset-active");
                    badge.set_text("ATIVO");
                    badge.add_css_class("ts-chip-accent");
                } else {
                    b.remove_css_class("ts-preset-active");
                    badge.set_text(default_badge);
                    badge.remove_css_class("ts-chip-accent");
                }
                canvas.queue_draw();
            }

            if cur == "studio" {
                prov.load_from_string(&build_css(active_theme));
                if let Some(relayout) = relayout_studio.borrow().as_ref() {
                    relayout();
                }
            }
        })
    };
    *refresh_apps_ui_slot.borrow_mut() = Some(Rc::clone(&refresh_apps_ui));

    for app_meta in soberano_theme_style::SUITE_APPS {
        let b = Button::with_label(app_meta.title);
        b.add_css_class("ts-tab-btn");
        b.set_tooltip_text(Some(app_meta.summary));
        let sel = Rc::clone(&selected_app_slug);
        let ref_fn = Rc::clone(&refresh_apps_ui);
        let slug_s = app_meta.slug;
        b.connect_clicked(move |_| {
            *sel.borrow_mut() = slug_s.to_string();
            ref_fn();
        });
        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&b));
        app_selector_flow.insert(&child, -1);
        app_pill_handles
            .borrow_mut()
            .push((app_meta.slug, app_meta.title, b));
        apps_search_cards.push((
            format!(
                "ferramenta ferramentas soberana tool app {} {} {}",
                app_meta.slug, app_meta.title, app_meta.summary
            )
            .to_ascii_lowercase(),
            child,
        ));
    }

    for mm in soberano_theme_style::SUITE_MATERIALS {
        let b = Button::with_label(mm.title);
        b.add_css_class("ts-tab-btn");
        b.add_css_class("ts-mat-btn");
        b.set_tooltip_text(Some(mm.summary));
        let sel = Rc::clone(&selected_app_slug);
        let ref_fn = Rc::clone(&refresh_apps_ui);
        let mat_val = mm.material;
        b.connect_clicked(move |_| {
            let app_s = sel.borrow().clone();
            let mut ov = soberano_theme_style::read_app_theme_override(&app_s);
            ov.material = mat_val;
            let _ = soberano_theme_style::write_app_theme_override(&app_s, &ov);
            ref_fn();
        });
        let cell = gtk4::FlowBoxChild::new();
        cell.set_focusable(false);
        cell.set_child(Some(&b));
        tool_mat_flow.insert(&cell, -1);
        tool_mat_btn_handles.borrow_mut().push((mm.material, b));
    }

    for (val, txt) in [
        (None, "Do Sistema"),
        (Some(70u8), "70% Vidro"),
        (Some(80u8), "80% Suave"),
        (Some(88u8), "88% Equil."),
        (Some(94u8), "94% Fosco"),
        (Some(100u8), "100% Sólido"),
    ] {
        let b = Button::with_label(txt);
        b.add_css_class("ts-tab-btn");
        let sel = Rc::clone(&selected_app_slug);
        let ref_fn = Rc::clone(&refresh_apps_ui);
        b.connect_clicked(move |_| {
            let app_s = sel.borrow().clone();
            let mut ov = soberano_theme_style::read_app_theme_override(&app_s);
            ov.opacity = val;
            let _ = soberano_theme_style::write_app_theme_override(&app_s, &ov);
            ref_fn();
        });
        app_op_bar.append(&b);
        app_op_handles.borrow_mut().push((val, b));
    }

    {
        let sel = Rc::clone(&selected_app_slug);
        let closer = Rc::clone(&close_window);
        btn_open_app.connect_clicked(move |_| {
            let slug = sel.borrow().clone();
            if let Some(meta) = soberano_theme_style::SUITE_APPS.iter().find(|a| a.slug == slug) {
                if slug != "studio" {
                    closer();
                    spawn_suite_app_detached(&slug, meta.bin_name);
                }
            }
        });
    }
    {
        let sel = Rc::clone(&selected_app_slug);
        let ref_fn = Rc::clone(&refresh_apps_ui);
        btn_reset_one.connect_clicked(move |_| {
            let slug = sel.borrow().clone();
            let _ = soberano_theme_style::write_app_theme_override(
                &slug,
                &soberano_theme_style::AppThemeOverride::default(),
            );
            ref_fn();
        });
    }
    {
        let ref_fn = Rc::clone(&refresh_apps_ui);
        let relayout_studio = Rc::clone(&studio_live_relayout);
        let prov = provider.clone();
        btn_reset_all_apps.connect_clicked(move |_| {
            let _ = soberano_theme_style::reset_all_app_theme_overrides();
            prov.load_from_string(&build_css(active_theme));
            if let Some(rl) = relayout_studio.borrow().as_ref() {
                rl();
            }
            ref_fn();
        });
    }

    apps_page.append(&app_selector_flow);
    apps_page.append(&tool_mat_bar);
    apps_page.append(&app_op_bar);
    let apps_scroll = ScrolledWindow::new();
    apps_scroll.set_vexpand(true);
    apps_scroll.set_hexpand(true);
    apps_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    apps_scroll.set_child(Some(&apps_mat_flow));
    apps_page.append(&apps_scroll);
    refresh_apps_ui();
    stack.add_named(&apps_page, Some("apps"));

    // --- Tab 3: GitHub Theme Store (Sob demanda, SHA-256 verificado) ---
    enum StoreMsg {
        Registry(Result<(StoreRegistry, bool), String>),
        Preview(String, PathBuf),
        Emblem(String, PathBuf),
        Installed {
            slug: String,
            apply: bool,
            res: Result<String, String>,
        },
        Removed {
            slug: String,
            res: Result<bool, String>,
        },
        UpgradedAll {
            res: Result<StoreUpgradeReport, String>,
        },
    }

    let (store_tx, store_rx) = mpsc::channel::<StoreMsg>();
    let store_page = GtkBox::new(Orientation::Vertical, 10);
    store_page.set_vexpand(true);
    store_page.set_hexpand(true);

    let store_bar = GtkBox::new(Orientation::Horizontal, 8);
    store_bar.add_css_class("ts-store-bar");
    let (reg_url_display, _) = resolve_registry_url();
    let store_status_lbl = Label::new(Some("Clique na aba Loja para consultar o catálogo GitHub (SHA-256 verificado)."));
    store_status_lbl.add_css_class("ts-store-status");
    store_status_lbl.set_halign(gtk4::Align::Start);
    store_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    store_status_lbl.set_hexpand(true);
    let btn_upgrade_all = Button::with_label("⬆ Atualizar temas");
    btn_upgrade_all.add_css_class("ts-action-primary");
    btn_upgrade_all.set_visible(false);
    let btn_refresh_store = Button::with_label("↻ Recarregar catálogo");
    btn_refresh_store.add_css_class("ts-action-secondary");
    store_bar.append(&store_status_lbl);
    store_bar.append(&btn_upgrade_all);
    store_bar.append(&btn_refresh_store);
    store_page.append(&store_bar);

    let store_flow = FlowBox::new();
    store_flow.set_valign(gtk4::Align::Start);
    store_flow.set_max_children_per_line(2);
    store_flow.set_min_children_per_line(2);
    store_flow.set_homogeneous(true);
    store_flow.set_column_spacing(10);
    store_flow.set_row_spacing(10);
    store_flow.set_selection_mode(gtk4::SelectionMode::None);

    let store_scroll = ScrolledWindow::new();
    store_scroll.set_vexpand(true);
    store_scroll.set_hexpand(true);
    store_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    store_scroll.set_child(Some(&store_flow));
    store_page.append(&store_scroll);
    stack.add_named(&store_page, Some("store"));

    let store_cards_rc: Rc<RefCell<Vec<(String, gtk4::FlowBoxChild)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let store_pics_rc: Rc<RefCell<HashMap<String, Picture>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let store_emblems_rc: Rc<RefCell<HashMap<String, Image>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let store_loaded = Rc::new(Cell::new(false));
    let store_entries_rc: Rc<RefCell<(Vec<StoreEntry>, bool)>> =
        Rc::new(RefCell::new((Vec::new(), false)));

    let trigger_store_fetch = {
        let tx = store_tx.clone();
        let lbl = store_status_lbl.clone();
        let loaded_flag = Rc::clone(&store_loaded);
        Rc::new(move |force: bool| {
            loaded_flag.set(true);
            lbl.set_text("Consultando catálogo remoto de temas (GitHub)...");
            let tx_bg = tx.clone();
            thread::spawn(move || {
                let res = fetch_registry(force);
                let _ = tx_bg.send(StoreMsg::Registry(res));
            });
        })
    };

    {
        let f = Rc::clone(&trigger_store_fetch);
        btn_refresh_store.connect_clicked(move |_| f(true));
    }

    {
        let tx = store_tx.clone();
        let lbl = store_status_lbl.clone();
        btn_upgrade_all.connect_clicked(move |b| {
            b.set_sensitive(false);
            lbl.set_text("Atualizando temas instalados da Loja (SHA-256)...");
            let tx_bg = tx.clone();
            thread::spawn(move || {
                let res = upgrade_installed_store_themes(false, None);
                let _ = tx_bg.send(StoreMsg::UpgradedAll { res });
            });
        });
    }

    let rebuild_store_grid: Rc<dyn Fn()> = {
        let flow = store_flow.clone();
        let cards_ref = Rc::clone(&store_cards_rc);
        let pics_ref = Rc::clone(&store_pics_rc);
        let emblems_ref = Rc::clone(&store_emblems_rc);
        let entries_ref = Rc::clone(&store_entries_rc);
        let status_lbl = store_status_lbl.clone();
        let upgrade_btn = btn_upgrade_all.clone();
        let search_for_store = search.clone();
        let tx_actions = store_tx.clone();
        let closer_store = Rc::clone(&close_window);
        let reg_url_str = reg_url_display.clone();
        let dotfiles_store = dotfiles.clone();
        let fs_flag_store = Rc::clone(&is_fullscreen);
        let win_store = window.clone();

        Rc::new(move || {
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            cards_ref.borrow_mut().clear();
            pics_ref.borrow_mut().clear();
            emblems_ref.borrow_mut().clear();

            let (entries, is_custom) = entries_ref.borrow().clone();
            let installed_now = list_installed_external_themes();
            let active_now = soberano_theme_style::active_external_slug();
            let active_variant_dark = crate::store::active_variant_dark();
            let q = search_for_store.text().trim().to_ascii_lowercase();

            if entries.is_empty() {
                upgrade_btn.set_visible(false);
                let empty = Label::new(Some(&format!(
                    "Nenhum tema remoto carregado ainda.\n\n\
                     Catálogo configurado: {reg_url_str}\n\
                     Empacote temas com tools/pack-theme.sh ou defina SOBERANO_STORE_URL."
                )));
                empty.add_css_class("ts-store-empty");
                empty.set_wrap(true);
                empty.set_halign(gtk4::Align::Fill);
                let child = gtk4::FlowBoxChild::new();
                child.set_child(Some(&empty));
                flow.insert(&child, -1);
                return;
            }

            let mut outdated_count = 0usize;
            for entry in entries {
                let installed_ext = installed_now.iter().find(|i| i.slug == entry.slug);
                let is_installed = installed_ext.is_some();
                let is_active = active_now.as_deref() == Some(entry.slug.as_str());
                let variant_available = installed_ext
                    .map(|ext| ext.has_variant())
                    .unwrap_or(false);
                let base_dark = installed_ext.map(|ext| !ext.matugen_light).unwrap_or(false);
                let current_dark = if is_active { active_variant_dark } else { base_dark };
                let has_update = installed_ext
                    .map(|loc| is_version_newer(&entry.version, &loc.version))
                    .unwrap_or(false);
                if has_update {
                    outdated_count += 1;
                }

                let card = GtkBox::new(Orientation::Vertical, 7);
                card.add_css_class("ts-store-card");
                if is_installed {
                    card.add_css_class("ts-store-installed");
                }

                let pic = Picture::new();
                pic.set_content_fit(ContentFit::Cover);
                let store_lay = compute_studio_grid_layout(
                    detect_monitor_width(&win_store),
                    fs_flag_store.get(),
                );
                pic.set_size_request(
                    if fs_flag_store.get() { -1 } else { 380 },
                    store_lay.store_thumb_h,
                );
                pic.set_hexpand(true);
                pic.set_vexpand(false);
                pic.set_valign(gtk4::Align::Start);
                pic.add_css_class("ts-thumb-wrap");
                pic.set_can_shrink(true);
                card.append(&pic);
                if is_active {
                    if let Some(inst) = installed_ext {
                        let dpath = inst.preview_path_for(current_dark);
                        if let Ok(pb) = Pixbuf::from_file_at_scale(&dpath, 576, 260, false) {
                            #[allow(deprecated)]
                            let tex = gdk::Texture::for_pixbuf(&pb);
                            pic.set_paintable(Some(&tex));
                        } else {
                            pic.set_filename(Some(&dpath));
                        }
                    }
                }

                let row1 = GtkBox::new(Orientation::Horizontal, 6);
                let cached_emblem = store_emblems_dir().join(format!("{}-symbolic.svg", entry.slug));
                let local_emblem = installed_ext.map(|ext| ext.dir.join(&ext.dash_icon));
                let initial_svg = local_emblem
                    .as_deref()
                    .filter(|p| p.is_file())
                    .or_else(|| cached_emblem.is_file().then_some(cached_emblem.as_path()));
                let emblem_img = load_emblem_image_sized(
                    &dotfiles_store,
                    Some(&entry.slug),
                    initial_svg,
                    "",
                    18,
                );
                let needs_emblem_fetch = initial_svg.is_none();
                row1.append(&emblem_img);

                let name_lbl = Label::new(Some(&entry.name));
                name_lbl.add_css_class("ts-card-name");
                name_lbl.set_halign(gtk4::Align::Start);
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                name_lbl.set_hexpand(true);
                row1.append(&name_lbl);
                if is_active {
                    row1.append(&make_chip("ATIVO", true));
                } else if is_installed {
                    row1.append(&make_chip("INSTALADO", true));
                }
                if has_update {
                    row1.append(&make_chip(&format!("↻ v{}", entry.version), true));
                }
                if is_installed && variant_available {
                    row1.append(&make_chip(
                        if current_dark { "ESCURO" } else { "CLARO" },
                        is_active && current_dark,
                    ));
                }
                row1.append(&make_chip(&format_size_mb(entry.size_bytes), false));
                card.append(&row1);

                let ver_text = match installed_ext {
                    Some(loc) if has_update => format!("v{} → v{}", loc.version, entry.version),
                    _ => format!("v{}", entry.version),
                };
                let sub_lbl = Label::new(Some(&format!(
                    "{}  •  {ver_text} por {}",
                    if entry.tagline.is_empty() {
                        "Pacote declarativo Soberano"
                    } else {
                        entry.tagline.as_str()
                    },
                    if entry.author.is_empty() {
                        "Soberano"
                    } else {
                        entry.author.as_str()
                    }
                )));
                sub_lbl.add_css_class("ts-card-sub");
                sub_lbl.set_halign(gtk4::Align::Start);
                sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                card.append(&sub_lbl);

                let chips = GtkBox::new(Orientation::Horizontal, 4);
                for tag in entry.tags.iter().take(4) {
                    chips.append(&make_chip(tag, false));
                }
                chips.append(&make_chip("SHA-256", false));
                card.append(&chips);

                let actions = GtkBox::new(Orientation::Horizontal, 6);
                if is_installed {
                    if has_update {
                        let upd_label = if is_active {
                            "⬆ Atualizar & Aplicar"
                        } else {
                            "⬆ Atualizar"
                        };
                        let btn_upd = Button::with_label(upd_label);
                        btn_upd.add_css_class("ts-action-primary");
                        btn_upd.set_hexpand(true);
                        let eu = entry.clone();
                        let txu = tx_actions.clone();
                        let stu = status_lbl.clone();
                        btn_upd.connect_clicked(move |b| {
                            b.set_sensitive(false);
                            stu.set_text(&format!(
                                "Atualizando '{}' para v{} (SHA-256)...",
                                eu.name, eu.version
                            ));
                            let ec = eu.clone();
                            let tx = txu.clone();
                            let apply_now = is_active;
                            thread::spawn(move || {
                                let res = install_store_theme(&ec, is_custom).map(|t| t.name);
                                let _ = tx.send(StoreMsg::Installed {
                                    slug: ec.slug,
                                    apply: apply_now,
                                    res,
                                });
                            });
                        });
                        actions.append(&btn_upd);
                    }

                    if !has_update || !is_active {
                        let btn_apply = Button::with_label("✓ Aplicar");
                        btn_apply.add_css_class(if has_update {
                            "ts-action-secondary"
                        } else {
                            "ts-action-primary"
                        });
                        if !has_update {
                            btn_apply.set_hexpand(true);
                        }
                        let slug_a = entry.slug.clone();
                        let cl = Rc::clone(&closer_store);
                        btn_apply.connect_clicked(move |_| {
                            cl();
                            spawn_self_detached(&[format!("ext:{slug_a}")]);
                        });
                        actions.append(&btn_apply);
                    }

                    if variant_available {
                        let target = if current_dark { "light" } else { "dark" };
                        let btn_var = Button::with_label(if current_dark {
                            "☀ Claro"
                        } else {
                            "🌙 Escuro"
                        });
                        btn_var.add_css_class("ts-action-secondary");
                        btn_var.set_tooltip_text(Some("Alternar entre a variante clara e a escura"));
                        let slug_v = entry.slug.clone();
                        let cl_v = Rc::clone(&closer_store);
                        btn_var.connect_clicked(move |_| {
                            cl_v();
                            spawn_self_detached(&[format!("ext:{slug_v}"), target.to_string()]);
                        });
                        actions.append(&btn_var);
                    }

                    let btn_rm = Button::with_label(if has_update && !is_active {
                        "✕"
                    } else {
                        "✕ Remover"
                    });
                    btn_rm.set_tooltip_text(Some("Remover tema instalado"));
                    btn_rm.add_css_class("ts-action-danger");
                    let slug_r = entry.slug.clone();
                    let tx_r = tx_actions.clone();
                    let st_r = status_lbl.clone();
                    btn_rm.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        st_r.set_text(&format!("Removendo '{}'...", slug_r));
                        let s = slug_r.clone();
                        let tx = tx_r.clone();
                        thread::spawn(move || {
                            let res = remove_external_theme(&s);
                            let _ = tx.send(StoreMsg::Removed { slug: s, res });
                        });
                    });
                    actions.append(&btn_rm);
                } else {
                    let btn_inst_apply = Button::with_label("⬇ Instalar & Aplicar");
                    btn_inst_apply.add_css_class("ts-action-primary");
                    btn_inst_apply.set_hexpand(true);
                    let e1 = entry.clone();
                    let tx1 = tx_actions.clone();
                    let st1 = status_lbl.clone();
                    btn_inst_apply.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        st1.set_text(&format!(
                            "Baixando '{}' e validando SHA-256...",
                            e1.name
                        ));
                        let ec = e1.clone();
                        let tx = tx1.clone();
                        thread::spawn(move || {
                            let res = install_store_theme(&ec, is_custom).map(|t| t.name);
                            let _ = tx.send(StoreMsg::Installed {
                                slug: ec.slug,
                                apply: true,
                                res,
                            });
                        });
                    });

                    let btn_inst_only = Button::with_label("⬇ Baixar");
                    btn_inst_only.add_css_class("ts-action-secondary");
                    let e2 = entry.clone();
                    let tx2 = tx_actions.clone();
                    let st2 = status_lbl.clone();
                    btn_inst_only.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        st2.set_text(&format!("Baixando '{}'...", e2.name));
                        let ec = e2.clone();
                        let tx = tx2.clone();
                        thread::spawn(move || {
                            let res = install_store_theme(&ec, is_custom).map(|t| t.name);
                            let _ = tx.send(StoreMsg::Installed {
                                slug: ec.slug,
                                apply: false,
                                res,
                            });
                        });
                    });
                    actions.append(&btn_inst_apply);
                    actions.append(&btn_inst_only);
                }
                card.append(&actions);

                let child = gtk4::FlowBoxChild::new();
                child.set_child(Some(&card));
                let hay = format!(
                    "{} {} {} {} {}",
                    entry.slug,
                    entry.name,
                    entry.tagline,
                    entry.author,
                    entry.tags.join(" ")
                )
                .to_ascii_lowercase();
                child.set_visible(q.is_empty() || hay.contains(&q));
                flow.insert(&child, -1);

                cards_ref.borrow_mut().push((hay, child));
                pics_ref.borrow_mut().insert(entry.slug.clone(), pic);
                emblems_ref.borrow_mut().insert(entry.slug.clone(), emblem_img);

                if needs_emblem_fetch {
                    let e_em = entry.clone();
                    let tx_em = tx_actions.clone();
                    thread::spawn(move || {
                        if let Some(p) = download_store_emblem(&e_em, is_custom) {
                            let _ = tx_em.send(StoreMsg::Emblem(e_em.slug, p));
                        }
                    });
                }

                // Kick off async preview fetch (cached on disk)
                // Active themes already loaded their local variant preview synchronously.
                if !is_active && !entry.preview_url.is_empty() {
                    let e_prev = entry.clone();
                    let tx_prev = tx_actions.clone();
                    thread::spawn(move || {
                        if let Some(p) = download_store_preview(&e_prev, is_custom) {
                            let _ = tx_prev.send(StoreMsg::Preview(e_prev.slug, p));
                        }
                    });
                }
            }
            if outdated_count > 0 {
                upgrade_btn.set_label(&format!("⬆ Atualizar instalados ({outdated_count})"));
                upgrade_btn.set_sensitive(true);
                upgrade_btn.set_visible(true);
            } else {
                upgrade_btn.set_visible(false);
            }
        })
    };

    // Poll Store worker messages on GTK4 main loop (thread-safe, 80ms)
    {
        let status_lbl = store_status_lbl.clone();
        let entries_ref = Rc::clone(&store_entries_rc);
        let pics_ref = Rc::clone(&store_pics_rc);
        let emblems_ref = Rc::clone(&store_emblems_rc);
        let rebuild = Rc::clone(&rebuild_store_grid);
        let closer_rx = Rc::clone(&close_window);
        glib::timeout_add_local(Duration::from_millis(80), move || {
            while let Ok(msg) = store_rx.try_recv() {
                match msg {
                    StoreMsg::Registry(Ok((reg, is_custom))) => {
                        let n = reg.themes.len();
                        let updated = if reg.updated_at.is_empty() {
                            String::new()
                        } else {
                            format!(" • atualizado {}", reg.updated_at)
                        };
                        status_lbl.set_text(&format!(
                            "Loja Soberano: {n} tema(s) verificado(s) com SHA-256{updated}"
                        ));
                        *entries_ref.borrow_mut() = (reg.themes, is_custom);
                        rebuild();
                    }
                    StoreMsg::Registry(Err(err)) => {
                        status_lbl.set_text(&format!("Catálogo offline/indisponível: {err}"));
                        *entries_ref.borrow_mut() = (Vec::new(), false);
                        rebuild();
                    }
                    StoreMsg::Preview(slug, path) => {
                        if let Some(pic) = pics_ref.borrow().get(&slug) {
                            if let Ok(pb) = Pixbuf::from_file_at_scale(&path, 576, 260, false) {
                                #[allow(deprecated)]
                                let tex = gdk::Texture::for_pixbuf(&pb);
                                pic.set_paintable(Some(&tex));
                            } else {
                                pic.set_filename(Some(&path));
                            }
                        }
                    }
                    StoreMsg::Emblem(slug, path) => {
                        if let Some(img) = emblems_ref.borrow().get(&slug) {
                            img.set_from_file(Some(&path));
                        }
                    }
                    StoreMsg::Installed { slug, apply, res } => match res {
                        Ok(name) => {
                            status_lbl.set_text(&format!("✓ '{name}' instalado e validado (SHA-256 OK)."));
                            if apply {
                                closer_rx();
                                spawn_self_detached(&[format!("ext:{slug}")]);
                                return glib::ControlFlow::Break;
                            }
                            rebuild();
                        }
                        Err(err) => {
                            status_lbl.set_text(&format!("✗ Erro ao instalar '{slug}': {err}"));
                            rebuild();
                        }
                    },
                    StoreMsg::Removed { slug, res } => match res {
                        Ok(was_active) => {
                            status_lbl.set_text(&format!("✓ Tema '{slug}' removido."));
                            if was_active {
                                spawn_self_detached(&["1".to_string()]);
                            }
                            rebuild();
                        }
                        Err(err) => {
                            status_lbl.set_text(&format!("✗ Erro ao remover '{slug}': {err}"));
                            rebuild();
                        }
                    },
                    StoreMsg::UpgradedAll { res } => match res {
                        Ok(report) => {
                            if !report.failed.is_empty() {
                                let first_err = &report.failed[0].1;
                                status_lbl.set_text(&format!(
                                    "✓ {} atualizado(s) • ✗ {} falha(s): {first_err}",
                                    report.updated.len(),
                                    report.failed.len()
                                ));
                            } else if report.updated.is_empty() {
                                status_lbl.set_text("✓ Todos os temas instalados da Loja já estão atualizados.");
                            } else {
                                status_lbl.set_text(&format!(
                                    "✓ {} tema(s) da Loja atualizado(s) com SHA-256 OK.",
                                    report.updated.len()
                                ));
                            }
                            if let Some(active_slug) = report.active_updated {
                                closer_rx();
                                spawn_self_detached(&[format!("ext:{active_slug}")]);
                                return glib::ControlFlow::Break;
                            }
                            rebuild();
                        }
                        Err(err) => {
                            status_lbl.set_text(&format!("✗ Erro ao atualizar temas da Loja: {err}"));
                            rebuild();
                        }
                    },
                }
            }
            glib::ControlFlow::Continue
        });
    }

    studio_main_col.append(&stack);
    studio_body_split.append(&studio_sidebar);
    studio_body_split.append(&studio_main_col);
    shell.append(&studio_body_split);

    let studio_bottom_dock = GtkBox::new(Orientation::Horizontal, 8);
    studio_bottom_dock.add_css_class("ts-bottom-dock");
    studio_bottom_dock.set_halign(gtk4::Align::Center);
    studio_bottom_dock.set_visible(false);
    shell.append(&studio_bottom_dock);

    // Tab switching state (7 tabs: Temas / Barras / Menu / Bloqueio / Steam / Apps / Loja)
    let set_tab = {
        let st = stack.clone();
        let b1 = tab_themes.clone();
        let b2 = tab_presets.clone();
        let b_menu = tab_menu.clone();
        let b3 = tab_lock.clone();
        let b_steam = tab_steam.clone();
        let b_apps = tab_apps.clone();
        let b4 = tab_store.clone();
        let loaded_flag = Rc::clone(&store_loaded);
        let fetcher = Rc::clone(&trigger_store_fetch);
        Rc::new(move |tab: PickerTab| {
            b1.remove_css_class("ts-tab-active");
            b2.remove_css_class("ts-tab-active");
            b_menu.remove_css_class("ts-tab-active");
            b3.remove_css_class("ts-tab-active");
            b_steam.remove_css_class("ts-tab-active");
            b_apps.remove_css_class("ts-tab-active");
            b4.remove_css_class("ts-tab-active");
            match tab {
                PickerTab::Themes => {
                    st.set_visible_child_name("themes");
                    b1.add_css_class("ts-tab-active");
                }
                PickerTab::Presets => {
                    st.set_visible_child_name("presets");
                    b2.add_css_class("ts-tab-active");
                }
                PickerTab::Menu => {
                    st.set_visible_child_name("menu");
                    b_menu.add_css_class("ts-tab-active");
                }
                PickerTab::Lock => {
                    st.set_visible_child_name("lock");
                    b3.add_css_class("ts-tab-active");
                }
                PickerTab::Steam => {
                    st.set_visible_child_name("steam");
                    b_steam.add_css_class("ts-tab-active");
                }
                PickerTab::Apps => {
                    st.set_visible_child_name("apps");
                    b_apps.add_css_class("ts-tab-active");
                }
                PickerTab::Store => {
                    st.set_visible_child_name("store");
                    b4.add_css_class("ts-tab-active");
                    if !loaded_flag.get() {
                        fetcher(false);
                    }
                }
            }
        })
    };
    set_tab(initial_tab);
    {
        let f = Rc::clone(&set_tab);
        tab_themes.connect_clicked(move |_| f(PickerTab::Themes));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_presets.connect_clicked(move |_| f(PickerTab::Presets));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_menu.connect_clicked(move |_| f(PickerTab::Menu));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_lock.connect_clicked(move |_| f(PickerTab::Lock));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_steam.connect_clicked(move |_| f(PickerTab::Steam));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_apps.connect_clicked(move |_| f(PickerTab::Apps));
    }
    {
        let f = Rc::clone(&set_tab);
        tab_store.connect_clicked(move |_| f(PickerTab::Store));
    }
    {
        let closer = Rc::clone(&close_window);
        btn_close.connect_clicked(move |_| closer());
    }

    // Live Search Filter (covers Temas + Barras + Menu + Bloqueio + Loja simultaneously)
    {
        let tc = Rc::new(theme_cards);
        let pc = Rc::new(preset_cards);
        let mc = Rc::new(menu_cards);
        let lc = Rc::new(lock_cards);
        let stc = Rc::new(steam_cards);
        let apc = Rc::new(apps_search_cards);
        let sc = Rc::clone(&store_cards_rc);
        search.connect_search_changed(move |entry| {
            let q = entry.text().trim().to_ascii_lowercase();
            for (hay, child) in tc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in pc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in mc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in lc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in stc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in apc.iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
            for (hay, child) in sc.borrow().iter() {
                child.set_visible(q.is_empty() || hay.contains(&q));
            }
        });
    }

    // Async Thumbnail Loader (background thread -> glib MainContext)
    let thumb_dir = cache_dir().join("soberano-theme-thumbs-v2");
    let theme_pics: Vec<Picture> = thumb_slots.iter().map(|(_, _, p)| p.clone()).collect();
    let slots_map: Rc<RefCell<Vec<(String, Picture)>>> = Rc::new(RefCell::new(
        thumb_slots
            .iter()
            .map(|(key, _, pic)| (key.clone(), pic.clone()))
            .collect(),
    ));
    let jobs: Vec<(String, PathBuf)> = thumb_slots
        .into_iter()
        .map(|(key, p, _)| (key, p))
        .collect();
    type ThumbSlotList = RefCell<Option<Rc<RefCell<Vec<(String, Picture)>>>>>;
    thread_local! {
        static THUMB_SLOTS: ThumbSlotList = const { RefCell::new(None) };
    }
    THUMB_SLOTS.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&slots_map)));

    thread::spawn(move || {
        for (key, wp_path) in jobs {
            if let Some(thumb_path) = ensure_thumb_named(&wp_path, &thumb_dir, &key) {
                let k_ui = key.clone();
                glib::MainContext::default().invoke(move || {
                    THUMB_SLOTS.with(|cell| {
                        if let Some(list) = cell.borrow().as_ref() {
                            if let Some((_, pic)) = list.borrow().iter().find(|(k, _)| k == &k_ui) {
                                pic.set_filename(Some(&thumb_path));
                            }
                        }
                    });
                });
            }
        }
    });

    // Backdrop + Fullscreen layout controller + Click-outside close + Esc/F11 shortcuts
    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("ts-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);
    backdrop.set_valign(gtk4::Align::Fill);
    backdrop.set_halign(gtk4::Align::Fill);
    shell.set_vexpand(true);
    shell.set_hexpand(true);
    backdrop.append(&shell);
    window.set_child(Some(&backdrop));

    let last_applied_width = Rc::new(Cell::new(0i32));
    let apply_fullscreen_mode: Rc<dyn Fn(bool)> = {
        let win_fs = window.clone();
        let bd_fs = backdrop.clone();
        let sh_fs = shell.clone();
        let btn_fs = btn_fullscreen.clone();
        let tf_fs = theme_flow.clone();
        let pf_fs = preset_flow.clone();
        let mf_fs = menu_flow.clone();
        let lf_fs = lock_flow.clone();
        let stf_fs = steam_flow.clone();
        let srf_fs = store_flow.clone();
        let amf_fs = apps_mat_flow.clone();
        let asf_fs = app_selector_flow.clone();
        let mmf_fs = mat_flow.clone();
        let theme_pics_fs = theme_pics;
        let preset_cvs_fs = preset_canvases;
        let menu_cvs_fs = Rc::clone(&menu_canvases);
        let lock_cvs_fs = Rc::clone(&lock_canvases);
        let steam_cvs_fs = Rc::clone(&steam_canvases);
        let app_lay_cvs_fs = Rc::clone(&app_layout_canvases);
        let store_pics_fs = Rc::clone(&store_pics_rc);
        let last_w_fs = Rc::clone(&last_applied_width);
        let hdr_fs = hdr.clone();
        let sub_fs = sub.clone();
        let tabs_fs = tabs_box.clone();
        let body_split_fs = studio_body_split.clone();
        let main_col_fs = studio_main_col.clone();
        let sb_fs = studio_sidebar.clone();
        let bdock_fs = studio_bottom_dock.clone();
        let btn_full_fs = btn_fullscreen.clone();
        let sel_tool_fs = Rc::clone(&selected_app_slug);
        Rc::new(move |fs: bool| {
            let mon_w = detect_monitor_width(&win_fs);
            last_w_fs.set(mon_w);
            let studio_lay = soberano_theme_style::read_tool_layout("studio");
            let mut lay = compute_studio_grid_layout(mon_w, fs);

            // Helper: move tabs cleanly to header, sidebar, or bottom dock
            let move_tabs_to = |target: &GtkBox, orient: Orientation, after: Option<&gtk4::Widget>| {
                if tabs_fs.parent().as_ref() != Some(target.upcast_ref::<gtk4::Widget>()) {
                    if let Some(p) = tabs_fs.parent().and_then(|w| w.downcast::<GtkBox>().ok()) {
                        p.remove(&tabs_fs);
                    }
                    tabs_fs.set_orientation(orient);
                    tabs_fs.set_spacing(6);
                    if let Some(a) = after {
                        target.insert_child_after(&tabs_fs, Some(a));
                    } else {
                        target.append(&tabs_fs);
                    }
                }
            };

            // Studio's own 10 real live structural layouts
            sh_fs.remove_css_class("ts-studio-compact");
            sh_fs.remove_css_class("ts-studio-minimal");
            sub_fs.set_visible(true);
            sb_fs.set_visible(false);
            bdock_fs.set_visible(false);

            match studio_lay.as_str() {
                "sidebar" => {
                    move_tabs_to(&sb_fs, Orientation::Vertical, None);
                    body_split_fs.reorder_child_after(&sb_fs, None::<&gtk4::Widget>);
                    sb_fs.set_visible(true);
                    if fs && lay.standard_cols > 3 {
                        lay.standard_cols -= 1;
                    }
                }
                "sidebar-right" => {
                    move_tabs_to(&sb_fs, Orientation::Vertical, None);
                    body_split_fs.reorder_child_after(&sb_fs, Some(&main_col_fs));
                    sb_fs.set_visible(true);
                    if fs && lay.standard_cols > 3 {
                        lay.standard_cols -= 1;
                    }
                }
                "sidebar-cinema" => {
                    move_tabs_to(&sb_fs, Orientation::Vertical, None);
                    body_split_fs.reorder_child_after(&sb_fs, None::<&gtk4::Widget>);
                    sb_fs.set_visible(true);
                    lay.standard_cols = lay.standard_cols.saturating_sub(1).max(2);
                    lay.wide_cols = lay.wide_cols.saturating_sub(1).max(2);
                    lay.thumb_h += 34;
                    lay.store_thumb_h += 34;
                }
                "bottom-nav" => {
                    move_tabs_to(&bdock_fs, Orientation::Horizontal, None);
                    bdock_fs.set_visible(true);
                }
                "showcase" => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                    lay.standard_cols = lay.standard_cols.saturating_sub(1).max(2);
                    lay.wide_cols = lay.wide_cols.saturating_sub(1).max(2);
                    lay.thumb_h += 34;
                    lay.store_thumb_h += 34;
                }
                "editorial" => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                    lay.standard_cols = 2;
                    lay.wide_cols = 2;
                    lay.thumb_h += 54;
                    lay.store_thumb_h += 48;
                }
                "compact" => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                    sh_fs.add_css_class("ts-studio-compact");
                    lay.standard_cols = (lay.standard_cols + 1).min(8);
                    lay.thumb_h = (lay.thumb_h - 18).max(106);
                }
                "wall" => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                    sh_fs.add_css_class("ts-studio-compact");
                    lay.standard_cols = (lay.standard_cols + 2).min(8);
                    lay.wide_cols = (lay.wide_cols + 1).min(5);
                    lay.thumb_h = (lay.thumb_h - 24).max(100);
                }
                "minimal" => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                    sh_fs.add_css_class("ts-studio-minimal");
                    sub_fs.set_visible(false);
                }
                _ => {
                    move_tabs_to(&hdr_fs, Orientation::Horizontal, btn_full_fs.prev_sibling().as_ref());
                }
            }

            if fs {
                sh_fs.set_halign(gtk4::Align::Fill);
                sh_fs.set_valign(gtk4::Align::Fill);
                sh_fs.set_size_request(-1, -1);
                sh_fs.add_css_class("ts-shell-fullscreen");
                bd_fs.add_css_class("ts-backdrop-fullscreen");
                btn_fs.set_icon_name("view-restore-symbolic");
                btn_fs.set_tooltip_text(Some("Voltar para janela compacta (F11)"));
                btn_fs.add_css_class("ts-fullscreen-active");
            } else {
                sh_fs.set_halign(gtk4::Align::Center);
                sh_fs.set_valign(gtk4::Align::Center);
                sh_fs.set_size_request(960, 636);
                sh_fs.remove_css_class("ts-shell-fullscreen");
                bd_fs.remove_css_class("ts-backdrop-fullscreen");
                btn_fs.set_icon_name("view-fullscreen-symbolic");
                btn_fs.set_tooltip_text(Some("Abrir em tela cheia (F11)"));
                btn_fs.remove_css_class("ts-fullscreen-active");
            }

            for flow in [&tf_fs, &pf_fs, &mf_fs, &lf_fs] {
                flow.set_min_children_per_line(lay.standard_cols);
                flow.set_max_children_per_line(lay.standard_cols);
            }
            stf_fs.set_min_children_per_line(lay.steam_cols);
            stf_fs.set_max_children_per_line(lay.steam_cols);
            srf_fs.set_min_children_per_line(lay.wide_cols);
            srf_fs.set_max_children_per_line(lay.wide_cols);

            let cur_tool_lays = soberano_theme_style::tool_layouts(&sel_tool_fs.borrow()).len();
            let tool_lay_cols = match studio_lay.as_str() {
                "editorial" => 2,
                "wall" => if fs { 5 } else { 3 },
                _ => if cur_tool_lays >= 5 {
                    if fs {
                        if mon_w >= 2400 { 5 } else { 3 }
                    } else {
                        2
                    }
                } else {
                    2
                },
            };
            amf_fs.set_min_children_per_line(tool_lay_cols);
            amf_fs.set_max_children_per_line(tool_lay_cols);
            asf_fs.set_min_children_per_line(lay.app_pills_min);
            asf_fs.set_max_children_per_line(lay.app_pills_max);
            mmf_fs.set_max_children_per_line(lay.menu_mats_max);

            let pic_w = if fs { -1 } else { THUMB_W };
            for pic in &theme_pics_fs {
                pic.set_size_request(pic_w, lay.thumb_h);
            }
            for cv in &preset_cvs_fs {
                cv.set_content_height(lay.thumb_h);
                cv.queue_draw();
            }
            for cv in menu_cvs_fs.borrow().iter() {
                cv.set_content_height(lay.thumb_h);
                cv.queue_draw();
            }
            for cv in lock_cvs_fs.borrow().iter() {
                cv.set_content_height(lay.thumb_h);
                cv.queue_draw();
            }
            for cv in steam_cvs_fs.borrow().iter() {
                cv.set_content_height(lay.steam_canvas_h);
                cv.queue_draw();
            }
            let tool_cv_h = if fs { 164 } else { 118 };
            for cv in app_lay_cvs_fs.borrow().iter() {
                cv.set_content_height(tool_cv_h);
                cv.queue_draw();
            }
            let store_w = if fs { -1 } else { 380 };
            for pic in store_pics_fs.borrow().values() {
                pic.set_size_request(store_w, lay.store_thumb_h);
            }
        })
    };
    {
        let fs_flag_rl = Rc::clone(&is_fullscreen);
        let apply_rl = Rc::clone(&apply_fullscreen_mode);
        *studio_live_relayout.borrow_mut() = Some(Rc::new(move || {
            apply_rl(fs_flag_rl.get());
        }));
    }

    let toggle_fullscreen: Rc<dyn Fn()> = {
        let flag = Rc::clone(&is_fullscreen);
        let apply = Rc::clone(&apply_fullscreen_mode);
        Rc::new(move || {
            let next = !flag.get();
            flag.set(next);
            let _ = write_studio_fullscreen_pref(next);
            apply(next);
        })
    };
    {
        let toggle = Rc::clone(&toggle_fullscreen);
        btn_fullscreen.connect_clicked(move |_| toggle());
    }
    apply_fullscreen_mode(is_fullscreen.get());

    let key_ctrl = EventControllerKey::new();
    {
        let closer = Rc::clone(&close_window);
        let toggle = Rc::clone(&toggle_fullscreen);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                closer();
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F11 {
                toggle();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(key_ctrl);

    let click_ctrl = GestureClick::new();
    click_ctrl.set_propagation_phase(gtk4::PropagationPhase::Bubble);
    {
        let closer = Rc::clone(&close_window);
        let bd = backdrop.clone();
        let sh = shell.clone();
        let fs_click = Rc::clone(&is_fullscreen);
        click_ctrl.connect_pressed(move |_, _, x, y| {
            if fs_click.get() {
                return;
            }
            let pt = Point::new(x as f32, y as f32);
            let inside = sh
                .compute_bounds(&bd)
                .map(|b| b.contains_point(&pt))
                .unwrap_or(false);
            if !inside {
                closer();
            }
        });
    }
    backdrop.add_controller(click_ctrl);

    // Single-instance Unix toggle socket
    if let Ok(listener) = UnixListener::bind(&sock_path) {
        let sock_clone = sock_path.clone();
        thread::spawn(move || {
            if listener.incoming().next().is_some() {
                glib::MainContext::default().invoke(move || {
                    let _ = fs::remove_file(&sock_clone);
                    if let Some(a) = gtk4::gio::Application::default() {
                        a.quit();
                    }
                });
            }
        });
    }

    window.present();
    {
        let win_post = window.clone();
        let fs_post = Rc::clone(&is_fullscreen);
        let last_w_post = Rc::clone(&last_applied_width);
        let apply_post = Rc::clone(&apply_fullscreen_mode);
        glib::timeout_add_local_once(Duration::from_millis(60), move || {
            if fs_post.get() {
                let real_w = detect_monitor_width(&win_post);
                if real_w != last_w_post.get() {
                    apply_post(true);
                }
            }
        });
    }
    search.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_fullscreen_grid_scales_cleanly_across_resolutions() {
        let compact = compute_studio_grid_layout(1920, false);
        assert_eq!(compact.standard_cols, 3);
        assert_eq!(compact.wide_cols, 2);
        assert_eq!(compact.apps_mat_cols, 3);
        assert_eq!(compact.thumb_h, THUMB_H);

        let fhd = compute_studio_grid_layout(1920, true);
        assert_eq!(fhd.standard_cols, 5);
        assert_eq!(fhd.steam_cols, 2);
        assert_eq!(fhd.wide_cols, 3);
        assert_eq!(fhd.apps_mat_cols, 3);
        assert_eq!(fhd.app_pills_max, 12);
        assert_eq!(fhd.menu_mats_max, 11);
        assert!(fhd.thumb_h > compact.thumb_h);
        assert!(fhd.store_thumb_h > compact.store_thumb_h);

        let qhd = compute_studio_grid_layout(2560, true);
        assert_eq!(qhd.standard_cols, 6);
        assert_eq!(qhd.steam_cols, 4);
        assert_eq!(qhd.wide_cols, 4);
        assert_eq!(qhd.apps_mat_cols, 4);

        let uhd = compute_studio_grid_layout(3840, true);
        assert_eq!(uhd.standard_cols, 7);
        assert_eq!(uhd.wide_cols, 5);

        let laptop = compute_studio_grid_layout(1366, true);
        assert_eq!(laptop.standard_cols, 3);
        assert_eq!(laptop.wide_cols, 2);
        assert_eq!(laptop.app_pills_max, 6);

        assert!(parse_fullscreen_flag("1\n"));
        assert!(parse_fullscreen_flag("true"));
        assert!(parse_fullscreen_flag("fullscreen"));
        assert!(!parse_fullscreen_flag("0"));
        assert!(!parse_fullscreen_flag(""));
    }

    #[test]
    fn studio_style_covers_all_23_themes_with_zero_hardcoded_hex_in_extra_css() {
        for id in 1..=23 {
            let st = studio_style(id);
            assert!(!st.studio_title.is_empty());
            assert!(
                !st.extra_css.contains('#'),
                "Theme {id} studio extra_css must not hardcode hex colors"
            );
            let css = build_css(id);
            assert!(css.contains("@accent_color"));
        }
        assert_eq!(studio_style(21).shell_radius, 0);
        assert_eq!(studio_style(23).shell_radius, 22);
    }

    #[test]
    fn official_theme_thumbnail_prefers_bespoke_preview_and_falls_back_to_wallpaper() {
        let root = std::env::temp_dir().join(format!("soberano-thumb-test-{}", std::process::id()));
        let preview_dir = root.join("assets/theme-previews");
        let wall_dir = root.join("wallpapers");
        fs::create_dir_all(&preview_dir).unwrap();
        fs::create_dir_all(&wall_dir).unwrap();
        let wallpaper = wall_dir.join("Mountain.webp");
        fs::write(&wallpaper, b"wall").unwrap();
        // No preview yet: falls back to the shared wallpaper.
        assert_eq!(official_theme_preview_path(&root, 1, "Mountain.webp"), wallpaper);
        // Bespoke preview present: wins over the wallpaper.
        let preview = preview_dir.join("theme-01.webp");
        fs::write(&preview, b"prev").unwrap();
        assert_eq!(official_theme_preview_path(&root, 1, "Mountain.webp"), preview);
        let _ = fs::remove_dir_all(&root);
    }
}
