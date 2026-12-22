//! Pure-CPU Cairo + PangoCairo renderer for Soberano Shell:
//! - Horizontal (Top/Bottom) and Vertical (Left/Right) bars across all 26 presets & 48 themes
//! - Theme-specific anti-reskin vector ornaments (Blueprint CAD ruler, Origami fold, Sakura notch,
//!   macOS frosted shelf, Cyberpunk/ROG chamfer, Baphomet gothic nodes, Chronos ticks, etc.)
//! - Clickable hit-testing regions for modules, individual workspaces, and systray items
//! - Native floating overlays: Calendar popup, Notifications Center, Media, Network, Tray DBusMenu,
//!   Toast notifications, Tooltips, and OSD.

use crate::config::{
    BarConfig, BorderLoc, ButtonVariant, LayoutEntry, Palette, Rgba, ThemeDna,
};
use crate::icons::{create_pango_layout, fallback_glyph, show_pango_layout, update_pango_layout, IconCache};
use crate::state::{
    format_bytes_rate, truncate_chars, ActivePopup, NotificationItem, OsdState, ShellState,
    TrayItem,
};
use cairo::{Context, Format, ImageSurface, LinearGradient, RadialGradient};
use chrono::{Datelike, Local, NaiveDate};
use pango::{FontDescription, Weight};

#[derive(Clone, Debug)]
pub enum HitTarget {
    Module {
        id: String,
        tooltip: String,
    },
    Workspace {
        id: i32,
    },
    TrayItem {
        key: String,
        title: String,
    },
    PopupAction {
        action: String,
    },
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub target: HitTarget,
}

impl HitRegion {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

fn set_rgba(cr: &Context, c: Rgba) {
    cr.set_source_rgba(c.r, c.g, c.b, c.a);
}

pub fn rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    rounded_rect_corners(cr, x, y, w, h, [r, r, r, r]);
}

/// Draws a rectangle with independent `[top-left, top-right, bottom-right, bottom-left]` corner radii.
pub fn rounded_rect_corners(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: [f64; 4]) {
    let max_r = (w * 0.5).min(h * 0.5).max(0.0);
    let tl = r[0].clamp(0.0, max_r);
    let tr = r[1].clamp(0.0, max_r);
    let br = r[2].clamp(0.0, max_r);
    let bl = r[3].clamp(0.0, max_r);
    cr.new_path();
    if tl <= 0.1 && tr <= 0.1 && br <= 0.1 && bl <= 0.1 {
        cr.rectangle(x, y, w, h);
        return;
    }
    let pi = std::f64::consts::PI;
    cr.move_to(x + tl, y);
    cr.line_to(x + w - tr, y);
    if tr > 0.1 {
        cr.arc(x + w - tr, y + tr, tr, -pi / 2.0, 0.0);
    }
    cr.line_to(x + w, y + h - br);
    if br > 0.1 {
        cr.arc(x + w - br, y + h - br, br, 0.0, pi / 2.0);
    }
    cr.line_to(x + bl, y + h);
    if bl > 0.1 {
        cr.arc(x + bl, y + h - bl, bl, pi / 2.0, pi);
    }
    cr.line_to(x, y + tl);
    if tl > 0.1 {
        cr.arc(x + tl, y + tl, tl, pi, 3.0 * pi / 2.0);
    }
    cr.close_path();
}

fn draw_diagonal_hatch(cr: &Context, x: f64, y: f64, w: f64, h: f64, step: f64, forward: bool, color: Rgba) {
    cr.save().ok();
    cr.clip();
    set_rgba(cr, color);
    cr.set_line_width(1.0);
    let span = w + h;
    let mut d = -h;
    while d < span {
        cr.new_path();
        if forward {
            cr.move_to(x + d, y);
            cr.line_to(x + d + h, y + h);
        } else {
            cr.move_to(x + d, y + h);
            cr.line_to(x + d + h, y);
        }
        let _ = cr.stroke();
        d += step;
    }
    cr.restore().ok();
}

fn draw_scanlines(cr: &Context, x: f64, y: f64, w: f64, h: f64, step: f64, color: Rgba) {
    cr.save().ok();
    cr.clip();
    set_rgba(cr, color);
    cr.set_line_width(1.0);
    let mut ly = y + 0.5;
    while ly < y + h {
        cr.new_path();
        cr.move_to(x, ly);
        cr.line_to(x + w, ly);
        let _ = cr.stroke();
        ly += step;
    }
    cr.restore().ok();
}

fn draw_vertical_grid(cr: &Context, x: f64, y: f64, w: f64, h: f64, step: f64, color: Rgba) {
    cr.save().ok();
    cr.clip();
    set_rgba(cr, color);
    cr.set_line_width(1.0);
    let mut lx = x + step;
    while lx < x + w {
        cr.new_path();
        cr.move_to(lx + 0.5, y);
        cr.line_to(lx + 0.5, y + h);
        let _ = cr.stroke();
        lx += step;
    }
    cr.restore().ok();
}

fn draw_top_specular(cr: &Context, x: f64, y: f64, w: f64, inset_l: f64, inset_r: f64, color: Rgba) {
    if w <= inset_l + inset_r + 2.0 {
        return;
    }
    set_rgba(cr, color);
    cr.set_line_width(1.0);
    cr.new_path();
    cr.move_to(x + inset_l, y + 1.0);
    cr.line_to(x + w - inset_r, y + 1.0);
    let _ = cr.stroke();
}

fn effective_ws_radius(cfg: &BarConfig, bh: f64) -> f64 {
    match cfg.theme_dna {
        ThemeDna::Velvet
        | ThemeDna::Biolum
        | ThemeDna::Baphomet
        | ThemeDna::Chronos
        | ThemeDna::Sakura
        | ThemeDna::Everforest
        | ThemeDna::Archipelago => bh * 0.5,
        ThemeDna::Frost => 10.0,
        ThemeDna::Portal => 9.0,
        ThemeDna::Macos => 8.0,
        ThemeDna::Aurora => 8.0,
        ThemeDna::Nordic => 4.0,
        ThemeDna::Tape => 3.0,
        ThemeDna::Sonar | ThemeDna::Zen => 2.0,
        ThemeDna::Blueprint
        | ThemeDna::Origami
        | ThemeDna::Swiss
        | ThemeDna::Retro
        | ThemeDna::Crimson
        | ThemeDna::Cyberpunk
        | ThemeDna::Rog
        | ThemeDna::Stealth => 0.0,
        ThemeDna::External => cfg
            .external_hints
            .ws_radius
            .map(|r| r.min(bh * 0.5))
            .unwrap_or_else(|| cfg.button_rounding.px(bh)),
        ThemeDna::Default => cfg.button_rounding.px(bh),
    }
}

fn effective_btn_radius(cfg: &BarConfig, h: f64) -> f64 {
    match cfg.theme_dna {
        ThemeDna::Velvet
        | ThemeDna::Biolum
        | ThemeDna::Baphomet
        | ThemeDna::Chronos
        | ThemeDna::Sakura
        | ThemeDna::Archipelago => h * 0.5,
        ThemeDna::Macos | ThemeDna::Portal | ThemeDna::Frost => 10.0,
        ThemeDna::Tape => 3.0,
        ThemeDna::Sonar | ThemeDna::Zen => 2.0,
        ThemeDna::Blueprint | ThemeDna::Origami | ThemeDna::Swiss | ThemeDna::Retro => 0.0,
        ThemeDna::External => cfg
            .external_hints
            .button_radius
            .map(|r| r.min(h * 0.5))
            .unwrap_or_else(|| cfg.button_rounding.px(h)),
        _ => cfg.button_rounding.px(h),
    }
}

fn notch_bottom_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.max(0.0).min(w * 0.5).min(h);
    let pi = std::f64::consts::PI;
    cr.new_path();
    cr.move_to(x, y);
    cr.line_to(x + w, y);
    cr.line_to(x + w, y + h - r);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.line_to(x + r, y + h);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.close_path();
}

fn chamfer_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, cut: f64) {
    let c = cut.clamp(0.0, w.min(h) * 0.35);
    cr.new_path();
    cr.move_to(x + c, y);
    cr.line_to(x + w, y);
    cr.line_to(x + w, y + h - c);
    cr.line_to(x + w - c, y + h);
    cr.line_to(x, y + h);
    cr.line_to(x, y + c);
    cr.close_path();
}

fn stroke_border_edges(
    cr: &Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    loc: BorderLoc,
    width: f64,
    color: Rgba,
) {
    if width <= 0.0 || matches!(loc, BorderLoc::None) || color.a <= 0.001 {
        return;
    }
    set_rgba(cr, color);
    cr.set_line_width(width);
    let half = width * 0.5;
    match loc {
        BorderLoc::All => {
            rounded_rect(cr, x + half, y + half, w - width, h - width, (r - half).max(0.0));
            let _ = cr.stroke();
        }
        BorderLoc::Top => {
            cr.new_path();
            cr.move_to(x, y + half);
            cr.line_to(x + w, y + half);
            let _ = cr.stroke();
        }
        BorderLoc::Bottom => {
            cr.new_path();
            cr.move_to(x, y + h - half);
            cr.line_to(x + w, y + h - half);
            let _ = cr.stroke();
        }
        BorderLoc::Left => {
            cr.new_path();
            cr.move_to(x + half, y);
            cr.line_to(x + half, y + h);
            let _ = cr.stroke();
        }
        BorderLoc::Right => {
            cr.new_path();
            cr.move_to(x + w - half, y);
            cr.line_to(x + w - half, y + h);
            let _ = cr.stroke();
        }
        BorderLoc::None => {}
    }
}

fn make_font(family: &str, size_pt: f64, bold: bool) -> FontDescription {
    let mut fd = FontDescription::new();
    fd.set_family(family);
    fd.set_size((size_pt * pango::SCALE as f64).round() as i32);
    fd.set_weight(if bold { Weight::Semibold } else { Weight::Normal });
    fd
}

fn measure_text(cr: &Context, family: &str, size_pt: f64, bold: bool, text: &str) -> (f64, f64) {
    if text.is_empty() {
        return (0.0, size_pt * 1.3);
    }
    let layout = create_pango_layout(cr);
    let fd = make_font(family, size_pt, bold);
    layout.set_font_description(Some(&fd));
    layout.set_text(text);
    update_pango_layout(cr, &layout);
    let (w, h) = layout.pixel_size();
    (w as f64, h as f64)
}

fn draw_text(
    cr: &Context,
    family: &str,
    size_pt: f64,
    bold: bool,
    text: &str,
    x: f64,
    y: f64,
    color: Rgba,
) -> (f64, f64) {
    if text.is_empty() {
        return (0.0, 0.0);
    }
    let layout = create_pango_layout(cr);
    let fd = make_font(family, size_pt, bold);
    layout.set_font_description(Some(&fd));
    layout.set_text(text);
    update_pango_layout(cr, &layout);
    let (w, h) = layout.pixel_size();
    cr.new_path();
    set_rgba(cr, color);
    cr.move_to(x.round(), y.round());
    show_pango_layout(cr, &layout);
    cr.new_path();
    (w as f64, h as f64)
}

fn draw_text_wrapped(
    cr: &Context,
    family: &str,
    size_pt: f64,
    bold: bool,
    text: &str,
    x: f64,
    y: f64,
    max_w: f64,
    color: Rgba,
) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let layout = create_pango_layout(cr);
    let fd = make_font(family, size_pt, bold);
    layout.set_font_description(Some(&fd));
    layout.set_width((max_w.max(20.0) * pango::SCALE as f64) as i32);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_text(text);
    update_pango_layout(cr, &layout);
    let (_, h) = layout.pixel_size();
    cr.new_path();
    set_rgba(cr, color);
    cr.move_to(x.round(), y.round());
    show_pango_layout(cr, &layout);
    cr.new_path();
    h as f64
}

fn draw_surface(cr: &Context, surf: &ImageSurface, x: f64, y: f64) {
    cr.save().ok();
    let _ = cr.set_source_surface(surf, x.round(), y.round());
    let _ = cr.paint();
    cr.restore().ok();
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RenderedChip {
    id: String,
    icon_name: String,
    label: String,
    tooltip: String,
    icon_color: Rgba,
    icon_bg: Option<Rgba>,
    label_color: Rgba,
    accent_active: bool,
    visible: bool,
}

fn format_clock(fmt: &str) -> String {
    let now = Local::now();
    // Safe strftime via chrono; fall back if custom specifier fails
    let mut s = now.format(fmt).to_string();
    if s.is_empty() {
        s = now.format("%H:%M").to_string();
    }
    s
}

fn build_chip(id: &str, state: &ShellState) -> RenderedChip {
    let cfg = &state.config;
    let pal = &cfg.palette;
    let mv = cfg.modules.get(id);
    let is_block = cfg.button_variant == ButtonVariant::BlockPrefix;

    let default_icon_color = if is_block { pal.accent_fg } else { pal.accent };
    let resolve_ic = |tok: &str| {
        if tok == "auto" {
            if is_block { pal.accent_fg } else { pal.accent }
        } else {
            pal.resolve_color(tok)
        }
    };
    let resolve_lbl = |tok: &str| {
        if tok.is_empty() {
            pal.fg_default
        } else {
            pal.resolve_color(tok)
        }
    };

    if let Some(cm) = cfg.custom_modules.get(id) {
        let out = state.custom.get(id);
        let raw_text = out.map(|o| o.text.as_str()).unwrap_or("");
        let tooltip = out.map(|o| o.tooltip.clone()).unwrap_or_default();
        let text = truncate_chars(raw_text, cm.label_max_length);
        let visible = !(cm.hide_if_empty && text.trim().is_empty());
        let icon_bg = if cm.icon_bg_color == "transparent" || cm.icon_bg_color == "none" {
            None
        } else if is_block {
            Some(pal.resolve_color(&cm.icon_bg_color))
        } else {
            None
        };
        return RenderedChip {
            id: id.to_string(),
            icon_name: cm.icon_name.clone(),
            label: text,
            tooltip,
            icon_color: resolve_ic(&cm.icon_color),
            icon_bg,
            label_color: resolve_lbl(&cm.label_color),
            accent_active: out.map(|o| o.class.contains("has-updates")).unwrap_or(false),
            visible,
        };
    }

    match id {
        "dashboard" => RenderedChip {
            id: id.into(),
            icon_name: cfg.dashboard_icon.clone(),
            label: String::new(),
            tooltip: "Soberano Dashboard (clique esquerdo) • Overview (clique do meio)".into(),
            icon_color: pal.accent,
            icon_bg: None,
            label_color: pal.fg_default,
            accent_active: true,
            visible: true,
        },
        "window-title" => {
            let t = truncate_chars(&state.active_window.title, cfg.window_title_max);
            RenderedChip {
                id: id.into(),
                icon_name: String::new(),
                label: if t.is_empty() {
                    "Desktop".to_string()
                } else {
                    t
                },
                tooltip: state.active_window.title.clone(),
                icon_color: pal.fg_muted,
                icon_bg: None,
                label_color: pal.fg_default,
                accent_active: false,
                visible: true,
            }
        }
        "clock" => {
            let label = if cfg.clock_label_show {
                if cfg.location.is_vertical() {
                    Local::now().format("%H\n%M").to_string()
                } else {
                    format_clock(&cfg.clock_format)
                }
            } else {
                String::new()
            };
            RenderedChip {
                id: id.into(),
                icon_name: if mv.map(|m| m.icon_show).unwrap_or(true) && !cfg.location.is_vertical() {
                    cfg.clock_icon.clone()
                } else {
                    String::new()
                },
                label,
                tooltip: Local::now().format("%A, %d/%m/%Y • %H:%M:%S").to_string(),
                icon_color: mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color),
                icon_bg: if is_block { Some(pal.accent) } else { None },
                label_color: mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent),
                accent_active: matches!(state.popup, ActivePopup::Calendar { .. }),
                visible: true,
            }
        }
        "cpu" => RenderedChip {
            id: id.into(),
            icon_name: mv
                .filter(|m| !m.icon_name.is_empty())
                .map(|m| m.icon_name.clone())
                .unwrap_or_else(|| "cm-mod-cpu-symbolic".into()),
            label: format!("{}%", state.cpu_percent),
            tooltip: format!("CPU: {}% (clique: Hardware • direito: btop)", state.cpu_percent),
            icon_color: mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color),
            icon_bg: if is_block { Some(pal.accent) } else { None },
            label_color: if state.cpu_percent >= 85 {
                pal.red
            } else {
                mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent)
            },
            accent_active: false,
            visible: true,
        },
        "ram" => RenderedChip {
            id: id.into(),
            icon_name: mv
                .filter(|m| !m.icon_name.is_empty())
                .map(|m| m.icon_name.clone())
                .unwrap_or_else(|| "cm-mod-ram-symbolic".into()),
            label: format!("{}%", state.ram_percent),
            tooltip: format!(
                "RAM: {:.1} / {:.1} GiB ({}%)",
                state.ram_used_gb, state.ram_total_gb, state.ram_percent
            ),
            icon_color: mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color),
            icon_bg: if is_block { Some(pal.accent) } else { None },
            label_color: if state.ram_percent >= 88 {
                pal.red
            } else {
                mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent)
            },
            accent_active: false,
            visible: true,
        },
        "storage" => RenderedChip {
            id: id.into(),
            icon_name: mv
                .filter(|m| !m.icon_name.is_empty())
                .map(|m| m.icon_name.clone())
                .unwrap_or_else(|| "cm-mod-disk-symbolic".into()),
            label: format!("{}%", state.storage_percent),
            tooltip: format!("Disco ({}): {}% usado", cfg.storage_mount, state.storage_percent),
            icon_color: mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color),
            icon_bg: if is_block { Some(pal.accent) } else { None },
            label_color: if state.storage_percent >= 92 {
                pal.red
            } else {
                mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent)
            },
            accent_active: false,
            visible: true,
        },
        "netstat" => RenderedChip {
            id: id.into(),
            icon_name: mv
                .filter(|m| !m.icon_name.is_empty())
                .map(|m| m.icon_name.clone())
                .unwrap_or_else(|| "cm-mod-netstat-symbolic".into()),
            label: format!(
                "↓{} ↑{}",
                format_bytes_rate(state.net_down_bps),
                format_bytes_rate(state.net_up_bps)
            ),
            tooltip: format!(
                "Rede: ↓ {}/s  ↑ {}/s",
                format_bytes_rate(state.net_down_bps),
                format_bytes_rate(state.net_up_bps)
            ),
            icon_color: mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color),
            icon_bg: if is_block { Some(pal.accent) } else { None },
            label_color: mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent),
            accent_active: false,
            visible: true,
        },
        "network" => {
            let icon = match state.network.kind.as_str() {
                "wired" => "cm-mod-wired-symbolic",
                "wifi" => match state.network.strength {
                    0..=25 => "cm-mod-wifi-0-symbolic",
                    26..=50 => "cm-mod-wifi-1-symbolic",
                    51..=75 => "cm-mod-wifi-2-symbolic",
                    _ => "cm-mod-wifi-3-symbolic",
                },
                _ => "cm-mod-wifi-off-symbolic",
            };
            let label = if mv.map(|m| m.label_show).unwrap_or(true) && !cfg.location.is_vertical() {
                match state.network.kind.as_str() {
                    "wired" => "LAN".to_string(),
                    "wifi" if !state.network.ssid.is_empty() => truncate_chars(&state.network.ssid, 12),
                    "wifi" => format!("{}%", state.network.strength),
                    _ => "Off".to_string(),
                }
            } else {
                String::new()
            };
            RenderedChip {
                id: id.into(),
                icon_name: icon.into(),
                label,
                tooltip: format!(
                    "Rede ({}) {} {}",
                    state.network.kind, state.network.iface, state.network.ip
                ),
                icon_color: if state.network.kind == "offline" {
                    pal.red
                } else {
                    mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color)
                },
                icon_bg: if is_block { Some(pal.accent) } else { None },
                label_color: mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent),
                accent_active: state.popup == ActivePopup::Network,
                visible: true,
            }
        }
        "volume" => {
            let icon = if state.audio.sink_muted || state.audio.sink_volume == 0 {
                "cm-mod-vol-muted-symbolic"
            } else if state.audio.sink_volume < 34 {
                "cm-mod-vol-low-symbolic"
            } else if state.audio.sink_volume < 67 {
                "cm-mod-vol-mid-symbolic"
            } else {
                "cm-mod-vol-high-symbolic"
            };
            let label = if mv.map(|m| m.label_show).unwrap_or(true) && !cfg.location.is_vertical() {
                if state.audio.sink_muted {
                    "Mudo".to_string()
                } else {
                    format!("{}%", state.audio.sink_volume)
                }
            } else {
                String::new()
            };
            RenderedChip {
                id: id.into(),
                icon_name: icon.into(),
                label,
                tooltip: format!(
                    "Volume: {}%{} (scroll: ajustar • clique: Soberano Audio • meio: mudo)",
                    state.audio.sink_volume,
                    if state.audio.sink_muted { " [Mudo]" } else { "" }
                ),
                icon_color: if state.audio.sink_muted {
                    pal.fg_muted
                } else {
                    mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color)
                },
                icon_bg: if is_block { Some(pal.accent) } else { None },
                label_color: if state.audio.sink_muted {
                    pal.fg_muted
                } else {
                    mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent)
                },
                accent_active: false,
                visible: true,
            }
        }
        "microphone" => {
            let icon = if state.audio.source_muted {
                "cm-mod-mic-muted-symbolic"
            } else {
                "cm-mod-mic-symbolic"
            };
            RenderedChip {
                id: id.into(),
                icon_name: icon.into(),
                label: if mv.map(|m| m.label_show).unwrap_or(false) {
                    format!("{}%", state.audio.source_volume)
                } else {
                    String::new()
                },
                tooltip: format!(
                    "Microfone: {}%{}",
                    state.audio.source_volume,
                    if state.audio.source_muted { " [Mudo]" } else { "" }
                ),
                icon_color: if state.audio.source_muted {
                    pal.red
                } else {
                    mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color)
                },
                icon_bg: if is_block { Some(pal.accent) } else { None },
                label_color: pal.fg_default,
                accent_active: false,
                visible: true,
            }
        }
        "weather" => {
            let visible = !state.weather_temp.is_empty();
            RenderedChip {
                id: id.into(),
                icon_name: String::new(),
                label: if visible {
                    format!("󰖐 {}", state.weather_temp)
                } else {
                    String::new()
                },
                tooltip: format!("{}: {} {}", cfg.weather_location, state.weather_temp, state.weather_desc),
                icon_color: default_icon_color,
                icon_bg: None,
                label_color: mv.map(|m| resolve_lbl(&m.label_color)).unwrap_or(pal.accent),
                accent_active: false,
                visible,
            }
        }
        "media" => {
            let visible = state.media.active && !state.media.title.is_empty();
            let raw = if state.media.artist.is_empty() {
                state.media.title.clone()
            } else {
                format!("{} — {}", state.media.title, state.media.artist)
            };
            let glyph = if state.media.playing { "󰐊" } else { "󰏤" };
            RenderedChip {
                id: id.into(),
                icon_name: String::new(),
                label: if visible {
                    format!("{glyph} {}", truncate_chars(&raw, cfg.media_max))
                } else {
                    String::new()
                },
                tooltip: raw,
                icon_color: pal.accent,
                icon_bg: None,
                label_color: pal.fg_default,
                accent_active: state.popup == ActivePopup::Media,
                visible,
            }
        }
        "battery" => RenderedChip {
            id: id.into(),
            icon_name: String::new(),
            label: if state.battery.present {
                format!(
                    "{} {}%",
                    if state.battery.charging { "󰂄" } else { "󰁹" },
                    state.battery.percent
                )
            } else {
                String::new()
            },
            tooltip: format!(
                "Bateria: {}%{}",
                state.battery.percent,
                if state.battery.charging { " (Carregando)" } else { "" }
            ),
            icon_color: pal.accent,
            icon_bg: None,
            label_color: if state.battery.percent <= 15 && !state.battery.charging {
                pal.red
            } else {
                pal.accent
            },
            accent_active: false,
            visible: state.battery.present,
        },
        "notifications" => {
            let unread = state.unread_notif_count();
            let icon = if state.dnd {
                cfg.notif.icon_dnd.clone()
            } else if unread > 0 {
                cfg.notif.icon_unread.clone()
            } else {
                cfg.notif.icon_name.clone()
            };
            let label = if cfg.notif.label_show && unread > 0 && !cfg.location.is_vertical() {
                unread.to_string()
            } else {
                String::new()
            };
            RenderedChip {
                id: id.into(),
                icon_name: icon,
                label,
                tooltip: format!(
                    "Notificações: {} não lida(s){} (clique: histórico • meio: Não Perturbe)",
                    unread,
                    if state.dnd { " • DND ativo" } else { "" }
                ),
                icon_color: if state.dnd {
                    pal.fg_muted
                } else if unread > 0 {
                    pal.yellow
                } else {
                    mv.map(|m| resolve_ic(&m.icon_color)).unwrap_or(default_icon_color)
                },
                icon_bg: if is_block { Some(pal.accent) } else { None },
                label_color: pal.accent,
                accent_active: state.popup == ActivePopup::Notifications,
                visible: true,
            }
        }
        _ => RenderedChip {
            id: id.into(),
            icon_name: String::new(),
            label: String::new(),
            tooltip: String::new(),
            icon_color: pal.accent,
            icon_bg: None,
            label_color: pal.fg_default,
            accent_active: false,
            visible: false,
        },
    }
}

fn draw_bar_background(cr: &Context, cfg: &BarConfig, w: f64, h: f64) {
    let pal = &cfg.palette;
    let is_transparent = cfg.bg_token == "transparent" || cfg.bg_opacity <= 0.01;
    let rad = cfg.rounding.px(h.min(w));
    let bar_r4 = if cfg.theme_dna == ThemeDna::External {
        cfg.external_hints.bar_radius.unwrap_or([rad, rad, rad, rad])
    } else {
        [rad, rad, rad, rad]
    };

    if !is_transparent {
        let bg = pal.resolve_color(&cfg.bg_token).with_alpha(cfg.bg_opacity);
        match cfg.theme_dna {
            ThemeDna::Velvet => {
                rounded_rect(cr, 0.0, 0.0, w, h, rad);
                set_rgba(cr, pal.bg_surface.with_alpha(0.86));
                let _ = cr.fill();
                draw_top_specular(cr, 0.0, 0.0, w, rad.max(10.0), rad.max(10.0), Rgba::new(1.0, 1.0, 1.0, 0.18));
                stroke_border_edges(cr, 0.0, 0.0, w, h, rad, BorderLoc::All, 1.0, pal.accent.with_alpha(0.40));
                return;
            }
            ThemeDna::Nordic => {
                rounded_rect(cr, 0.0, 0.0, w, h, rad);
                set_rgba(cr, pal.bg_surface.with_alpha(0.88));
                let _ = cr.fill();
                draw_top_specular(cr, 0.0, 0.0, w, rad.max(6.0), rad.max(6.0), Rgba::new(1.0, 1.0, 1.0, 0.12));
                stroke_border_edges(cr, 0.0, 0.0, w, h, rad, BorderLoc::All, 1.0, pal.accent.with_alpha(0.30));
                return;
            }
            ThemeDna::Aurora => {
                rounded_rect(cr, 0.0, 0.0, w, h, rad);
                set_rgba(cr, pal.bg_surface.with_alpha(0.88));
                let _ = cr.fill();
                // Full-width 2px iridescent spectrum top rail (accent -> green -> blue -> accent)
                let grad = LinearGradient::new(0.0, 0.0, w, 0.0);
                grad.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.95);
                grad.add_color_stop_rgba(0.35, pal.green.r, pal.green.g, pal.green.b, 0.95);
                grad.add_color_stop_rgba(0.68, pal.blue.r, pal.blue.g, pal.blue.b, 0.95);
                grad.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.95);
                cr.rectangle(0.0, 0.0, w, 2.0);
                let _ = cr.set_source(&grad);
                let _ = cr.fill();
                stroke_border_edges(cr, 0.0, 0.0, w, h, rad, BorderLoc::Bottom, 1.0, pal.accent.with_alpha(0.34));
                return;
            }
            ThemeDna::Cyberpunk => {
                rounded_rect(cr, 0.0, 0.0, w, h, rad);
                set_rgba(cr, pal.bg_base.with_alpha(0.92));
                let _ = cr.fill_preserve();
                draw_diagonal_hatch(cr, 0.0, 0.0, w, h, 8.0, true, pal.accent.with_alpha(0.07));
                cr.new_path();
                stroke_border_edges(cr, 0.0, 0.0, w, h, rad, BorderLoc::Bottom, 2.0, pal.accent);
                return;
            }
            ThemeDna::Retro => {
                rounded_rect(cr, 0.0, 0.0, w, h, 0.0);
                set_rgba(cr, pal.bg_base.with_alpha(0.95));
                let _ = cr.fill_preserve();
                draw_scanlines(cr, 0.0, 0.0, w, h, 3.0, pal.accent.with_alpha(0.10));
                cr.new_path();
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::All, 2.0, pal.accent);
                stroke_border_edges(cr, 4.0, 4.0, w - 8.0, h - 8.0, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.32));
                return;
            }
            ThemeDna::Swiss => {
                rounded_rect(cr, 0.0, 0.0, w, h, 0.0);
                set_rgba(cr, pal.bg_surface.with_alpha(0.96));
                let _ = cr.fill();
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::Top, 1.0, pal.fg_default.with_alpha(0.45));
                return;
            }
            ThemeDna::Sonar => {
                rounded_rect(cr, 0.0, 0.0, w, h, 0.0);
                set_rgba(cr, pal.bg_base.with_alpha(0.94));
                let _ = cr.fill_preserve();
                draw_vertical_grid(cr, 0.0, 0.0, w, h, 28.0, pal.accent.with_alpha(0.08));
                cr.new_path();
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::Bottom, 2.0, pal.accent.with_alpha(0.80));
                return;
            }
            ThemeDna::Blueprint => {
                rounded_rect(cr, 0.0, 0.0, w, h, 0.0);
                set_rgba(cr, pal.bg_base.with_alpha(0.84));
                let _ = cr.fill();
                // CAD ruler ticks along top edge (40px major + 8px minor)
                let mut tx = 8.0;
                while tx < w - 4.0 {
                    let is_major = ((tx as i32) % 40) == 0;
                    set_rgba(cr, pal.accent.with_alpha(if is_major { 0.58 } else { 0.24 }));
                    cr.set_line_width(1.0);
                    cr.new_path();
                    cr.move_to(tx + 0.5, 0.0);
                    cr.line_to(tx + 0.5, if is_major { 6.0 } else { 3.0 });
                    let _ = cr.stroke();
                    tx += 8.0;
                }
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.60));
                stroke_border_edges(cr, 2.0, 2.0, w - 4.0, h - 4.0, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.24));
                return;
            }
            ThemeDna::Origami if cfg.location.is_vertical() => {
                rounded_rect(cr, 0.0, 0.0, w, h, 0.0);
                let grad = LinearGradient::new(0.0, 0.0, w, h * 0.4);
                grad.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.16);
                grad.add_color_stop_rgba(0.35, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.92);
                grad.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.95);
                let _ = cr.set_source(&grad);
                let _ = cr.fill();
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.36));
                stroke_border_edges(cr, 0.0, 0.0, w, h, 0.0, BorderLoc::Right, 2.0, pal.accent);
                return;
            }
            ThemeDna::Zen if cfg.location.is_vertical() => {
                rounded_rect(cr, 0.0, 0.0, w, h, 2.0);
                set_rgba(cr, pal.bg_base.with_alpha(0.88));
                let _ = cr.fill_preserve();
                draw_scanlines(cr, 0.0, 0.0, w, h, 38.0, pal.fg_default.with_alpha(0.09));
                cr.new_path();
                stroke_border_edges(cr, 0.0, 0.0, w, h, 2.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.28));
                stroke_border_edges(cr, 0.0, 0.0, w, h, 2.0, BorderLoc::Right, 2.0, pal.accent.with_alpha(0.55));
                return;
            }
            ThemeDna::Frost => {
                rounded_rect(cr, 0.0, 0.0, w, h, rad);
                let tinted = pal.bg_surface.mix(pal.accent, 0.14);
                let grad = LinearGradient::new(0.0, 0.0, 0.0, h);
                grad.add_color_stop_rgba(0.0, tinted.r, tinted.g, tinted.b, 0.62);
                grad.add_color_stop_rgba(0.45, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.54);
                grad.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.68);
                let _ = cr.set_source(&grad);
                let _ = cr.fill();
                draw_top_specular(cr, 0.0, 0.0, w, rad.max(8.0), rad.max(8.0), Rgba::new(1.0, 1.0, 1.0, 0.44));
                stroke_border_edges(cr, 0.0, 0.0, w, h, rad, BorderLoc::All, 1.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.48));
                return;
            }
            _ => {
                rounded_rect_corners(cr, 0.0, 0.0, w, h, bar_r4);
                set_rgba(cr, bg);
                let _ = cr.fill();
                if cfg.theme_dna == ThemeDna::External {
                    if cfg.external_hints.bar_top_accent {
                        stroke_border_edges(cr, 0.0, 0.0, w, h, bar_r4[0], BorderLoc::Top, 2.0, pal.accent);
                    }
                    if cfg.external_hints.bar_top_fg {
                        stroke_border_edges(cr, 0.0, 0.0, w, h, bar_r4[0], BorderLoc::Top, 2.0, pal.fg_default);
                    }
                    if cfg.external_hints.bar_bottom_accent {
                        stroke_border_edges(cr, 0.0, 0.0, w, h, bar_r4[0], BorderLoc::Bottom, 2.0, pal.accent);
                    }
                    if cfg.external_hints.bar_right_accent {
                        stroke_border_edges(cr, 0.0, 0.0, w, h, bar_r4[0], BorderLoc::Right, 2.0, pal.accent);
                    }
                }
            }
        }

        let bcol = pal.resolve_color(&cfg.border_color);
        stroke_border_edges(cr, 0.0, 0.0, w, h, bar_r4[0], cfg.border_location, cfg.border_width, bcol);
    }
}

fn draw_group_container(
    cr: &Context,
    cfg: &BarConfig,
    group_name: &str,
    is_center: bool,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    let pal = &cfg.palette;
    let bg = pal
        .resolve_color(&cfg.button_group_bg)
        .with_alpha(cfg.button_group_opacity);
    let rad = cfg.button_group_rounding.px(h.min(w));

    match cfg.theme_dna {
        ThemeDna::Biolum => {
            let r4 = [22.0, 12.0, 22.0, 12.0];
            rounded_rect_corners(cr, x, y, w, h, r4);
            set_rgba(cr, pal.bg_base.with_alpha(0.86));
            let _ = cr.fill_preserve();
            // Bioluminescent top-center radial glow
            let rg = RadialGradient::new(x + w * 0.5, y, 2.0, x + w * 0.5, y + h * 0.25, (w * 0.55).max(h));
            rg.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.26);
            rg.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.0);
            let _ = cr.set_source(&rg);
            let _ = cr.fill();
            // Crisp specular top highlight + membrane border
            draw_top_specular(cr, x, y, w, 18.0, 14.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.45).with_alpha(0.42));
            rounded_rect_corners(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, r4);
            set_rgba(cr, pal.accent.with_alpha(0.56));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        }
        ThemeDna::Baphomet => {
            let is_chalice = is_center || group_name == "sanctum-seal";
            let r4 = if is_chalice {
                [10.0, 10.0, 22.0, 22.0]
            } else {
                [16.0, 8.0, 18.0, 8.0]
            };
            rounded_rect_corners(cr, x, y, w, h, r4);
            let lg = LinearGradient::new(x, y, x, y + h);
            lg.add_color_stop_rgba(0.0, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.93);
            lg.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.96);
            let _ = cr.set_source(&lg);
            let _ = cr.fill_preserve();
            let rg = RadialGradient::new(x + w * 0.5, if is_chalice { y + h * 0.5 } else { y }, 2.0, x + w * 0.5, y + h * 0.5, (w * 0.52).max(h));
            rg.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, if is_chalice { 0.28 } else { 0.22 });
            rg.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.0);
            let _ = cr.set_source(&rg);
            let _ = cr.fill();
            // Outer sculpted rim
            rounded_rect_corners(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, r4);
            set_rgba(cr, pal.accent.with_alpha(if is_chalice { 0.80 } else { 0.64 }));
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            // Bright crown/bottom highlight
            if is_chalice {
                set_rgba(cr, pal.accent);
                cr.set_line_width(2.0);
                cr.new_path();
                cr.move_to(x + 16.0, y + h - 1.0);
                cr.line_to(x + w - 16.0, y + h - 1.0);
                let _ = cr.stroke();
            } else {
                draw_top_specular(cr, x, y, w, 14.0, 10.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.82));
            }
        }
        ThemeDna::Chronos => {
            let r4 = [18.0, 6.0, 18.0, 6.0];
            rounded_rect_corners(cr, x, y, w, h, r4);
            let lg = LinearGradient::new(x, y, x, y + h);
            lg.add_color_stop_rgba(0.0, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.92);
            lg.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.96);
            let _ = cr.set_source(&lg);
            let _ = cr.fill_preserve();
            let rg = RadialGradient::new(x + w * 0.5, y + h, 2.0, x + w * 0.5, y + h, (w * 0.55).max(h));
            rg.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.24);
            rg.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.0);
            let _ = cr.set_source(&rg);
            let _ = cr.fill();
            rounded_rect_corners(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, r4);
            set_rgba(cr, pal.accent.with_alpha(0.62));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            set_rgba(cr, pal.accent);
            cr.set_line_width(2.0);
            cr.new_path();
            cr.move_to(x + 8.0, y + h - 1.0);
            cr.line_to(x + w - 16.0, y + h - 1.0);
            let _ = cr.stroke();
        }
        ThemeDna::Sakura => {
            notch_bottom_rect(cr, x, 0.0, w, y + h, 18.0);
            set_rgba(cr, pal.bg_surface.with_alpha(0.92));
            let _ = cr.fill();
            notch_bottom_rect(cr, x + 0.5, 0.0, w - 1.0, y + h - 0.5, 17.5);
            set_rgba(cr, pal.accent.with_alpha(0.58));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            set_rgba(cr, pal.accent.with_alpha(0.38));
            cr.set_line_width(2.0);
            cr.new_path();
            cr.move_to(x + 16.0, y + h - 1.5);
            cr.line_to(x + w - 16.0, y + h - 1.5);
            let _ = cr.stroke();
        }
        ThemeDna::Macos => {
            let r = rad.max(14.0);
            rounded_rect(cr, x, y, w, h, r);
            let grad = LinearGradient::new(x, y, x, y + h);
            grad.add_color_stop_rgba(0.0, pal.bg_elevated.r, pal.bg_elevated.g, pal.bg_elevated.b, 0.84);
            grad.add_color_stop_rgba(0.4, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.78);
            grad.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.82);
            let _ = cr.set_source(&grad);
            let _ = cr.fill();
            draw_top_specular(cr, x, y, w, r, r, Rgba::new(1.0, 1.0, 1.0, 0.34));
            stroke_border_edges(cr, x, y, w, h, r, BorderLoc::All, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.24));
        }
        ThemeDna::Archipelago => {
            let r = (h * 0.5).max(rad);
            rounded_rect(cr, x, y, w, h, r);
            set_rgba(cr, pal.bg_surface.with_alpha(0.86));
            let _ = cr.fill();
            draw_top_specular(cr, x, y, w, r, r, Rgba::new(1.0, 1.0, 1.0, 0.20));
            stroke_border_edges(cr, x, y, w, h, r, BorderLoc::All, 1.0, pal.accent.with_alpha(0.46));
            stroke_border_edges(cr, x - 2.0, y - 2.0, w + 4.0, h + 4.0, r + 2.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.16));
        }
        ThemeDna::Everforest => {
            rounded_rect(cr, x, y, w, h, rad);
            set_rgba(cr, pal.bg_surface.with_alpha(0.84));
            let _ = cr.fill();
            draw_top_specular(cr, x, y, w, rad.max(8.0), rad.max(8.0), pal.green.with_alpha(0.24));
            stroke_border_edges(cr, x, y, w, h, rad, BorderLoc::All, 1.0, pal.green.with_alpha(0.38));
        }
        ThemeDna::Portal => {
            let r = 14.0;
            rounded_rect(cr, x, y, w, h, r);
            set_rgba(cr, pal.bg_base.with_alpha(0.90));
            let _ = cr.fill_preserve();
            let rg = RadialGradient::new(x + w * 0.5, y, 2.0, x + w * 0.5, y, (w * 0.55).max(h));
            rg.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.24);
            rg.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.0);
            let _ = cr.set_source(&rg);
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, r, BorderLoc::All, 1.0, pal.accent.with_alpha(0.72));
            draw_top_specular(cr, x, y, w, r, r, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.85));
        }
        ThemeDna::Aurora => {
            let r = 12.0;
            rounded_rect(cr, x, y, w, h, r);
            set_rgba(cr, pal.bg_base.with_alpha(0.58));
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, r, BorderLoc::All, 1.0, pal.accent.with_alpha(0.46));
        }
        ThemeDna::Crimson => {
            rounded_rect(cr, x, y, w, h, rad.min(4.0));
            set_rgba(cr, pal.bg_base.with_alpha(0.92));
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, rad.min(4.0), BorderLoc::All, 1.0, pal.accent.with_alpha(0.64));
            stroke_border_edges(cr, x, y, w, h, rad.min(4.0), BorderLoc::Top, 2.0, pal.accent);
        }
        ThemeDna::Rog => {
            chamfer_rect(cr, x, y, w, h, 6.0);
            set_rgba(cr, pal.bg_base.with_alpha(0.92));
            let _ = cr.fill_preserve();
            draw_diagonal_hatch(cr, x, y, w, h, 7.0, false, pal.accent.with_alpha(0.07));
            cr.new_path();
            chamfer_rect(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 5.5);
            set_rgba(cr, pal.accent.with_alpha(0.72));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            set_rgba(cr, pal.accent);
            cr.set_line_width(2.0);
            cr.new_path();
            cr.move_to(x + 6.0, y + 1.0);
            cr.line_to(x + w, y + 1.0);
            let _ = cr.stroke();
        }
        ThemeDna::Cyberpunk => {
            chamfer_rect(cr, x, y, w, h, 6.0);
            set_rgba(cr, bg);
            let _ = cr.fill();
            chamfer_rect(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 5.5);
            set_rgba(cr, pal.accent.with_alpha(0.56));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        }
        ThemeDna::Stealth => {
            rounded_rect(cr, x, y, w, h, rad.min(4.0));
            set_rgba(cr, pal.bg_base.with_alpha(0.94));
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, rad.min(4.0), BorderLoc::All, 1.0, pal.accent.with_alpha(0.28));
            stroke_border_edges(cr, x, y, w, h, rad.min(4.0), BorderLoc::Top, 1.2, pal.accent.with_alpha(0.62));
        }
        ThemeDna::Sonar => {
            rounded_rect(cr, x, y, w, h, 2.0);
            set_rgba(cr, pal.bg_surface.with_alpha(0.88));
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, 2.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.38));
            stroke_border_edges(cr, x, y, w, h, 2.0, BorderLoc::Left, 2.0, pal.accent);
        }
        ThemeDna::Tape => {
            rounded_rect(cr, x, y, w, h, 4.0);
            let lg = LinearGradient::new(x, y, x, y + h);
            lg.add_color_stop_rgba(0.0, pal.fg_default.r, pal.fg_default.g, pal.fg_default.b, 0.10);
            lg.add_color_stop_rgba(0.14, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.92);
            lg.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.96);
            let _ = cr.set_source(&lg);
            let _ = cr.fill();
            stroke_border_edges(cr, x, y, w, h, 4.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.56));
            stroke_border_edges(cr, x, y, w, h, 4.0, BorderLoc::Top, 2.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.30));
        }
        ThemeDna::Blueprint => {
            rounded_rect(cr, x, y, w, h, 0.0);
            set_rgba(cr, pal.bg_surface.with_alpha(0.84));
            let _ = cr.fill();
            if group_name == "bp-scope" {
                cr.save().ok();
                cr.set_dash(&[4.0, 3.0], 0.0);
                stroke_border_edges(cr, x, y, w, h, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.45));
                cr.restore().ok();
            } else {
                stroke_border_edges(cr, x, y, w, h, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.36));
            }
        }
        ThemeDna::External => {
            let r4 = cfg.external_hints.group_radius.unwrap_or([rad, rad, rad, rad]);
            rounded_rect_corners(cr, x, y, w, h, r4);
            set_rgba(cr, bg);
            let _ = cr.fill();
            let bcol = pal.resolve_color(&cfg.button_group_border_color);
            if cfg.button_group_border_width > 0.0 && cfg.button_group_border_location == BorderLoc::All {
                rounded_rect_corners(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, r4);
                set_rgba(cr, bcol);
                cr.set_line_width(cfg.button_group_border_width);
                let _ = cr.stroke();
            } else {
                stroke_border_edges(
                    cr,
                    x,
                    y,
                    w,
                    h,
                    r4[0],
                    cfg.button_group_border_location,
                    cfg.button_group_border_width,
                    bcol,
                );
            }
            if cfg.external_hints.group_top_accent {
                stroke_border_edges(cr, x, y, w, h, r4[0], BorderLoc::Top, 2.0, pal.accent);
            }
            if cfg.external_hints.group_bottom_accent {
                stroke_border_edges(cr, x, y, w, h, r4[0], BorderLoc::Bottom, 2.0, pal.accent);
            }
        }
        _ => {
            rounded_rect(cr, x, y, w, h, rad);
            set_rgba(cr, bg);
            let _ = cr.fill();
            draw_top_specular(cr, x, y, w, rad.max(6.0), rad.max(6.0), Rgba::new(1.0, 1.0, 1.0, 0.12));
            let bcol = pal.resolve_color(&cfg.button_group_border_color);
            stroke_border_edges(
                cr,
                x,
                y,
                w,
                h,
                rad,
                cfg.button_group_border_location,
                cfg.button_group_border_width,
                bcol,
            );
        }
    }
}

fn workspace_list_for_bar(state: &ShellState, output_name: &str) -> Vec<(i32, String, bool, bool, bool)> {
    let cfg = &state.config.workspaces;
    let active_on_mon = state
        .active_workspace_by_monitor
        .get(output_name)
        .copied()
        .unwrap_or(state.focused_workspace);

    let mut ids: Vec<i32> = (1..=cfg.min_count).collect();
    if active_on_mon > 0 && !ids.contains(&active_on_mon) {
        ids.push(active_on_mon);
    }
    for (&id, ws) in &state.workspaces {
        if id <= 0 {
            continue;
        }
        if cfg.monitor_specific && !ws.monitor.is_empty() && ws.monitor != output_name {
            continue;
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.sort_unstable();

    ids.into_iter()
        .map(|id| {
            let ws = state.workspaces.get(&id);
            let label = cfg
                .workspace_map
                .get(&id)
                .cloned()
                .unwrap_or_else(|| id.to_string());
            let active = id == active_on_mon || ws.map(|w| w.active).unwrap_or(false);
            let occupied = ws.map(|w| w.windows > 0).unwrap_or(false);
            let urgent = ws.map(|w| w.urgent).unwrap_or(false);
            (id, label, active, occupied, urgent)
        })
        .collect()
}

fn bar_font_and_icon_sizes(cfg: &BarConfig) -> (f64, u32) {
    let eff = (cfg.scale * cfg.styling_scale).clamp(0.75, 1.35);
    let font_sz = (11.2 * eff * cfg.button_label_size).clamp(9.4, 14.0);
    let icon_sz = (17.5 * eff * cfg.button_icon_size).round().clamp(14.0, 24.0) as u32;
    (font_sz, icon_sz)
}

fn measure_entry_horizontal(
    cr: &Context,
    entry: &LayoutEntry,
    state: &ShellState,
    output_name: &str,
    h_item: f64,
) -> f64 {
    let cfg = &state.config;
    let (font_sz, icon_sz_u) = bar_font_and_icon_sizes(cfg);
    let icon_sz = icon_sz_u as f64;
    let chip_pad = (8.0 + cfg.button_label_padding * 4.5).clamp(8.0, 15.0);
    let ws_min_w = (26.0 * cfg.scale * cfg.styling_scale).clamp(24.0, 34.0);

    match entry {
        LayoutEntry::Group { modules, .. } => {
            let mut sum = 0.0;
            let mut count = 0usize;
            for m in modules {
                let w = measure_entry_horizontal(cr, m, state, output_name, h_item - 4.0);
                if w > 0.0 {
                    if count > 0 {
                        sum += cfg.button_group_gap_px;
                    }
                    sum += w;
                    count += 1;
                }
            }
            if count == 0 {
                0.0
            } else {
                sum + cfg.button_group_padding_px * 2.0 + 12.0
            }
        }
        LayoutEntry::Module { id, .. } => match id.as_str() {
            "separator" => 9.0,
            "hyprland-workspaces" => {
                let list = workspace_list_for_bar(state, output_name);
                let mut total = 10.0;
                for (idx, (_, lbl, _, _, _)) in list.iter().enumerate() {
                    if idx > 0 {
                        total += 4.0;
                    }
                    let (tw, _) = measure_text(cr, &cfg.font_family, font_sz, true, lbl);
                    total += (tw + 12.0).max(ws_min_w);
                }
                total
            }
            "systray" => {
                let n = state.tray_items.len();
                if n == 0 {
                    0.0
                } else {
                    let slot = (icon_sz + 10.0).max(26.0);
                    n as f64 * slot + 8.0
                }
            }
            "cava" => {
                let bars = cfg.cava_bars.clamp(4, 24);
                bars as f64 * 5.0 + 16.0
            }
            other => {
                let chip = build_chip(other, state);
                if !chip.visible {
                    return 0.0;
                }
                let has_icon = !chip.icon_name.is_empty();
                let (tw, _) = measure_text(cr, &cfg.font_family, font_sz, true, &chip.label);
                let mut w = chip_pad * 1.4;
                if has_icon {
                    w += icon_sz + if chip.label.is_empty() { 0.0 } else { cfg.button_gap_px.max(6.0) };
                    if chip.icon_bg.is_some() {
                        w += 10.0;
                    }
                }
                w += tw;
                w.max(if chip.label.is_empty() { h_item.max(30.0) } else { 32.0 })
            }
        },
    }
}

fn draw_entry_horizontal(
    cr: &Context,
    entry: &LayoutEntry,
    state: &ShellState,
    icons: &mut IconCache,
    output_name: &str,
    x: f64,
    y: f64,
    h_item: f64,
    in_group: bool,
    is_center: bool,
    hits: &mut Vec<HitRegion>,
) -> f64 {
    let cfg = &state.config;
    let pal = &cfg.palette;
    let (font_sz, icon_sz) = bar_font_and_icon_sizes(cfg);
    let ws_min_w = (26.0 * cfg.scale * cfg.styling_scale).clamp(24.0, 34.0);

    match entry {
        LayoutEntry::Group { name, modules } => {
            let total_w = measure_entry_horizontal(cr, entry, state, output_name, h_item);
            if total_w <= 0.0 {
                return 0.0;
            }
            draw_group_container(cr, cfg, name, is_center, x, y, total_w, h_item);
            let mut cx = x + cfg.button_group_padding_px + 6.0;
            let mut drawn = 0usize;
            for m in modules {
                let mw = measure_entry_horizontal(cr, m, state, output_name, h_item - 4.0);
                if mw <= 0.0 {
                    continue;
                }
                if drawn > 0 {
                    cx += cfg.button_group_gap_px;
                }
                let used = draw_entry_horizontal(
                    cr,
                    m,
                    state,
                    icons,
                    output_name,
                    cx,
                    y + 2.0,
                    h_item - 4.0,
                    true,
                    is_center,
                    hits,
                );
                cx += used;
                drawn += 1;
            }
            total_w
        }
        LayoutEntry::Module { id, class } => match id.as_str() {
            "separator" => {
                set_rgba(cr, pal.accent.with_alpha(0.35));
                cr.set_line_width(1.0);
                cr.new_path();
                cr.move_to((x + 4.5).round() + 0.5, y + 6.0);
                cr.line_to((x + 4.5).round() + 0.5, y + h_item - 6.0);
                let _ = cr.stroke();
                9.0
            }
            "hyprland-workspaces" => {
                let total_w = measure_entry_horizontal(cr, entry, state, output_name, h_item);
                let ws_track_rad = effective_ws_radius(cfg, h_item);
                let bar_is_transparent = cfg.bg_token == "transparent" || cfg.bg_opacity <= 0.01;

                // Theme-authentic workspace track container
                match cfg.theme_dna {
                    ThemeDna::Velvet => {
                        rounded_rect(cr, x, y, total_w, h_item, h_item * 0.5);
                        set_rgba(cr, pal.bg_base.with_alpha(0.46));
                        let _ = cr.fill();
                        stroke_border_edges(cr, x, y, total_w, h_item, h_item * 0.5, BorderLoc::All, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.09));
                    }
                    ThemeDna::Frost => {
                        rounded_rect(cr, x, y, total_w, h_item, 10.0);
                        set_rgba(cr, pal.bg_surface.with_alpha(0.24));
                        let _ = cr.fill();
                        stroke_border_edges(cr, x, y, total_w, h_item, 10.0, BorderLoc::All, 1.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.28));
                    }
                    ThemeDna::Macos => {
                        rounded_rect(cr, x, y, total_w, h_item, 10.0);
                        set_rgba(cr, Rgba::new(0.0, 0.0, 0.0, 0.24));
                        let _ = cr.fill();
                        stroke_border_edges(cr, x, y, total_w, h_item, 10.0, BorderLoc::All, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.11));
                    }
                    ThemeDna::Nordic => {
                        rounded_rect(cr, x, y, total_w, h_item, 4.0);
                        set_rgba(cr, pal.bg_base.with_alpha(0.55));
                        let _ = cr.fill();
                        stroke_border_edges(cr, x, y, total_w, h_item, 4.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.22));
                    }
                    ThemeDna::Retro => {
                        rounded_rect(cr, x, y, total_w, h_item, 0.0);
                        stroke_border_edges(cr, x, y, total_w, h_item, 0.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.45));
                    }
                    _ if !in_group && (bar_is_transparent || cfg.button_border_width > 0.0) => {
                        rounded_rect(cr, x, y, total_w, h_item, ws_track_rad);
                        set_rgba(cr, pal.bg_surface.with_alpha(cfg.button_bg_opacity));
                        let _ = cr.fill();
                        stroke_border_edges(
                            cr,
                            x,
                            y,
                            total_w,
                            h_item,
                            ws_track_rad,
                            cfg.button_border_location,
                            cfg.button_border_width,
                            pal.fg_default.with_alpha(0.16),
                        );
                    }
                    _ => {}
                }

                let list = workspace_list_for_bar(state, output_name);
                let solid_active = matches!(cfg.theme_dna, ThemeDna::Retro | ThemeDna::Swiss)
                    || (cfg.theme_dna == ThemeDna::External && cfg.external_hints.ws_active_solid);
                let underline_active = matches!(
                    cfg.theme_dna,
                    ThemeDna::Sakura
                        | ThemeDna::Everforest
                        | ThemeDna::Nordic
                        | ThemeDna::Portal
                        | ThemeDna::Rog
                        | ThemeDna::Tape
                        | ThemeDna::Aurora
                        | ThemeDna::Blueprint
                        | ThemeDna::Crimson
                ) || (cfg.theme_dna == ThemeDna::External && cfg.external_hints.ws_active_underline);
                let topbar_active = matches!(cfg.theme_dna, ThemeDna::Stealth | ThemeDna::Cyberpunk);
                let hatched_active = matches!(cfg.theme_dna, ThemeDna::Blueprint | ThemeDna::Crimson);
                let glow_ring_active = matches!(
                    cfg.theme_dna,
                    ThemeDna::Biolum | ThemeDna::Chronos | ThemeDna::Baphomet | ThemeDna::Sonar
                );

                let mut cx = x + 5.0;
                for (ws_id, lbl, active, occupied, urgent) in list {
                    let (tw, th) = measure_text(cr, &cfg.font_family, font_sz, true, &lbl);
                    let bw = (tw + 12.0).max(ws_min_w);
                    let bh = (h_item - 6.0).max(20.0);
                    let by = y + (h_item - bh) * 0.5;
                    let brad = effective_ws_radius(cfg, bh);
                    let hovered = state.hover_workspace == Some(ws_id);

                    if active {
                        rounded_rect(cr, cx, by, bw, bh, brad);
                        if solid_active {
                            set_rgba(cr, pal.accent);
                            let _ = cr.fill();
                        } else {
                            set_rgba(cr, pal.accent.with_alpha(if glow_ring_active { 0.30 } else { 0.25 }));
                            if hatched_active {
                                let _ = cr.fill_preserve();
                                draw_diagonal_hatch(cr, cx, by, bw, bh, 5.0, false, pal.accent.with_alpha(0.18));
                                cr.new_path();
                            } else {
                                let _ = cr.fill();
                            }
                            if glow_ring_active {
                                stroke_border_edges(
                                    cr,
                                    cx,
                                    by,
                                    bw,
                                    bh,
                                    brad,
                                    BorderLoc::All,
                                    1.0,
                                    pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.85),
                                );
                            } else if underline_active {
                                let bar_col = if cfg.theme_dna == ThemeDna::Aurora { pal.green } else { pal.accent };
                                set_rgba(cr, bar_col);
                                let inset = (brad * 0.35).min(5.0);
                                cr.rectangle(cx + inset, by + bh - 2.0, (bw - inset * 2.0).max(4.0), 2.0);
                                let _ = cr.fill();
                            } else if topbar_active {
                                set_rgba(cr, pal.accent);
                                cr.rectangle(cx + 1.0, by, (bw - 2.0).max(4.0), 2.0);
                                let _ = cr.fill();
                            } else {
                                // Plush glass highlight (Velvet / Macos / Frost / Archipelago) — zero harsh box outline!
                                draw_top_specular(cr, cx, by, bw, brad.min(8.0), brad.min(8.0), Rgba::new(1.0, 1.0, 1.0, 0.28));
                            }
                        }
                    } else if urgent {
                        rounded_rect(cr, cx, by, bw, bh, brad);
                        set_rgba(cr, pal.red.with_alpha(0.32));
                        let _ = cr.fill();
                    } else if hovered {
                        rounded_rect(cr, cx, by, bw, bh, brad);
                        set_rgba(cr, pal.accent.with_alpha(0.16));
                        let _ = cr.fill();
                    } else if occupied {
                        rounded_rect(cr, cx, by, bw, bh, brad);
                        set_rgba(cr, pal.accent.with_alpha(0.11));
                        let _ = cr.fill();
                        // Subtle bottom occupancy pip on rounded/pill themes so occupied vs empty is unmistakable
                        if brad >= 4.0 {
                            set_rgba(cr, pal.accent.with_alpha(0.75));
                            cr.new_path();
                            cr.arc(cx + bw * 0.5, by + bh - 2.2, 1.5, 0.0, std::f64::consts::TAU);
                            let _ = cr.fill();
                        }
                    }

                    if !active
                        && cfg.theme_dna == ThemeDna::External
                        && cfg.external_hints.ws_item_border
                    {
                        stroke_border_edges(
                            cr,
                            cx,
                            by,
                            bw,
                            bh,
                            brad,
                            BorderLoc::All,
                            1.0,
                            pal.fg_default.with_alpha(0.28),
                        );
                    }

                    let txt_col = if active && solid_active {
                        pal.accent_fg
                    } else if active {
                        if glow_ring_active {
                            pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.58)
                        } else {
                            pal.accent
                        }
                    } else if urgent {
                        pal.red
                    } else if occupied || hovered {
                        pal.fg_default
                    } else {
                        pal.fg_muted.with_alpha(0.46)
                    };
                    draw_text(
                        cr,
                        &cfg.font_family,
                        font_sz,
                        active || occupied,
                        &lbl,
                        cx + (bw - tw) * 0.5,
                        by + (bh - th) * 0.5,
                        txt_col,
                    );
                    hits.push(HitRegion {
                        x: cx - 1.5,
                        y,
                        w: bw + 3.0,
                        h: h_item,
                        target: HitTarget::Workspace { id: ws_id },
                    });
                    cx += bw + 4.0;
                }
                total_w
            }
            "systray" => {
                let total_w = measure_entry_horizontal(cr, entry, state, output_name, h_item);
                if total_w <= 0.0 {
                    return 0.0;
                }
                let rad = effective_btn_radius(cfg, h_item);
                let bar_is_transparent = cfg.bg_token == "transparent" || cfg.bg_opacity <= 0.01;
                if !in_group && bar_is_transparent {
                    rounded_rect(cr, x, y, total_w, h_item, rad);
                    set_rgba(cr, pal.bg_surface.with_alpha(cfg.button_bg_opacity));
                    let _ = cr.fill();
                }
                let slot = (icon_sz as f64 + 10.0).max(26.0);
                let mut cx = x + 4.0;
                for item in &state.tray_items {
                    if state.hover_tray_key.as_deref() == Some(item.key.as_str()) {
                        rounded_rect(cr, cx + 1.0, y + 2.0, slot - 2.0, h_item - 4.0, rad.min(8.0));
                        set_rgba(cr, pal.accent.with_alpha(0.20));
                        let _ = cr.fill();
                    }
                    let ix = cx + (slot - icon_sz as f64) * 0.5;
                    let iy = y + (h_item - icon_sz as f64) * 0.5;
                    draw_tray_icon(cr, item, icons, ix, iy, icon_sz, pal.fg_default, &cfg.font_family);
                    hits.push(HitRegion {
                        x: cx,
                        y,
                        w: slot,
                        h: h_item,
                        target: HitTarget::TrayItem {
                            key: item.key.clone(),
                            title: if item.title.is_empty() {
                                item.id.clone()
                            } else {
                                item.title.clone()
                            },
                        },
                    });
                    cx += slot;
                }
                total_w
            }
            "cava" => {
                let total_w = measure_entry_horizontal(cr, entry, state, output_name, h_item);
                let bars = cfg.cava_bars.clamp(4, 24);
                let mut bx = x + 8.0;
                let max_bh = (h_item - 10.0).max(12.0);
                for i in 0..bars {
                    let level = state.cava_bars.get(i).copied().unwrap_or(0.10).clamp(0.10, 1.0);
                    let bh = (max_bh * level).max(3.0);
                    let by = y + h_item - 5.0 - bh;
                    let col = if level > 0.78 {
                        pal.yellow
                    } else {
                        pal.accent.with_alpha(0.42 + 0.58 * level)
                    };
                    set_rgba(cr, col);
                    rounded_rect(cr, bx, by, 3.0, bh, 1.5);
                    let _ = cr.fill();
                    bx += 5.0;
                }
                total_w
            }
            other => {
                let mut chip = build_chip(other, state);
                if !chip.visible {
                    return 0.0;
                }
                let total_w = measure_entry_horizontal(cr, entry, state, output_name, h_item);
                let cls = class.as_deref().unwrap_or("");
                let rad = effective_btn_radius(cfg, h_item);
                let hovered = state.hover_module.as_deref() == Some(other);
                let bar_is_transparent = cfg.bg_token == "transparent" || cfg.bg_opacity <= 0.01;

                // Signature class pill overrides (from theme SCSS partials)
                if cls == "swiss-mark" {
                    rounded_rect(cr, x, y, total_w, h_item, 0.0);
                    set_rgba(cr, pal.accent);
                    let _ = cr.fill();
                    chip.icon_color = pal.bg_surface;
                    chip.label_color = pal.bg_surface;
                } else if matches!(
                    cls,
                    "biolum-pulse" | "baphomet-emblem" | "chronos-emblem" | "chronos-dial"
                ) {
                    let pr = h_item * 0.5;
                    rounded_rect(cr, x, y, total_w, h_item, pr);
                    set_rgba(cr, pal.accent.with_alpha(if hovered { 0.28 } else { 0.16 }));
                    let _ = cr.fill();
                    stroke_border_edges(cr, x, y, total_w, h_item, pr, BorderLoc::All, 1.0, pal.accent.with_alpha(0.46));
                } else if matches!(cls, "portal-emblem" | "tape-transport" | "sonar-scope") {
                    rounded_rect(cr, x, y, total_w, h_item, rad);
                    set_rgba(cr, pal.accent.with_alpha(if hovered { 0.28 } else { 0.16 }));
                    let _ = cr.fill();
                    stroke_border_edges(cr, x, y, total_w, h_item, rad, BorderLoc::All, 1.0, pal.accent.with_alpha(0.48));
                } else if cls == "bp-compass" {
                    rounded_rect(cr, x, y, total_w, h_item, 0.0);
                    set_rgba(cr, pal.accent.with_alpha(0.14));
                    let _ = cr.fill_preserve();
                    draw_diagonal_hatch(cr, x, y, total_w, h_item, 6.0, false, pal.accent.with_alpha(0.18));
                    cr.new_path();
                    stroke_border_edges(cr, x, y, total_w, h_item, 0.0, BorderLoc::Right, 1.0, pal.accent.with_alpha(0.52));
                } else if hovered || chip.accent_active {
                    rounded_rect(cr, x, y, total_w, h_item, rad);
                    set_rgba(
                        cr,
                        pal.accent.with_alpha(if chip.accent_active { 0.22 } else { 0.16 }),
                    );
                    let _ = cr.fill();
                } else if !in_group {
                    match cfg.theme_dna {
                        ThemeDna::Velvet => {
                            rounded_rect(cr, x, y, total_w, h_item, rad);
                            set_rgba(cr, pal.bg_elevated.with_alpha(0.74));
                            let _ = cr.fill();
                            stroke_border_edges(cr, x, y, total_w, h_item, rad, BorderLoc::All, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.09));
                        }
                        ThemeDna::Frost => {
                            rounded_rect(cr, x, y, total_w, h_item, rad);
                            set_rgba(cr, pal.bg_surface.with_alpha(0.28));
                            let _ = cr.fill();
                            stroke_border_edges(cr, x, y, total_w, h_item, rad, BorderLoc::All, 1.0, pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35).with_alpha(0.28));
                        }
                        ThemeDna::Baphomet if other == "window-title" => {
                            let r4 = [14.0, 6.0, 14.0, 6.0];
                            rounded_rect_corners(cr, x, y, total_w, h_item, r4);
                            set_rgba(cr, pal.bg_base.with_alpha(0.88));
                            let _ = cr.fill();
                            rounded_rect_corners(cr, x + 0.5, y + 0.5, total_w - 1.0, h_item - 1.0, r4);
                            set_rgba(cr, pal.accent.with_alpha(0.42));
                            cr.set_line_width(1.0);
                            let _ = cr.stroke();
                        }
                        _ if bar_is_transparent || cfg.button_border_width > 0.0 || cfg.button_variant == ButtonVariant::BlockPrefix => {
                            rounded_rect(cr, x, y, total_w, h_item, rad);
                            set_rgba(cr, pal.bg_surface.with_alpha(cfg.button_bg_opacity));
                            let _ = cr.fill();
                        }
                        _ => {}
                    }
                }

                if !in_group && cfg.button_border_width > 0.0 && cls.is_empty() {
                    stroke_border_edges(
                        cr,
                        x,
                        y,
                        total_w,
                        h_item,
                        rad,
                        cfg.button_border_location,
                        cfg.button_border_width,
                        pal.accent.with_alpha(0.26),
                    );
                }

                let soft_prefix = matches!(cfg.theme_dna, ThemeDna::Nordic | ThemeDna::Everforest);
                let pad_x = (7.0 + cfg.button_label_padding * 2.5).clamp(7.0, 12.0);
                let mut cx = if chip.label.is_empty() && !chip.icon_name.is_empty() {
                    x + (total_w - icon_sz as f64) * 0.5
                } else {
                    x + pad_x
                };

                if !chip.icon_name.is_empty() {
                    if let Some(bg_c) = chip.icon_bg {
                        let box_w = icon_sz as f64 + 12.0;
                        let cap_r = if chip.label.is_empty() {
                            [rad, rad, rad, rad]
                        } else {
                            [rad, 0.0, 0.0, rad]
                        };
                        rounded_rect_corners(cr, x, y, box_w, h_item, cap_r);
                        set_rgba(
                            cr,
                            if soft_prefix {
                                pal.accent.with_alpha(0.20)
                            } else {
                                bg_c
                            },
                        );
                        let _ = cr.fill();
                        if soft_prefix && !chip.label.is_empty() {
                            set_rgba(cr, pal.accent.with_alpha(0.28));
                            cr.set_line_width(1.0);
                            cr.new_path();
                            cr.move_to(x + box_w - 0.5, y + 2.0);
                            cr.line_to(x + box_w - 0.5, y + h_item - 2.0);
                            let _ = cr.stroke();
                        }
                        cx = x + (box_w - icon_sz as f64) * 0.5;
                    }
                    let eff_ic = if chip.icon_bg.is_some() && soft_prefix {
                        pal.accent
                    } else {
                        chip.icon_color
                    };
                    let iy = y + (h_item - icon_sz as f64) * 0.5;
                    if let Some(surf) = icons.get_icon(&chip.icon_name, icon_sz, eff_ic, None) {
                        draw_surface(cr, &surf, cx, iy);
                    } else {
                        let g = fallback_glyph(other);
                        let (gw, gh) = measure_text(cr, &cfg.font_family, font_sz + 1.0, false, g);
                        draw_text(
                            cr,
                            &cfg.font_family,
                            font_sz + 1.0,
                            false,
                            g,
                            cx + (icon_sz as f64 - gw) * 0.5,
                            y + (h_item - gh) * 0.5,
                            eff_ic,
                        );
                    }
                    cx += icon_sz as f64 + if chip.icon_bg.is_some() { 11.0 } else { cfg.button_gap_px.max(6.0) };
                }

                if !chip.label.is_empty() {
                    let (_, th) = measure_text(cr, &cfg.font_family, font_sz, true, &chip.label);
                    draw_text(
                        cr,
                        &cfg.font_family,
                        font_sz,
                        true,
                        &chip.label,
                        cx,
                        y + (h_item - th) * 0.5,
                        chip.label_color,
                    );
                }

                hits.push(HitRegion {
                    x,
                    y,
                    w: total_w,
                    h: h_item,
                    target: HitTarget::Module {
                        id: other.to_string(),
                        tooltip: chip.tooltip,
                    },
                });
                total_w
            }
        },
    }
}

fn draw_tray_icon(
    cr: &Context,
    item: &TrayItem,
    icons: &mut IconCache,
    x: f64,
    y: f64,
    size: u32,
    fallback_tint: Rgba,
    font_family: &str,
) {
    if let Some(ref px) = item.pixmap {
        if px.width > 0 && px.height > 0 && px.data.len() == (px.width * px.height * 4) as usize {
            if let Ok(src) = ImageSurface::create_for_data(
                px.data.clone(),
                Format::ARgb32,
                px.width,
                px.height,
                px.width * 4,
            ) {
                cr.save().ok();
                cr.translate(x.round(), y.round());
                let sx = size as f64 / px.width as f64;
                let sy = size as f64 / px.height as f64;
                cr.scale(sx, sy);
                let _ = cr.set_source_surface(&src, 0.0, 0.0);
                cr.source().set_filter(cairo::Filter::Best);
                let _ = cr.paint();
                cr.restore().ok();
                return;
            }
        }
    }
    if !item.icon_name.is_empty() {
        let extra = if item.icon_theme_path.is_empty() {
            None
        } else {
            Some(item.icon_theme_path.as_str())
        };
        if let Some(surf) = icons.get_icon(&item.icon_name, size, fallback_tint, extra) {
            draw_surface(cr, &surf, x, y);
            return;
        }
    }
    // Crisp monogram badge fallback ONLY if an app truly provides neither icon file nor pixmap
    let sz = size as f64;
    rounded_rect(cr, x + 1.0, y + 1.0, sz - 2.0, sz - 2.0, 4.0);
    set_rgba(cr, fallback_tint.with_alpha(0.18));
    let _ = cr.fill();
    let ch = item
        .title
        .chars()
        .chain(item.id.chars())
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "•".to_string());
    let (tw, th) = measure_text(cr, font_family, (sz * 0.58).clamp(8.0, 12.0), true, &ch);
    draw_text(
        cr,
        font_family,
        (sz * 0.58).clamp(8.0, 12.0),
        true,
        &ch,
        x + (sz - tw) * 0.5,
        y + (sz - th) * 0.5,
        fallback_tint,
    );
}

/// Renders a complete horizontal bar (Top or Bottom) onto `cr` and returns clickable hitboxes.
pub fn render_bar(
    cr: &Context,
    state: &ShellState,
    icons: &mut IconCache,
    output_name: &str,
    width: u32,
    height: u32,
) -> Vec<HitRegion> {
    let w = width as f64;
    let h = height as f64;
    let cfg = &state.config;
    let mut hits = Vec::new();

    // Clear transparent canvas
    cr.save().ok();
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.restore().ok();

    draw_bar_background(cr, cfg, w, h);

    let Some(layout) = cfg.layout_for_monitor(output_name) else {
        return hits;
    };

    if cfg.location.is_vertical() {
        render_bar_vertical(cr, state, icons, output_name, w, h, layout, &mut hits);
        return hits;
    }

    let pad_y = if cfg.theme_dna == ThemeDna::Blueprint {
        7.0
    } else {
        cfg.padding_px.clamp(3.0, 8.0)
    };
    let h_item = (h - pad_y * 2.0).max(24.0);
    let y = (h - h_item) * 0.5 + if cfg.theme_dna == ThemeDna::Blueprint { 2.0 } else { 0.0 };
    let gap = cfg.module_gap_px;

    // 1. Left section
    let mut lx = cfg.padding_ends_px.max(6.0);
    for entry in &layout.left {
        let used = draw_entry_horizontal(cr, entry, state, icons, output_name, lx, y, h_item, false, false, &mut hits);
        if used > 0.0 {
            lx += used + gap;
        }
    }

    // 2. Right section (measure total width first to right-align cleanly)
    let mut right_total = 0.0;
    let mut right_cnt = 0usize;
    for entry in &layout.right {
        let ew = measure_entry_horizontal(cr, entry, state, output_name, h_item);
        if ew > 0.0 {
            if right_cnt > 0 {
                right_total += gap;
            }
            right_total += ew;
            right_cnt += 1;
        }
    }
    let mut rx = (w - cfg.padding_ends_px.max(6.0) - right_total).max(lx + 4.0);
    for entry in &layout.right {
        let used = draw_entry_horizontal(cr, entry, state, icons, output_name, rx, y, h_item, false, false, &mut hits);
        if used > 0.0 {
            rx += used + gap;
        }
    }

    // 3. Center section (truly centered when space allows)
    let mut center_total = 0.0;
    let mut center_cnt = 0usize;
    for entry in &layout.center {
        let ew = measure_entry_horizontal(cr, entry, state, output_name, h_item);
        if ew > 0.0 {
            if center_cnt > 0 {
                center_total += gap;
            }
            center_total += ew;
            center_cnt += 1;
        }
    }
    if center_total > 0.0 {
        let ideal_cx = (w - center_total) * 0.5;
        let right_edge = w - cfg.padding_ends_px.max(6.0) - right_total - 6.0;
        let mut cx = ideal_cx.max(lx + 4.0);
        if cx + center_total <= right_edge + 2.0 {
            for entry in &layout.center {
                let used = draw_entry_horizontal(cr, entry, state, icons, output_name, cx, y, h_item, false, true, &mut hits);
                if used > 0.0 {
                    cx += used + gap;
                }
            }
        }
    }

    hits
}

/// Renders a true vertical rail bar (Left or Right — Japanese Minimalist #4 & Origami Paper #21).
fn render_bar_vertical(
    cr: &Context,
    state: &ShellState,
    icons: &mut IconCache,
    output_name: &str,
    w: f64,
    h: f64,
    layout: &crate::config::BarLayout,
    hits: &mut Vec<HitRegion>,
) {
    let cfg = &state.config;
    let pal = &cfg.palette;
    let font_sz = (10.8 * cfg.scale * cfg.styling_scale).clamp(9.0, 12.8);
    let icon_sz = (18.0 * cfg.scale * cfg.styling_scale * cfg.button_icon_size)
        .round()
        .clamp(15.0, 22.0) as u32;

    let flatten = |entries: &[LayoutEntry]| -> Vec<String> {
        let mut out = Vec::new();
        for e in entries {
            match e {
                LayoutEntry::Module { id, .. } => out.push(id.clone()),
                LayoutEntry::Group { modules, .. } => {
                    for m in modules {
                        if let LayoutEntry::Module { id, .. } = m {
                            out.push(id.clone());
                        }
                    }
                }
            }
        }
        out
    };

    let draw_v_mod = |cr: &Context,
                      icons: &mut IconCache,
                      id: &str,
                      y: f64,
                      hits: &mut Vec<HitRegion>|
     -> f64 {
        match id {
            "separator" => {
                set_rgba(cr, pal.accent.with_alpha(0.30));
                cr.set_line_width(1.0);
                cr.new_path();
                cr.move_to(6.0, y + 4.0);
                cr.line_to(w - 6.0, y + 4.0);
                let _ = cr.stroke();
                9.0
            }
            "hyprland-workspaces" => {
                let list = workspace_list_for_bar(state, output_name);
                let mut cy = y;
                for (ws_id, lbl, active, occupied, urgent) in list {
                    let bh = 25.0;
                    let bw = (w - 6.0).max(24.0);
                    let bx = (w - bw) * 0.5;
                    let rad = effective_ws_radius(cfg, bh);
                    let hovered = state.hover_workspace == Some(ws_id);
                    if active {
                        rounded_rect(cr, bx, cy, bw, bh, rad);
                        set_rgba(cr, pal.accent.with_alpha(0.26));
                        let _ = cr.fill();
                        let bar_w = if cfg.theme_dna == ThemeDna::Origami { 3.0 } else { 2.0 };
                        set_rgba(cr, pal.accent);
                        cr.rectangle(bx, cy + 1.0, bar_w, bh - 2.0);
                        let _ = cr.fill();
                    } else if hovered {
                        rounded_rect(cr, bx, cy, bw, bh, rad);
                        set_rgba(cr, pal.accent.with_alpha(0.16));
                        let _ = cr.fill();
                    } else if occupied {
                        rounded_rect(cr, bx, cy, bw, bh, rad);
                        set_rgba(cr, pal.accent.with_alpha(0.10));
                        let _ = cr.fill();
                    }
                    let (tw, th) = measure_text(cr, &cfg.font_family, font_sz, active || occupied, &lbl);
                    let col = if active {
                        pal.accent.mix(Rgba::new(1.0, 1.0, 1.0, 1.0), 0.35)
                    } else if urgent {
                        pal.red
                    } else if occupied || hovered {
                        pal.fg_default
                    } else {
                        pal.fg_muted.with_alpha(0.42)
                    };
                    draw_text(
                        cr,
                        &cfg.font_family,
                        font_sz,
                        active || occupied,
                        &lbl,
                        bx + (bw - tw) * 0.5,
                        cy + (bh - th) * 0.5,
                        col,
                    );
                    hits.push(HitRegion {
                        x: 0.0,
                        y: cy - 1.5,
                        w,
                        h: bh + 3.0,
                        target: HitTarget::Workspace { id: ws_id },
                    });
                    cy += bh + 3.0;
                }
                cy - y
            }
            "systray" => {
                let mut cy = y;
                for item in &state.tray_items {
                    let ix = (w - icon_sz as f64) * 0.5;
                    draw_tray_icon(cr, item, icons, ix, cy + 3.0, icon_sz, pal.fg_default, &cfg.font_family);
                    hits.push(HitRegion {
                        x: 2.0,
                        y: cy,
                        w: w - 4.0,
                        h: icon_sz as f64 + 6.0,
                        target: HitTarget::TrayItem {
                            key: item.key.clone(),
                            title: item.title.clone(),
                        },
                    });
                    cy += icon_sz as f64 + 8.0;
                }
                cy - y
            }
            "clock" => {
                let hh = Local::now().format("%H").to_string();
                let mm = Local::now().format("%M").to_string();
                let (w1, h1) = measure_text(cr, &cfg.font_family, font_sz + 0.5, true, &hh);
                let (w2, h2) = measure_text(cr, &cfg.font_family, font_sz + 0.5, true, &mm);
                draw_text(cr, &cfg.font_family, font_sz + 0.5, true, &hh, (w - w1) * 0.5, y + 2.0, pal.accent);
                draw_text(cr, &cfg.font_family, font_sz + 0.5, true, &mm, (w - w2) * 0.5, y + h1 + 2.0, pal.fg_default);
                let bh = h1 + h2 + 6.0;
                hits.push(HitRegion {
                    x: 2.0,
                    y,
                    w: w - 4.0,
                    h: bh,
                    target: HitTarget::Module {
                        id: "clock".into(),
                        tooltip: Local::now().format("%d/%m/%Y %H:%M").to_string(),
                    },
                });
                bh + 4.0
            }
            other => {
                let chip = build_chip(other, state);
                if !chip.visible {
                    return 0.0;
                }
                let bh = 28.0;
                if state.hover_module.as_deref() == Some(other) {
                    rounded_rect(cr, 4.0, y, w - 8.0, bh, cfg.button_rounding.px(bh));
                    set_rgba(cr, pal.accent.with_alpha(0.18));
                    let _ = cr.fill();
                }
                if !chip.icon_name.is_empty() {
                    if let Some(surf) = icons.get_icon(&chip.icon_name, icon_sz, chip.icon_color, None) {
                        draw_surface(cr, &surf, (w - icon_sz as f64) * 0.5, y + (bh - icon_sz as f64) * 0.5);
                    } else {
                        let g = fallback_glyph(other);
                        let (gw, gh) = measure_text(cr, &cfg.font_family, font_sz + 2.0, false, g);
                        draw_text(cr, &cfg.font_family, font_sz + 2.0, false, g, (w - gw) * 0.5, y + (bh - gh) * 0.5, chip.icon_color);
                    }
                } else {
                    let short = truncate_chars(&chip.label, 4);
                    let (tw, th) = measure_text(cr, &cfg.font_family, font_sz - 1.0, true, &short);
                    draw_text(cr, &cfg.font_family, font_sz - 1.0, true, &short, (w - tw) * 0.5, y + (bh - th) * 0.5, chip.label_color);
                }
                hits.push(HitRegion {
                    x: 2.0,
                    y,
                    w: w - 4.0,
                    h: bh,
                    target: HitTarget::Module {
                        id: other.to_string(),
                        tooltip: chip.tooltip,
                    },
                });
                bh + 4.0
            }
        }
    };

    let mut top_y = 8.0;
    for id in flatten(&layout.left) {
        top_y += draw_v_mod(cr, icons, &id, top_y, hits);
    }

    let right_ids = flatten(&layout.right);
    let est_bottom = right_ids.len() as f64 * 34.0 + 18.0;
    let bot_start = (h - est_bottom).max(top_y + 24.0);

    let center_ids = flatten(&layout.center);
    if !center_ids.is_empty() {
        let est_center = center_ids.len() as f64 * 38.0;
        let mid_space = (bot_start - top_y).max(0.0);
        if mid_space >= est_center + 8.0 {
            let mut cy = top_y + (mid_space - est_center) * 0.5;
            for id in &center_ids {
                cy += draw_v_mod(cr, icons, id, cy, hits);
            }
        }
    }

    let mut bot_y = bot_start;
    for id in &right_ids {
        bot_y += draw_v_mod(cr, icons, id, bot_y, hits);
    }
}

/// Renders the native 48-theme floating OSD overlay (Volume / Mic / Brightness).
pub fn render_osd(cr: &Context, pal: &Palette, font: &str, osd: &OsdState, w: u32, h: u32) {
    let wf = w as f64;
    let hf = h as f64;
    cr.save().ok();
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.restore().ok();

    let rad = hf * 0.5;
    rounded_rect(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, rad);
    set_rgba(cr, pal.bg_surface.with_alpha(0.94));
    let _ = cr.fill();
    stroke_border_edges(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, rad, BorderLoc::All, 1.5, pal.accent.with_alpha(0.65));

    let glyph = match osd.kind.as_str() {
        "brightness" => "󰃠",
        "mic" if osd.muted => "󰍭",
        "mic" => "󰍬",
        _ if osd.muted || osd.percent == 0 => "󰝟",
        _ => "󰕾",
    };
    let (_, gh) = measure_text(cr, font, 14.0, false, glyph);
    draw_text(
        cr,
        font,
        14.0,
        false,
        glyph,
        16.0,
        (hf - gh) * 0.5,
        if osd.muted { pal.red } else { pal.accent },
    );

    let pct_str = if osd.muted {
        "MUDO".to_string()
    } else {
        format!("{}%", osd.percent)
    };
    let (pw, ph) = measure_text(cr, font, 10.5, true, &pct_str);
    draw_text(cr, font, 10.5, true, &pct_str, wf - pw - 16.0, (hf - ph) * 0.5, pal.fg_default);

    let bar_x = 44.0;
    let bar_w = (wf - bar_x - pw - 28.0).max(40.0);
    let bar_h = 8.0;
    let bar_y = (hf - bar_h) * 0.5;
    rounded_rect(cr, bar_x, bar_y, bar_w, bar_h, 4.0);
    set_rgba(cr, pal.fg_default.with_alpha(0.14));
    let _ = cr.fill();

    let fill_w = (bar_w * (osd.percent.min(150) as f64 / 100.0).min(1.0)).max(0.0);
    if fill_w > 1.0 {
        rounded_rect(cr, bar_x, bar_y, fill_w, bar_h, 4.0);
        set_rgba(cr, if osd.muted { pal.fg_muted } else { pal.accent });
        let _ = cr.fill();
    }
}

/// Renders active floating notification toasts and returns clickable dismiss hitboxes.
pub fn render_toasts(
    cr: &Context,
    pal: &Palette,
    font: &str,
    toasts: &[NotificationItem],
    w: u32,
    h: u32,
) -> Vec<HitRegion> {
    let mut hits = Vec::new();
    cr.save().ok();
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.restore().ok();

    let wf = w as f64;
    let mut y = 4.0;
    for item in toasts {
        let card_h = if item.body.is_empty() { 64.0 } else { 88.0 };
        if y + card_h > h as f64 {
            break;
        }
        rounded_rect(cr, 2.0, y, wf - 4.0, card_h, 12.0);
        set_rgba(cr, pal.bg_surface.with_alpha(0.95));
        let _ = cr.fill();
        let border_col = match item.urgency {
            2 => pal.red,
            0 => pal.fg_muted.with_alpha(0.35),
            _ => pal.accent.with_alpha(0.65),
        };
        stroke_border_edges(cr, 2.0, y, wf - 4.0, card_h, 12.0, BorderLoc::All, 1.5, border_col);

        // Left urgency accent bar
        rounded_rect(cr, 8.0, y + 10.0, 3.0, card_h - 20.0, 1.5);
        set_rgba(cr, border_col);
        let _ = cr.fill();

        let app = if item.app_name.is_empty() {
            "Soberano"
        } else {
            &item.app_name
        };
        draw_text(cr, font, 8.5, true, &format!("{app}  •  {}", item.timestamp_hm), 18.0, y + 8.0, pal.accent);
        draw_text(cr, font, 10.0, true, &truncate_chars(&item.summary, 34), 18.0, y + 25.0, pal.fg_default);
        if !item.body.is_empty() {
            draw_text_wrapped(
                cr,
                font,
                8.8,
                false,
                &truncate_chars(&item.body.replace('\n', " "), 86),
                18.0,
                y + 44.0,
                wf - 36.0,
                pal.fg_muted,
            );
        }

        hits.push(HitRegion {
            x: 2.0,
            y,
            w: wf - 4.0,
            h: card_h,
            target: HitTarget::PopupAction {
                action: format!("toast-dismiss:{}", item.id),
            },
        });
        y += card_h + 8.0;
    }
    hits
}

/// Renders the active interactive popup (Calendar, Notifications Center, Media, Network, or Tray DBusMenu).
pub fn render_popup(
    cr: &Context,
    state: &ShellState,
    w: u32,
    h: u32,
) -> Vec<HitRegion> {
    let mut hits = Vec::new();
    let wf = w as f64;
    let hf = h as f64;
    let pal = &state.config.palette;
    let font = &state.config.font_family;

    cr.save().ok();
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.restore().ok();

    rounded_rect(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, 12.0);
    let pg = LinearGradient::new(0.0, 0.0, 0.0, hf);
    pg.add_color_stop_rgba(0.0, pal.bg_elevated.r, pal.bg_elevated.g, pal.bg_elevated.b, 0.96);
    pg.add_color_stop_rgba(0.28, pal.bg_surface.r, pal.bg_surface.g, pal.bg_surface.b, 0.97);
    pg.add_color_stop_rgba(1.0, pal.bg_base.r, pal.bg_base.g, pal.bg_base.b, 0.98);
    let _ = cr.set_source(&pg);
    let _ = cr.fill();
    draw_top_specular(cr, 1.0, 1.0, wf - 2.0, 12.0, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.16));
    stroke_border_edges(cr, 1.0, 1.0, wf - 2.0, hf - 2.0, 12.0, BorderLoc::All, 1.2, pal.accent.with_alpha(0.55));

    // Subtle top-right close icon on header popups (Calendar / Media / Network)
    if matches!(
        state.popup,
        ActivePopup::Calendar { .. } | ActivePopup::Media | ActivePopup::Network
    ) {
        let bx = wf - 30.0;
        let by = 10.0;
        let hov_close = state.hover_popup_action.as_deref() == Some("popup-close");
        if hov_close {
            rounded_rect(cr, bx, by, 20.0, 20.0, 6.0);
            set_rgba(cr, pal.accent.with_alpha(0.22));
            let _ = cr.fill();
        }
        draw_text(
            cr,
            font,
            9.5,
            true,
            "✕",
            bx + 5.5,
            by + 2.0,
            if hov_close { pal.accent } else { pal.fg_muted },
        );
        hits.push(HitRegion {
            x: bx - 2.0,
            y: by - 2.0,
            w: 24.0,
            h: 24.0,
            target: HitTarget::PopupAction {
                action: "popup-close".into(),
            },
        });
    }

    match &state.popup {
        ActivePopup::Calendar { year, month } => {
            let now = Local::now();
            let clock_s = now.format("%H:%M:%S").to_string();
            let date_s = now.format("%A, %d/%m/%Y").to_string();
            draw_text(cr, font, 20.0, true, &clock_s, 18.0, 14.0, pal.accent);
            draw_text(cr, font, 9.5, false, &date_s, 18.0, 44.0, pal.fg_muted);

            let month_names = [
                "Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho",
                "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro",
            ];
            let m_lbl = format!(
                "{} {}",
                month_names.get((*month as usize).saturating_sub(1)).unwrap_or(&""),
                year
            );
            let nav_y = 74.0;
            draw_text(cr, font, 10.5, true, "‹", 20.0, nav_y, pal.accent);
            hits.push(HitRegion {
                x: 12.0,
                y: nav_y - 4.0,
                w: 28.0,
                h: 26.0,
                target: HitTarget::PopupAction { action: "cal-prev".into() },
            });
            let (mw, _) = measure_text(cr, font, 10.5, true, &m_lbl);
            draw_text(cr, font, 10.5, true, &m_lbl, (wf - mw) * 0.5, nav_y, pal.fg_default);
            draw_text(cr, font, 10.5, true, "›", wf - 30.0, nav_y, pal.accent);
            hits.push(HitRegion {
                x: wf - 40.0,
                y: nav_y - 4.0,
                w: 28.0,
                h: 26.0,
                target: HitTarget::PopupAction { action: "cal-next".into() },
            });

            let col_w = (wf - 28.0) / 7.0;
            let days_hdr = ["Do", "Se", "Te", "Qa", "Qi", "Sx", "Sá"];
            for (i, d) in days_hdr.iter().enumerate() {
                let (dw, _) = measure_text(cr, font, 8.5, true, d);
                draw_text(cr, font, 8.5, true, d, 14.0 + i as f64 * col_w + (col_w - dw) * 0.5, 104.0, pal.fg_muted);
            }

            if let Some(first) = NaiveDate::from_ymd_opt(*year, *month, 1) {
                let start_col = first.weekday().num_days_from_sunday() as usize;
                let days_in_month = if *month == 12 {
                    NaiveDate::from_ymd_opt(year + 1, 1, 1)
                } else {
                    NaiveDate::from_ymd_opt(*year, month + 1, 1)
                }
                .map(|next| next.signed_duration_since(first).num_days() as u32)
                .unwrap_or(30);

                for day in 1..=days_in_month {
                    let slot = start_col + (day as usize - 1);
                    let col = slot % 7;
                    let row = slot / 7;
                    let cx = 14.0 + col as f64 * col_w;
                    let cy = 126.0 + row as f64 * 26.0;
                    let is_today = *year == now.year() && *month == now.month() && day == now.day();
                    if is_today {
                        rounded_rect(cr, cx + 3.0, cy - 2.0, col_w - 6.0, 22.0, 6.0);
                        set_rgba(cr, pal.accent);
                        let _ = cr.fill();
                    }
                    let ds = day.to_string();
                    let (dw, _) = measure_text(cr, font, 9.0, is_today, &ds);
                    draw_text(
                        cr,
                        font,
                        9.0,
                        is_today,
                        &ds,
                        cx + (col_w - dw) * 0.5,
                        cy + 1.0,
                        if is_today { pal.accent_fg } else { pal.fg_default },
                    );
                }
            }
        }
        ActivePopup::Notifications => {
            draw_text(cr, font, 11.5, true, "Notificações", 16.0, 14.0, pal.accent);
            let dnd_lbl = if state.dnd { "DND: ON" } else { "DND: OFF" };
            rounded_rect(cr, wf - 166.0, 10.0, 74.0, 24.0, 6.0);
            set_rgba(cr, if state.dnd { pal.accent.with_alpha(0.28) } else { pal.bg_elevated });
            let _ = cr.fill();
            draw_text(cr, font, 8.5, true, dnd_lbl, wf - 158.0, 15.0, pal.fg_default);
            hits.push(HitRegion {
                x: wf - 166.0,
                y: 10.0,
                w: 74.0,
                h: 24.0,
                target: HitTarget::PopupAction { action: "notif-dnd".into() },
            });

            rounded_rect(cr, wf - 84.0, 10.0, 68.0, 24.0, 6.0);
            set_rgba(cr, pal.bg_elevated);
            let _ = cr.fill();
            draw_text(cr, font, 8.5, true, "Limpar", wf - 72.0, 15.0, pal.red);
            hits.push(HitRegion {
                x: wf - 84.0,
                y: 10.0,
                w: 68.0,
                h: 24.0,
                target: HitTarget::PopupAction { action: "notif-clear".into() },
            });

            let mut cy = 46.0;
            if state.notifications.is_empty() {
                draw_text(cr, font, 9.5, false, "Nenhuma notificação recente.", 16.0, 72.0, pal.fg_muted);
            } else {
                for n in state.notifications.iter().take(6) {
                    if cy + 54.0 > hf - 8.0 {
                        break;
                    }
                    rounded_rect(cr, 12.0, cy, wf - 24.0, 50.0, 8.0);
                    set_rgba(cr, pal.bg_elevated.with_alpha(0.85));
                    let _ = cr.fill();
                    draw_text(
                        cr,
                        font,
                        8.0,
                        true,
                        &format!("{}  •  {}", n.app_name, n.timestamp_hm),
                        20.0,
                        cy + 5.0,
                        pal.accent,
                    );
                    draw_text(
                        cr,
                        font,
                        9.0,
                        true,
                        &truncate_chars(&n.summary, 36),
                        20.0,
                        cy + 19.0,
                        pal.fg_default,
                    );
                    if !n.body.is_empty() {
                        draw_text(
                            cr,
                            font,
                            8.2,
                            false,
                            &truncate_chars(&n.body.replace('\n', " "), 44),
                            20.0,
                            cy + 33.0,
                            pal.fg_muted,
                        );
                    }
                    hits.push(HitRegion {
                        x: 12.0,
                        y: cy,
                        w: wf - 24.0,
                        h: 50.0,
                        target: HitTarget::PopupAction {
                            action: format!("notif-remove:{}", n.id),
                        },
                    });
                    cy += 56.0;
                }
            }
        }
        ActivePopup::Media => {
            draw_text(cr, font, 11.0, true, "Mídia (MPRIS2)", 16.0, 14.0, pal.accent);
            if state.media.active {
                draw_text(cr, font, 10.5, true, &truncate_chars(&state.media.title, 34), 16.0, 42.0, pal.fg_default);
                draw_text(cr, font, 9.0, false, &truncate_chars(&state.media.artist, 38), 16.0, 62.0, pal.fg_muted);
                let btns = [("󰒮", "media-prev"), (if state.media.playing { "󰏤" } else { "󰐊" }, "media-toggle"), ("󰒭", "media-next")];
                let bw = 72.0;
                let mut bx = (wf - (bw * 3.0 + 16.0)) * 0.5;
                for (g, act) in btns {
                    rounded_rect(cr, bx, 96.0, bw, 32.0, 8.0);
                    set_rgba(cr, pal.bg_elevated);
                    let _ = cr.fill();
                    let (gw, gh) = measure_text(cr, font, 13.0, true, g);
                    draw_text(cr, font, 13.0, true, g, bx + (bw - gw) * 0.5, 96.0 + (32.0 - gh) * 0.5, pal.accent);
                    hits.push(HitRegion {
                        x: bx,
                        y: 96.0,
                        w: bw,
                        h: 32.0,
                        target: HitTarget::PopupAction { action: act.into() },
                    });
                    bx += bw + 8.0;
                }
            } else {
                draw_text(cr, font, 9.5, false, "Nenhum player de mídia ativo.", 16.0, 52.0, pal.fg_muted);
            }
        }
        ActivePopup::Network => {
            draw_text(cr, font, 11.0, true, "Rede", 16.0, 14.0, pal.accent);
            draw_text(cr, font, 9.5, true, &format!("Tipo: {}", state.network.kind.to_uppercase()), 16.0, 42.0, pal.fg_default);
            if !state.network.ssid.is_empty() {
                draw_text(cr, font, 9.0, false, &format!("Wi-Fi: {} ({}%)", state.network.ssid, state.network.strength), 16.0, 62.0, pal.fg_muted);
            }
            draw_text(cr, font, 9.0, false, &format!("Interface: {}  •  IP: {}", state.network.iface, state.network.ip), 16.0, 82.0, pal.fg_muted);
            draw_text(
                cr,
                font,
                9.0,
                false,
                &format!("Tráfego: ↓{}/s  ↑{}/s", format_bytes_rate(state.net_down_bps), format_bytes_rate(state.net_up_bps)),
                16.0,
                102.0,
                pal.accent,
            );
            rounded_rect(cr, 16.0, 132.0, wf - 32.0, 28.0, 8.0);
            set_rgba(cr, pal.accent.with_alpha(0.22));
            let _ = cr.fill();
            draw_text(cr, font, 9.0, true, "Abrir Gerenciador de Rede (nmtui)", 28.0, 139.0, pal.accent);
            hits.push(HitRegion {
                x: 16.0,
                y: 132.0,
                w: wf - 32.0,
                h: 28.0,
                target: HitTarget::PopupAction { action: "net-open".into() },
            });
        }
        ActivePopup::TrayMenu { submenu_id, .. } => {
            let mut cy = 9.0;
            let active_list: &[crate::state::TrayMenuEntry] = if let Some(sid) = submenu_id {
                state
                    .tray_menu_entries
                    .iter()
                    .find(|e| e.id == *sid)
                    .map(|e| e.children.as_slice())
                    .unwrap_or(&state.tray_menu_entries)
            } else {
                &state.tray_menu_entries
            };

            if let Some(sid) = submenu_id {
                let parent_lbl = state
                    .tray_menu_entries
                    .iter()
                    .find(|e| e.id == *sid)
                    .map(|e| e.label.as_str())
                    .unwrap_or("Voltar");
                let hov = state.hover_popup_action.as_deref() == Some("tray-submenu-back");
                if hov {
                    rounded_rect(cr, 6.0, cy, wf - 12.0, 26.0, 7.0);
                    set_rgba(cr, pal.accent.with_alpha(0.24));
                    let _ = cr.fill();
                }
                let back_txt = format!("‹  {}", truncate_chars(parent_lbl, 26));
                let (_, th) = measure_text(cr, font, 9.2, true, &back_txt);
                draw_text(cr, font, 9.2, true, &back_txt, 14.0, cy + (26.0 - th) * 0.5, pal.accent);
                hits.push(HitRegion {
                    x: 6.0,
                    y: cy,
                    w: wf - 12.0,
                    h: 26.0,
                    target: HitTarget::PopupAction {
                        action: "tray-submenu-back".into(),
                    },
                });
                cy += 28.0;
                set_rgba(cr, pal.fg_default.with_alpha(0.14));
                cr.set_line_width(1.0);
                cr.new_path();
                cr.move_to(12.0, cy + 2.5);
                cr.line_to(wf - 12.0, cy + 2.5);
                let _ = cr.stroke();
                cy += 8.0;
            }

            if active_list.is_empty() {
                draw_text(cr, font, 9.2, false, "Sem itens de menu.", 14.0, cy + 4.0, pal.fg_muted);
            } else {
                for ent in active_list.iter().take(18) {
                    if ent.separator {
                        if cy + 10.0 > hf - 6.0 {
                            break;
                        }
                        set_rgba(cr, pal.fg_default.with_alpha(0.14));
                        cr.set_line_width(1.0);
                        cr.new_path();
                        cr.move_to(12.0, cy + 4.5);
                        cr.line_to(wf - 12.0, cy + 4.5);
                        let _ = cr.stroke();
                        cy += 10.0;
                        continue;
                    }
                    if cy + 28.0 > hf - 4.0 {
                        break;
                    }
                    let has_sub = !ent.children.is_empty();
                    let act = if has_sub {
                        format!("tray-submenu:{}", ent.id)
                    } else {
                        format!("tray-menu:{}", ent.id)
                    };
                    let hov = ent.enabled && state.hover_popup_action.as_deref() == Some(act.as_str());
                    if hov {
                        rounded_rect(cr, 6.0, cy, wf - 12.0, 26.0, 7.0);
                        set_rgba(cr, pal.accent.with_alpha(0.24));
                        let _ = cr.fill();
                    }
                    let prefix = if ent.toggle_state == 1 { "✓ " } else { "" };
                    let lbl = format!("{prefix}{}", truncate_chars(&ent.label, if has_sub { 26 } else { 30 }));
                    let (_, th) = measure_text(cr, font, 9.5, hov, &lbl);
                    let txt_col = if !ent.enabled {
                        pal.fg_muted.with_alpha(0.45)
                    } else if hov {
                        pal.accent
                    } else {
                        pal.fg_default
                    };
                    draw_text(cr, font, 9.5, hov, &lbl, 14.0, cy + (26.0 - th) * 0.5, txt_col);
                    if has_sub {
                        let (_, ch) = measure_text(cr, font, 9.5, true, "▸");
                        draw_text(cr, font, 9.5, true, "▸", wf - 22.0, cy + (26.0 - ch) * 0.5, pal.accent);
                    }
                    if ent.enabled {
                        hits.push(HitRegion {
                            x: 6.0,
                            y: cy,
                            w: wf - 12.0,
                            h: 26.0,
                            target: HitTarget::PopupAction { action: act },
                        });
                    }
                    cy += 28.0;
                }
            }
        }
        ActivePopup::None => {}
    }
    hits
}

/// Renders a crisp themed hover tooltip.
pub fn render_tooltip(cr: &Context, pal: &Palette, font: &str, text: &str) -> (u32, u32) {
    let clean = truncate_chars(&text.replace('\n', " • "), 90);
    let (tw, th) = measure_text(cr, font, 9.0, false, &clean);
    let w = (tw + 20.0).ceil().clamp(60.0, 520.0) as u32;
    let h = (th + 12.0).ceil().clamp(24.0, 48.0) as u32;
    cr.save().ok();
    cr.set_operator(cairo::Operator::Clear);
    let _ = cr.paint();
    cr.restore().ok();
    rounded_rect(cr, 1.0, 1.0, w as f64 - 2.0, h as f64 - 2.0, 7.0);
    set_rgba(cr, pal.bg_base.with_alpha(0.95));
    let _ = cr.fill();
    stroke_border_edges(cr, 1.0, 1.0, w as f64 - 2.0, h as f64 - 2.0, 7.0, BorderLoc::All, 1.0, pal.accent.with_alpha(0.55));
    draw_text(cr, font, 9.0, false, &clean, 10.0, (h as f64 - th) * 0.5, pal.fg_default);
    (w, h)
}
