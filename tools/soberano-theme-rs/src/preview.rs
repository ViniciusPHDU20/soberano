//! Live Cairo vector miniature desktop preview renderer for all 26 Wayle bar presets.

use std::f64::consts::FRAC_PI_2;

use gtk4::cairo::Context;

use crate::specs::{BarLocation, HudCompanion, PresetSpec, Rounding};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    pub fn mix(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
        }
    }

    pub fn luminance(self) -> f64 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    pub fn set_rgba(self, cr: &Context, alpha: f64) {
        cr.set_source_rgba(self.r, self.g, self.b, alpha.clamp(0.0, 1.0));
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PreviewPalette {
    pub window_bg: Rgb,
    pub card_bg: Rgb,
    pub window_fg: Rgb,
    pub accent: Rgb,
    pub accent_fg: Rgb,
}

impl Default for PreviewPalette {
    fn default() -> Self {
        Self {
            window_bg: Rgb::new(0.067, 0.075, 0.102),
            card_bg: Rgb::new(0.102, 0.118, 0.161),
            window_fg: Rgb::new(0.902, 0.922, 0.961),
            accent: Rgb::new(0.533, 0.753, 0.816),
            accent_fg: Rgb::new(0.043, 0.055, 0.078),
        }
    }
}

impl PreviewPalette {
    pub fn from_css(css: &str) -> Self {
        let mut pal = Self::default();
        for line in css.lines() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("@define-color ") else {
                continue;
            };
            let mut parts = rest.split_whitespace();
            let Some(name) = parts.next() else {
                continue;
            };
            let Some(raw_val) = parts.next() else {
                continue;
            };
            let hex = raw_val.trim_end_matches(';');
            let Some(rgb) = parse_hex_rgb(hex) else {
                continue;
            };
            match name {
                "window_bg_color" => pal.window_bg = rgb,
                "card_bg_color" => pal.card_bg = rgb,
                "window_fg_color" => pal.window_fg = rgb,
                "accent_color" => pal.accent = rgb,
                "accent_fg_color" => pal.accent_fg = rgb,
                _ => {}
            }
        }
        pal
    }
}

fn parse_hex_rgb(hex: &str) -> Option<Rgb> {
    let s = hex.strip_prefix('#')?;
    if s.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Rgb::new(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarShape {
    TopFullBar,
    TopFloatingBar,
    TopNotch,
    TopCenterCapsule,
    TopDualWings,
    TopSplitIslands,
    TopThreeIslands,
    TopFourBlocks,
    BottomFullBar,
    BottomFloatingBox,
    BottomDockCapsule,
    BottomThreeIslands,
    LeftVerticalRail,
}

#[derive(Clone, Copy, Debug)]
pub struct PresetPreviewModel {
    pub shape: BarShape,
    pub bar_radius: f64,
    pub group_radius: f64,
    pub bar_opacity: f64,
    pub flush_ends: bool,
    pub accent_border: bool,
    pub bottom_border_only: bool,
    pub top_border_only: bool,
    pub block_prefix: bool,
    pub square_buttons: bool,
    pub has_cava: bool,
    pub has_center_dial: bool,
    pub has_hero_center: bool,
    pub win_radius: f64,
    pub win_gap: f64,
    pub win_border: f64,
    pub edge_pad: f64,
    pub hud: HudCompanion,
    pub location: BarLocation,
}

fn override_val(p: &PresetSpec, key: &str) -> Option<&'static str> {
    p.bar_overrides
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches('"')
}

fn rounding_px(r: Rounding, full_px: f64) -> f64 {
    match r {
        Rounding::None => 0.0,
        Rounding::Sm => 2.5,
        Rounding::Md => 4.0,
        Rounding::Lg => 6.0,
        Rounding::Full => full_px,
    }
}

impl PresetPreviewModel {
    pub fn from_preset(p: &PresetSpec) -> Self {
        let transparent_bar = override_val(p, "bg").map(unquote) == Some("transparent");
        let bar_opacity = override_val(p, "background-opacity")
            .and_then(|s| s.parse::<f64>().ok())
            .map(|pct| (pct / 100.0).clamp(0.18, 0.98))
            .unwrap_or(0.92);

        let inset_edge = override_val(p, "inset-edge")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.3);
        let inset_ends = override_val(p, "inset-ends")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.4);
        let flush_edge = inset_edge <= 0.01;
        let flush_ends = inset_ends <= 0.01;

        let border_loc = override_val(p, "border-location").map(unquote).unwrap_or("all");
        let border_color = override_val(p, "border-color").map(unquote).unwrap_or("border-subtle");
        let group_border_color = override_val(p, "button-group-border-color")
            .map(unquote)
            .unwrap_or("border-subtle");
        let button_variant = override_val(p, "button-variant").map(unquote).unwrap_or("basic");

        let accent_border = border_color == "border-accent" || group_border_color == "border-accent";
        let has_cava = p.layout.contains("\"cava\"");
        let has_center_dial = p.layout.contains("chronos-dial")
            || p.layout.contains("sonar-scope")
            || p.layout.contains("baphomet-sigil")
            || p.layout.contains("biolum-pulse");
        let has_center_empty = p.layout.contains("center = []");
        let has_left_empty = p.layout.contains("left = []");
        let has_right_empty = p.layout.contains("right = []");

        let shape = match p.location {
            BarLocation::Left => BarShape::LeftVerticalRail,
            BarLocation::Bottom => {
                if !transparent_bar {
                    if flush_edge && flush_ends {
                        BarShape::BottomFullBar
                    } else {
                        BarShape::BottomFloatingBox
                    }
                } else if has_left_empty && has_right_empty {
                    BarShape::BottomDockCapsule
                } else {
                    BarShape::BottomThreeIslands
                }
            }
            BarLocation::Top => {
                if p.layout.contains("notch-capsule") {
                    BarShape::TopNotch
                } else if transparent_bar {
                    if has_left_empty && has_right_empty {
                        BarShape::TopCenterCapsule
                    } else if p.layout.contains("block-clock") && p.layout.contains("block-apps") {
                        BarShape::TopFourBlocks
                    } else if has_center_empty {
                        BarShape::TopDualWings
                    } else if p.layout.contains("nav-island")
                        || p.layout.contains("sanctum-seal")
                        || p.layout.contains("biolum-core")
                    {
                        BarShape::TopThreeIslands
                    } else {
                        BarShape::TopSplitIslands
                    }
                } else if has_left_empty && has_right_empty {
                    BarShape::TopCenterCapsule
                } else if flush_edge {
                    BarShape::TopFullBar
                } else {
                    BarShape::TopFloatingBar
                }
            }
        };

        let bar_radius = rounding_px(p.rounding, 7.5);
        let group_radius = rounding_px(p.button_group_rounding, 7.0);

        let win_radius = (p.hypr.rounding as f64 * 0.42).clamp(0.0, 7.5);
        let win_gap = (p.hypr.gaps_in as f64 * 0.55).clamp(1.8, 5.5);
        let edge_pad = if p.hypr.gaps_out.contains("18") || p.hypr.gaps_out.contains("16") || p.hypr.gaps_out.contains("14") {
            6.5
        } else if p.hypr.gaps_out.contains("12") || p.hypr.gaps_out.contains("10") {
            5.0
        } else {
            3.0
        };

        Self {
            shape,
            bar_radius,
            group_radius,
            bar_opacity,
            flush_ends,
            accent_border,
            bottom_border_only: border_loc == "bottom",
            top_border_only: border_loc == "top",
            block_prefix: button_variant == "block-prefix",
            square_buttons: button_variant == "icon-square",
            has_cava,
            has_center_dial,
            has_hero_center: p.layout.contains("aurora-stage")
                || p.layout.contains("sanctum-seal")
                || p.layout.contains("tape-deck")
                || p.layout.contains("biolum-core")
                || p.layout.contains("chronos-meridian"),
            win_radius,
            win_gap,
            win_border: (p.hypr.border_size as f64 * 0.65).clamp(0.8, 1.8),
            edge_pad,
            hud: p.hud_companion,
            location: p.location,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
}

fn rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.1 {
        cr.rectangle(x, y, w, h);
        return;
    }
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn notch_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.45).min(h).max(0.0);
    cr.new_sub_path();
    cr.move_to(x, y);
    cr.line_to(x + w, y);
    cr.line_to(x + w, y + h - r);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.line_to(x + r, y + h);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, std::f64::consts::PI);
    cr.close_path();
}

fn draw_backdrop(cr: &Context, w: f64, h: f64, pal: PreviewPalette) {
    let is_light = pal.window_bg.luminance() > 0.45;
    let base = if is_light {
        pal.window_bg.mix(pal.accent, 0.09)
    } else {
        pal.window_bg.mix(Rgb::new(0.0, 0.0, 0.0), 0.18)
    };
    let glow = if is_light {
        pal.card_bg.mix(pal.accent, 0.18)
    } else {
        pal.card_bg.mix(pal.accent, 0.22)
    };

    let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, w, h);
    grad.add_color_stop_rgb(0.0, base.r, base.g, base.b);
    grad.add_color_stop_rgb(0.55, pal.window_bg.mix(glow, 0.45).r, pal.window_bg.mix(glow, 0.45).g, pal.window_bg.mix(glow, 0.45).b);
    grad.add_color_stop_rgb(1.0, glow.r, glow.g, glow.b);
    let _ = cr.set_source(&grad);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Subtle atmospheric accent halo so translucent glass and detached islands read clearly
    let rad = gtk4::cairo::RadialGradient::new(w * 0.72, h * 0.34, 4.0, w * 0.72, h * 0.34, w * 0.56);
    rad.add_color_stop_rgba(0.0, pal.accent.r, pal.accent.g, pal.accent.b, if is_light { 0.20 } else { 0.24 });
    rad.add_color_stop_rgba(1.0, pal.accent.r, pal.accent.g, pal.accent.b, 0.0);
    let _ = cr.set_source(&rad);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Fine dot matrix on desktop surface
    pal.window_fg.set_rgba(cr, if is_light { 0.09 } else { 0.07 });
    let mut x = 14.0;
    while x < w - 10.0 {
        let mut y = 14.0;
        while y < h - 10.0 {
            cr.rectangle(x, y, 1.0, 1.0);
            y += 14.0;
        }
        x += 14.0;
    }
    let _ = cr.fill();
}

fn draw_tiled_windows(
    cr: &Context,
    wx: f64,
    wy: f64,
    ww: f64,
    wh: f64,
    m: &PresetPreviewModel,
    pal: PreviewPalette,
) {
    if ww < 40.0 || wh < 30.0 {
        return;
    }
    let is_light = pal.window_bg.luminance() > 0.45;
    let g = m.win_gap;
    let r = m.win_radius;

    let left_w = (ww - g) * 0.58;
    let right_x = wx + left_w + g;
    let right_w = ww - left_w - g;
    let top_h = (wh - g) * 0.52;
    let bot_y = wy + top_h + g;
    let bot_h = wh - top_h - g;

    // Active master window (left)
    rounded_rect(cr, wx, wy, left_w, wh, r);
    let active_fill = pal.card_bg.mix(pal.window_bg, if is_light { 0.15 } else { 0.28 });
    active_fill.set_rgba(cr, if m.bar_opacity < 0.5 { 0.78 } else { 0.90 });
    let _ = cr.fill_preserve();
    pal.accent.set_rgba(cr, 0.88);
    cr.set_line_width(m.win_border);
    let _ = cr.stroke();

    // Window header & synthetic terminal/editor lines inside active tile
    pal.accent.set_rgba(cr, 0.85);
    rounded_rect(cr, wx + 7.0, wy + 7.0, 22.0, 3.0, 1.2);
    let _ = cr.fill();
    for (idx, frac) in [0.68, 0.52, 0.78, 0.42].iter().enumerate() {
        pal.window_fg.set_rgba(cr, if idx == 0 { 0.34 } else { 0.18 });
        rounded_rect(
            cr,
            wx + 7.0,
            wy + 15.0 + idx as f64 * 7.5,
            (left_w - 16.0) * frac,
            2.4,
            1.0,
        );
        let _ = cr.fill();
    }

    // Secondary top-right window
    rounded_rect(cr, right_x, wy, right_w, top_h, r);
    pal.card_bg.set_rgba(cr, if m.bar_opacity < 0.5 { 0.72 } else { 0.84 });
    let _ = cr.fill_preserve();
    pal.window_fg.set_rgba(cr, 0.20);
    cr.set_line_width(0.8);
    let _ = cr.stroke();
    pal.window_fg.set_rgba(cr, 0.22);
    rounded_rect(cr, right_x + 6.0, wy + 6.0, right_w * 0.48, 2.5, 1.0);
    let _ = cr.fill();
    pal.accent.set_rgba(cr, 0.38);
    rounded_rect(cr, right_x + 6.0, wy + 12.0, right_w * 0.68, 2.0, 1.0);
    let _ = cr.fill();

    // Secondary bottom-right window
    rounded_rect(cr, right_x, bot_y, right_w, bot_h, r);
    pal.card_bg.set_rgba(cr, if m.bar_opacity < 0.5 { 0.72 } else { 0.84 });
    let _ = cr.fill_preserve();
    pal.window_fg.set_rgba(cr, 0.20);
    cr.set_line_width(0.8);
    let _ = cr.stroke();
    pal.window_fg.set_rgba(cr, 0.18);
    rounded_rect(cr, right_x + 6.0, bot_y + 6.0, right_w * 0.56, 2.5, 1.0);
    let _ = cr.fill();
}

fn draw_ws_dots(cr: &Context, mut x: f64, cy: f64, pal: PreviewPalette, square: bool) {
    let h = 5.0;
    for i in 0..4 {
        let w = if i == 0 { 11.0 } else { 5.0 };
        let r = if square { 0.5 } else { 2.4 };
        rounded_rect(cr, x, cy - h * 0.5, w, h, r);
        if i == 0 {
            pal.accent.set_rgba(cr, 0.95);
        } else {
            pal.window_fg.set_rgba(cr, 0.30);
        }
        let _ = cr.fill();
        x += w + 2.2;
    }
}

fn draw_cava_bars(cr: &Context, x: f64, cy: f64, pal: PreviewPalette) {
    let heights = [4.0, 8.0, 6.0, 9.5, 7.0, 5.0, 8.5, 4.5];
    for (idx, bh) in heights.iter().enumerate() {
        let bx = x + idx as f64 * 3.0;
        rounded_rect(cr, bx, cy - *bh * 0.5, 1.8, *bh, 0.8);
        pal.accent.set_rgba(cr, if idx.is_multiple_of(2) { 0.95 } else { 0.65 });
        let _ = cr.fill();
    }
}

fn draw_status_pills(
    cr: &Context,
    right_x: f64,
    cy: f64,
    pal: PreviewPalette,
    block_prefix: bool,
    square: bool,
) {
    let widths = [12.0, 8.0, 14.0];
    let mut cursor = right_x;
    let r = if square { 0.5 } else { 2.2 };
    for (idx, pw) in widths.iter().rev().enumerate() {
        cursor -= pw;
        rounded_rect(cr, cursor, cy - 3.0, *pw, 6.0, r);
        if idx == 0 {
            pal.accent.set_rgba(cr, 0.34);
        } else {
            pal.window_fg.set_rgba(cr, 0.18);
        }
        let _ = cr.fill();
        if block_prefix {
            pal.accent.set_rgba(cr, 0.92);
            cr.rectangle(cursor, cy - 3.0, 2.2, 6.0);
            let _ = cr.fill();
        }
        cursor -= 2.5;
    }
}

fn fill_and_stroke_surface(
    cr: &Context,
    rect: Rect,
    r: f64,
    m: &PresetPreviewModel,
    pal: PreviewPalette,
) {
    rounded_rect(cr, rect.x, rect.y, rect.w, rect.h, r);
    pal.card_bg.set_rgba(cr, m.bar_opacity);
    let _ = cr.fill();

    if m.bottom_border_only {
        pal.accent.set_rgba(cr, 0.95);
        cr.set_line_width(1.6);
        cr.move_to(rect.x, rect.y + rect.h);
        cr.line_to(rect.x + rect.w, rect.y + rect.h);
        let _ = cr.stroke();
    } else if m.top_border_only {
        pal.window_fg.set_rgba(cr, 0.42);
        cr.set_line_width(1.2);
        cr.move_to(rect.x, rect.y);
        cr.line_to(rect.x + rect.w, rect.y);
        let _ = cr.stroke();
    } else {
        rounded_rect(cr, rect.x, rect.y, rect.w, rect.h, r);
        if m.accent_border {
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(1.2);
        } else {
            pal.window_fg.set_rgba(cr, 0.28);
            cr.set_line_width(0.9);
        }
        let _ = cr.stroke();
    }
}

fn draw_island(
    cr: &Context,
    rect: Rect,
    r: f64,
    accent: bool,
    opacity: f64,
    pal: PreviewPalette,
) {
    rounded_rect(cr, rect.x, rect.y, rect.w, rect.h, r);
    pal.card_bg.set_rgba(cr, opacity.max(0.88));
    let _ = cr.fill_preserve();
    if accent {
        pal.accent.set_rgba(cr, 0.90);
        cr.set_line_width(1.1);
    } else {
        pal.window_fg.set_rgba(cr, 0.28);
        cr.set_line_width(0.9);
    }
    let _ = cr.stroke();
}

fn draw_primary_bar(cr: &Context, w: f64, h: f64, m: &PresetPreviewModel, pal: PreviewPalette) {
    let sq = m.square_buttons || m.group_radius < 1.0;
    match m.shape {
        BarShape::TopFullBar | BarShape::TopFloatingBar => {
            let inset_x = if m.flush_ends { 0.0 } else if m.bar_radius > 6.0 { 14.0 } else { 7.0 };
            let y = if matches!(m.shape, BarShape::TopFullBar) { 0.0 } else { 4.5 };
            let bh = 15.0;
            let bw = w - inset_x * 2.0;
            fill_and_stroke_surface(cr, Rect::new(inset_x, y, bw, bh), m.bar_radius, m, pal);
            let cy = y + bh * 0.5;
            draw_ws_dots(cr, inset_x + 7.0, cy, pal, sq);
            if m.has_cava {
                draw_cava_bars(cr, w * 0.5 - 11.0, cy, pal);
            } else {
                rounded_rect(cr, w * 0.5 - 14.0, cy - 2.6, 28.0, 5.2, if sq { 0.5 } else { 2.5 });
                pal.window_fg.set_rgba(cr, if m.has_center_dial { 0.55 } else { 0.26 });
                let _ = cr.fill();
            }
            draw_status_pills(cr, inset_x + bw - 6.0, cy, pal, m.block_prefix, sq);
        }
        BarShape::BottomFullBar | BarShape::BottomFloatingBox => {
            let inset_x = if m.flush_ends { 0.0 } else { 14.0 };
            let bh = 15.0;
            let y = if matches!(m.shape, BarShape::BottomFullBar) { h - bh } else { h - bh - 5.0 };
            let bw = w - inset_x * 2.0;
            fill_and_stroke_surface(cr, Rect::new(inset_x, y, bw, bh), m.bar_radius, m, pal);
            let cy = y + bh * 0.5;
            draw_ws_dots(cr, inset_x + 7.0, cy, pal, sq);
            if m.has_cava {
                draw_cava_bars(cr, w * 0.5 - 11.0, cy, pal);
            }
            draw_status_pills(cr, inset_x + bw - 6.0, cy, pal, m.block_prefix, sq);
        }
        BarShape::TopNotch => {
            let nw = 136.0;
            let nh = 16.0;
            let nx = (w - nw) * 0.5;
            notch_rect(cr, nx, 0.0, nw, nh, 7.0);
            pal.card_bg.set_rgba(cr, 0.96);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            let cy = nh * 0.5;
            draw_ws_dots(cr, nx + 10.0, cy, pal, false);
            rounded_rect(cr, nx + nw - 32.0, cy - 2.8, 22.0, 5.6, 2.8);
            pal.accent.set_rgba(cr, 0.42);
            let _ = cr.fill();
        }
        BarShape::TopCenterCapsule => {
            let cw = if m.bar_opacity > 0.5 { 148.0 } else { 134.0 };
            let ch = 15.0;
            let cx = (w - cw) * 0.5;
            let cy_top = 4.5;
            draw_island(cr, Rect::new(cx, cy_top, cw, ch), 7.5, m.accent_border, 0.94, pal);
            let cy = cy_top + ch * 0.5;
            draw_ws_dots(cr, cx + 9.0, cy, pal, false);
            rounded_rect(cr, cx + cw * 0.5 - 4.0, cy - 2.6, 24.0, 5.2, 2.5);
            pal.window_fg.set_rgba(cr, 0.34);
            let _ = cr.fill();
            draw_status_pills(cr, cx + cw - 8.0, cy, pal, false, false);
        }
        BarShape::BottomDockCapsule => {
            let dw = 138.0;
            let dh = 19.0;
            let dx = (w - dw) * 0.5;
            let dy = h - dh - 4.5;
            draw_island(cr, Rect::new(dx, dy, dw, dh), 6.5, false, 0.88, pal);
            for i in 0..8 {
                let ix = dx + 8.0 + i as f64 * 15.5;
                rounded_rect(cr, ix, dy + 4.0, 11.0, 11.0, 2.8);
                if i == 0 || i == 4 || i == 6 {
                    pal.accent.set_rgba(cr, 0.86);
                } else {
                    pal.window_fg.set_rgba(cr, 0.32);
                }
                let _ = cr.fill();
            }
        }
        BarShape::TopDualWings | BarShape::TopSplitIslands => {
            let y = 4.5;
            let bh = 15.0;
            let r = m.group_radius;
            let lw = if m.has_cava { 94.0 } else { 78.0 };
            let rw = 82.0;
            draw_island(cr, Rect::new(7.0, y, lw, bh), r, m.accent_border, 0.94, pal);
            draw_island(cr, Rect::new(w - rw - 7.0, y, rw, bh), r, m.accent_border, 0.94, pal);
            let cy = y + bh * 0.5;
            draw_ws_dots(cr, 13.0, cy, pal, sq);
            if m.has_cava {
                draw_cava_bars(cr, 62.0, cy, pal);
            }
            draw_status_pills(cr, w - 13.0, cy, pal, m.block_prefix, sq);
        }
        BarShape::TopThreeIslands | BarShape::BottomThreeIslands => {
            let bh = 15.0;
            let y = if matches!(m.shape, BarShape::TopThreeIslands) { 4.5 } else { h - bh - 4.5 };
            let r = m.group_radius;
            let lw = 70.0;
            let cw = if m.has_hero_center { 64.0 } else { 44.0 };
            let rw = 72.0;
            let cx = (w - cw) * 0.5;
            draw_island(cr, Rect::new(7.0, y, lw, bh), r, m.accent_border, 0.94, pal);
            draw_island(cr, Rect::new(cx, y, cw, bh), r, true, 0.96, pal);
            draw_island(cr, Rect::new(w - rw - 7.0, y, rw, bh), r, m.accent_border, 0.94, pal);
            let cy = y + bh * 0.5;
            draw_ws_dots(cr, 13.0, cy, pal, sq);
            if m.has_cava {
                draw_cava_bars(cr, cx + 14.0, cy, pal);
            } else if m.has_center_dial {
                cr.arc(cx + 14.0, cy, 4.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.95);
                let _ = cr.stroke();
                rounded_rect(cr, cx + 23.0, cy - 2.4, cw - 30.0, 4.8, 2.0);
                pal.window_fg.set_rgba(cr, 0.50);
                let _ = cr.fill();
            } else {
                rounded_rect(cr, cx + 10.0, cy - 2.6, cw - 20.0, 5.2, 2.4);
                pal.accent.set_rgba(cr, 0.78);
                let _ = cr.fill();
            }
            draw_status_pills(cr, w - 13.0, cy, pal, false, sq);
        }
        BarShape::TopFourBlocks => {
            let y = 4.5;
            let bh = 15.0;
            let blocks = [(7.0, 58.0), (70.0, 42.0), (120.0, 44.0), (w - 83.0, 76.0)];
            for (idx, (bx, bw)) in blocks.iter().enumerate() {
                draw_island(cr, Rect::new(*bx, y, *bw, bh), 0.0, true, 0.96, pal);
                let cy = y + bh * 0.5;
                match idx {
                    0 => draw_ws_dots(cr, bx + 5.0, cy, pal, true),
                    1 | 2 => {
                        rounded_rect(cr, bx + 6.0, cy - 2.2, bw - 12.0, 4.4, 0.0);
                        pal.accent.set_rgba(cr, if idx == 2 { 0.82 } else { 0.35 });
                        let _ = cr.fill();
                    }
                    _ => draw_status_pills(cr, bx + bw - 5.0, cy, pal, false, true),
                }
            }
        }
        BarShape::LeftVerticalRail => {
            let x = 4.5;
            let y = 5.0;
            let bw = 16.0;
            let bh = h - 10.0;
            fill_and_stroke_surface(cr, Rect::new(x, y, bw, bh), m.bar_radius, m, pal);
            let cx = x + bw * 0.5;
            // Emblem square at top
            rounded_rect(cr, cx - 4.0, y + 6.0, 8.0, 8.0, if sq { 0.0 } else { 2.5 });
            pal.accent.set_rgba(cr, 0.92);
            let _ = cr.fill();
            // Vertical workspace pills
            for i in 0..5 {
                let py = y + 26.0 + i as f64 * 9.5;
                let ph = if i == 0 { 9.0 } else { 5.0 };
                rounded_rect(cr, cx - 2.5, py, 5.0, ph, if sq { 0.0 } else { 2.5 });
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.95);
                } else {
                    pal.window_fg.set_rgba(cr, 0.30);
                }
                let _ = cr.fill();
            }
            // Bottom clock & tray pips
            for i in 0..3 {
                rounded_rect(cr, cx - 3.5, y + bh - 26.0 + i as f64 * 7.5, 7.0, 4.0, if sq { 0.0 } else { 1.8 });
                pal.window_fg.set_rgba(cr, 0.35);
                let _ = cr.fill();
            }
        }
    }
}

fn draw_companion_hud(cr: &Context, w: f64, h: f64, m: &PresetPreviewModel, pal: PreviewPalette) {
    match m.hud {
        HudCompanion::None => {}
        HudCompanion::CockpitBar => {
            // Full-width bottom surface with top accent rail + telemetry blocks
            let bh = 13.0;
            let y = h - bh;
            pal.card_bg.set_rgba(cr, 0.96);
            cr.rectangle(0.0, y, w, bh);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.95);
            cr.set_line_width(1.4);
            cr.move_to(0.0, y);
            cr.line_to(w, y);
            let _ = cr.stroke();
            for i in 0..6 {
                let tx = 8.0 + i as f64 * ((w - 16.0) / 6.0);
                let tw = ((w - 16.0) / 6.0) - 6.0;
                cr.rectangle(tx, y + 3.5, tw, 6.0);
                if i == 0 || i == 3 {
                    pal.accent.set_rgba(cr, 0.45);
                } else {
                    pal.window_fg.set_rgba(cr, 0.22);
                }
                let _ = cr.fill();
            }
        }
        HudCompanion::DraftRuler => {
            // Top edge architectural CAD millimeter ruler
            let rh = 11.0;
            pal.card_bg.set_rgba(cr, 0.78);
            cr.rectangle(0.0, 0.0, w, rh);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.72);
            cr.set_line_width(0.8);
            cr.move_to(0.0, rh);
            cr.line_to(w, rh);
            let _ = cr.stroke();
            let mut x = 8.0;
            let mut idx = 0usize;
            while x < w - 6.0 {
                let tick_h = if idx.is_multiple_of(5) { 6.5 } else { 3.2 };
                pal.accent.set_rgba(cr, if idx.is_multiple_of(5) { 0.88 } else { 0.42 });
                cr.set_line_width(0.8);
                cr.move_to(x, 0.0);
                cr.line_to(x, tick_h);
                let _ = cr.stroke();
                x += 6.0;
                idx += 1;
            }
        }
        HudCompanion::ThemeHud(slug) => match m.location {
            BarLocation::Bottom => {
                // Top companion HUD (e.g. Swiss folio, Chronos meridian, Tape VU-meters)
                let hh = 9.0;
                pal.card_bg.set_rgba(cr, 0.86);
                cr.rectangle(0.0, 0.0, w, hh);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, 0.75);
                cr.set_line_width(1.0);
                cr.move_to(0.0, hh);
                cr.line_to(w, hh);
                let _ = cr.stroke();
                if slug == "tape" {
                    for i in 0..10 {
                        let rx = 18.0 + i as f64 * 23.0;
                        pal.accent.set_rgba(cr, if i % 3 == 0 { 0.92 } else { 0.46 });
                        cr.rectangle(rx, 2.5, 14.0, 4.0);
                        let _ = cr.fill();
                    }
                } else {
                    rounded_rect(cr, w * 0.5 - 32.0, 2.5, 64.0, 3.8, 1.5);
                    pal.accent.set_rgba(cr, 0.55);
                    let _ = cr.fill();
                }
            }
            BarLocation::Left => {
                // Bottom-right companion stamp / origami ribbon
                let sw = 68.0;
                let sh = 11.0;
                let sx = w - sw - 6.0;
                let sy = h - sh - 5.0;
                draw_island(cr, Rect::new(sx, sy, sw, sh), if slug == "origami" { 0.0 } else { 3.0 }, true, 0.92, pal);
                pal.accent.set_rgba(cr, 0.88);
                rounded_rect(cr, sx + 5.0, sy + 3.2, 10.0, 4.6, 1.0);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, 0.44);
                rounded_rect(cr, sx + 19.0, sy + 3.6, sw - 25.0, 3.8, 1.0);
                let _ = cr.fill();
            }
            BarLocation::Top => {
                // Bottom slim Cairo HUD telemetry / spectrum ribbon
                let sh = 9.0;
                let sy = h - sh;
                pal.card_bg.set_rgba(cr, 0.84);
                cr.rectangle(0.0, sy, w, sh);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, 0.82);
                cr.set_line_width(1.0);
                cr.move_to(0.0, sy);
                cr.line_to(w, sy);
                let _ = cr.stroke();
                let count: usize = if slug == "aurora" || slug == "sonar" { 18 } else { 6 };
                let step = (w - 32.0) / count as f64;
                for i in 0..count {
                    let x = 16.0 + i as f64 * step;
                    let bw = (step * 0.58).max(2.0);
                    let bh = if slug == "aurora" || slug == "sonar" {
                        2.5 + ((i * 3) % 5) as f64 * 0.9
                    } else {
                        3.5
                    };
                    pal.accent.set_rgba(cr, if i.is_multiple_of(2) { 0.90 } else { 0.52 });
                    cr.rectangle(x, sy + (sh - bh) * 0.5, bw, bh);
                    let _ = cr.fill();
                }
            }
        },
    }
}

pub fn draw_preset_preview(cr: &Context, w: f64, h: f64, p: &PresetSpec, pal: PreviewPalette) {
    let m = PresetPreviewModel::from_preset(p);
    draw_backdrop(cr, w, h, pal);

    // Reserve desktop margins for primary bar & optional HUD companion so tiled windows avoid overlap
    let mut left_res = m.edge_pad;
    let mut top_res = m.edge_pad;
    let right_res = m.edge_pad;
    let mut bot_res = m.edge_pad;

    match m.location {
        BarLocation::Top => top_res += 19.5,
        BarLocation::Bottom => bot_res += 21.0,
        BarLocation::Left => left_res += 21.5,
    }

    match m.hud {
        HudCompanion::None => {}
        HudCompanion::CockpitBar => bot_res += 14.0,
        HudCompanion::DraftRuler => top_res += 12.0,
        HudCompanion::ThemeHud(_) => match m.location {
            BarLocation::Top => bot_res += 10.0,
            BarLocation::Bottom => top_res += 10.0,
            BarLocation::Left => bot_res += 12.0,
        },
    }

    draw_tiled_windows(
        cr,
        left_res,
        top_res,
        (w - left_res - right_res).max(20.0),
        (h - top_res - bot_res).max(20.0),
        &m,
        pal,
    );
    draw_primary_bar(cr, w, h, &m, pal);
    draw_companion_hud(cr, w, h, &m, pal);
}

fn draw_lock_clock_bars(cr: &Context, cx: f64, cy: f64, width: f64, height: f64, pal: PreviewPalette) {
    let half = width * 0.44;
    let gap = width * 0.12;
    let r = (height * 0.24).min(2.6);
    rounded_rect(cr, cx - width * 0.5, cy - height * 0.5, half, height, r);
    pal.window_fg.set_rgba(cr, 0.92);
    let _ = cr.fill();
    rounded_rect(cr, cx + gap * 0.5, cy - height * 0.5, half, height, r);
    pal.window_fg.set_rgba(cr, 0.92);
    let _ = cr.fill();
    // Colon dots in accent color
    pal.accent.set_rgba(cr, 0.95);
    cr.arc(cx, cy - height * 0.22, 1.3, 0.0, 2.0 * std::f64::consts::PI);
    let _ = cr.fill();
    cr.arc(cx, cy + height * 0.22, 1.3, 0.0, 2.0 * std::f64::consts::PI);
    let _ = cr.fill();
}

fn draw_lock_input(
    cr: &Context,
    rect: Rect,
    r: f64,
    underline_only: bool,
    pal: PreviewPalette,
) {
    let Rect { x, y, w, h } = rect;
    if underline_only {
        pal.accent.set_rgba(cr, 0.90);
        cr.set_line_width(1.3);
        cr.move_to(x, y + h);
        cr.line_to(x + w, y + h);
        let _ = cr.stroke();
    } else {
        rounded_rect(cr, x, y, w, h, r);
        pal.card_bg.set_rgba(cr, 0.86);
        let _ = cr.fill_preserve();
        pal.accent.set_rgba(cr, 0.78);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }
    // Masked password dots + live charge underline hint
    for i in 0..5 {
        cr.arc(
            x + 11.0 + i as f64 * 7.5,
            y + h * 0.5,
            1.6,
            0.0,
            2.0 * std::f64::consts::PI,
        );
        pal.window_fg.set_rgba(cr, if i < 4 { 0.82 } else { 0.32 });
        let _ = cr.fill();
    }
}

fn draw_chamfer_box(cr: &Context, x: f64, y: f64, w: f64, h: f64, cut: f64) {
    cr.new_sub_path();
    cr.move_to(x + cut, y);
    cr.line_to(x + w, y);
    cr.line_to(x + w, y + h - cut);
    cr.line_to(x + w - cut, y + h);
    cr.line_to(x, y + h);
    cr.line_to(x, y + cut);
    cr.close_path();
}

fn draw_corner_brackets(cr: &Context, w: f64, h: f64, m: f64, arm: f64, lw: f64, pal: PreviewPalette) {
    pal.accent.set_rgba(cr, 0.90);
    cr.set_line_width(lw);
    for &(x, y, dx, dy) in &[
        (m, m, arm, arm),
        (w - m, m, -arm, arm),
        (m, h - m, arm, -arm),
        (w - m, h - m, -arm, -arm),
    ] {
        cr.move_to(x + dx, y);
        cr.line_to(x, y);
        cr.line_to(x, y + dy);
    }
    let _ = cr.stroke();
}

/// Live Cairo miniature architectural preview for every `soberano-lock-rs` style,
/// mirroring 1:1 the actual layout, quadrant, DNA chrome and motion motifs of
/// each parent theme (colored 100% from live Matugen `PreviewPalette`).
pub fn draw_lock_preview(cr: &Context, w: f64, h: f64, style: &str, pal: PreviewPalette) {
    draw_backdrop(cr, w, h, pal);

    match style {
        "auto" => {
            // Split composition: desktop bars on left syncing with living lock card on right
            rounded_rect(cr, 14.0, 14.0, w * 0.40, h - 28.0, 7.0);
            pal.card_bg.set_rgba(cr, 0.82);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.22);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            rounded_rect(cr, 20.0, 20.0, w * 0.40 - 12.0, 9.0, 4.0);
            pal.accent.set_rgba(cr, 0.72);
            let _ = cr.fill();
            for row in 0..3 {
                rounded_rect(cr, 22.0, 38.0 + row as f64 * 16.0, 42.0 + (row % 2) as f64 * 18.0, 8.0, 3.0);
                pal.window_fg.set_rgba(cr, 0.22);
                let _ = cr.fill();
            }

            // Sync link beam in center
            pal.accent.set_rgba(cr, 0.92);
            cr.set_line_width(1.6);
            cr.move_to(14.0 + w * 0.40 + 4.0, h * 0.5);
            cr.line_to(w * 0.56 - 4.0, h * 0.5);
            let _ = cr.stroke();
            cr.arc(w * 0.50, h * 0.5, 4.2, 0.0, 2.0 * std::f64::consts::PI);
            let _ = cr.fill();

            // Right live lockscreen mini-card
            let rx = w * 0.56;
            let rw = w - rx - 14.0;
            rounded_rect(cr, rx, 14.0, rw, h - 28.0, 8.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.86);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, rx + rw * 0.5, 46.0, 42.0, 14.0, pal);
            draw_lock_input(cr, Rect::new(rx + 14.0, 74.0, rw - 28.0, 14.0), 7.0, false, pal);
        }
        "nordic-card" => {
            // 01 Nordic Slate: airy OPEN floating clock at top + Scandinavian twin horizon
            // + separate frosted bottom auth card topped by 3 signature Nordic chips
            draw_lock_clock_bars(cr, w * 0.5, 29.0, 62.0, 18.0, pal);
            pal.accent.set_rgba(cr, 0.55);
            cr.set_line_width(1.0);
            cr.move_to(w * 0.5 - 64.0, 47.0);
            cr.line_to(w * 0.5 - 12.0, 47.0);
            cr.move_to(w * 0.5 + 12.0, 47.0);
            cr.line_to(w * 0.5 + 64.0, 47.0);
            let _ = cr.stroke();
            cr.arc(w * 0.5, 47.0, 2.4, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.95);
            let _ = cr.fill();

            // Separate bottom frosted auth card
            rounded_rect(cr, w * 0.5 - 64.0, 62.0, 128.0, 54.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.62);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            // 3 Nordic status chips on top edge
            for (dx, cw, a) in [(-24.0, 14.0, 0.55), (-6.0, 22.0, 0.95), (20.0, 10.0, 0.55)] {
                rounded_rect(cr, w * 0.5 + dx, 68.0, cw, 3.5, 1.8);
                pal.accent.set_rgba(cr, a);
                let _ = cr.fill();
            }
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 84.0, 96.0, 15.0), 4.0, false, pal);
        }
        "cyber-hud" => {
            // 02 Cyberpunk Glow: 4 corner L-brackets + left glowing neon spine + left clock
            // + bottom-left chamfered HUD deck + right telemetry bars & neon rain
            draw_corner_brackets(cr, w, h, 8.0, 10.0, 1.3, pal);
            for i in 0..6 {
                let rx = w * 0.62 + i as f64 * 14.0;
                let ry = 36.0 + ((i * 19) % 40) as f64;
                pal.accent.set_rgba(cr, if i % 2 == 0 { 0.42 } else { 0.22 });
                cr.rectangle(rx, ry, 1.5, 28.0);
                let _ = cr.fill();
            }
            // Top-right cyber telemetry bars
            for i in 0..3 {
                let bw = 26.0 + ((i * 13) % 20) as f64;
                pal.accent.set_rgba(cr, 0.78);
                cr.rectangle(w - 16.0 - bw, 16.0 + i as f64 * 6.0, bw, 2.8);
                let _ = cr.fill();
            }
            // Vertical neon spine + glowing traveling bead beside top-left clock
            pal.accent.set_rgba(cr, 0.72);
            cr.rectangle(18.0, 18.0, 2.4, 42.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.96);
            cr.rectangle(17.2, 26.0, 4.0, 12.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, 58.0, 36.0, 56.0, 16.0, pal);

            // Bottom-left chamfered HUD auth deck
            draw_chamfer_box(cr, 18.0, 68.0, 134.0, 48.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.92);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(18.0, 76.0, 2.8, 32.0);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(28.0, 86.0, 110.0, 15.0), 0.0, false, pal);
        }
        "velvet-card" => {
            // 03 Catppuccin Velvet: plush 28px velvet pill canopy + floating top 3-pearl pill crest + warm bokeh
            for (bx, by, br, a) in [(32.0, 32.0, 14.0, 0.16), (230.0, 38.0, 18.0, 0.18), (218.0, 104.0, 12.0, 0.14), (44.0, 102.0, 10.0, 0.12)] {
                cr.arc(bx, by, br, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                let _ = cr.fill();
            }
            rounded_rect(cr, w * 0.5 - 68.0, 22.0, 136.0, h - 38.0, 20.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.58);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            // Floating top velvet pill crest with 3 pastel pearls
            rounded_rect(cr, w * 0.5 - 26.0, 15.0, 52.0, 14.0, 7.0);
            pal.card_bg.set_rgba(cr, 0.96);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.80);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            for dx in [-11.0, 0.0, 11.0] {
                cr.arc(w * 0.5 + dx, 22.0, 2.4, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, if dx == 0.0 { 0.98 } else { 0.68 });
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, w * 0.5, 54.0, 52.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 84.0, 96.0, 15.0), 7.5, false, pal);
        }
        "zen-split" => {
            // 04 Japanese Minimalist: translucent shoji frame + vertical seam + hanko square + expanding zen ripple
            rounded_rect(cr, 20.0, 18.0, w - 40.0, h - 36.0, 3.0);
            pal.card_bg.set_rgba(cr, 0.64);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.42);
            cr.set_line_width(0.9);
            let _ = cr.stroke();
            // Concentric zen ripple centered on seam
            cr.arc(w * 0.50, h * 0.50, 32.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.28);
            cr.set_line_width(0.9);
            let _ = cr.stroke();
            // Vertical shoji divider + hanko seal square
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(1.3);
            cr.move_to(w * 0.50, 22.0);
            cr.line_to(w * 0.50, h - 22.0);
            let _ = cr.stroke();
            cr.rectangle(w * 0.50 - 4.0, 19.0, 8.0, 8.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.28, h * 0.52, 54.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.56, h * 0.52 - 7.0, 80.0, 14.0), 0.0, true, pal);
        }
        "everforest-sanctuary" => {
            // 05 Everforest Mist: LEFT-ANCHORED botanical card (open right forest with fireflies!)
            for (fx, fy, fr) in [(164.0, 28.0, 2.5), (196.0, 44.0, 3.0), (228.0, 24.0, 2.2), (182.0, 86.0, 2.8), (236.0, 96.0, 2.4), (212.0, 66.0, 2.0)] {
                cr.arc(fx, fy, fr * 2.2, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.20);
                let _ = cr.fill();
                cr.arc(fx, fy, fr, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.88);
                let _ = cr.fill();
            }
            // Left-anchored organic grove sanctuary card
            rounded_rect(cr, 16.0, 16.0, 124.0, h - 32.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.66);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            // Vertical botanical stem + 3 dew pearls
            pal.accent.set_rgba(cr, 0.85);
            rounded_rect(cr, 23.0, 26.0, 2.5, h - 52.0, 1.2);
            let _ = cr.fill();
            for i in 0..3 {
                cr.arc(34.0 + i as f64 * 8.0, 27.0, 2.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, if i == 1 { 0.96 } else { 0.62 });
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, 68.0, 50.0, 54.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(32.0, 82.0, 96.0, 14.0), 5.0, false, pal);
        }
        "crimson-eclipse" => {
            // 06 Crimson Eclipse: top eclipse disc + bright corona arc + horizontal solar wings + armored bottom bay
            let cx = w * 0.5;
            let cy = 44.0;
            // Solar wings
            pal.accent.set_rgba(cr, 0.65);
            cr.set_line_width(1.2);
            cr.move_to(cx - 74.0, cy);
            cr.line_to(cx - 32.0, cy);
            cr.move_to(cx + 32.0, cy);
            cr.line_to(cx + 74.0, cy);
            let _ = cr.stroke();
            // Eclipse ring + bright corona flare
            cr.arc(cx, cy, 29.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.42);
            cr.set_line_width(1.4);
            let _ = cr.stroke();
            cr.arc(cx, cy, 29.0, -2.4, -0.5);
            pal.accent.set_rgba(cr, 0.98);
            cr.set_line_width(2.6);
            let _ = cr.stroke();
            cr.arc(cx, cy, 25.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.window_bg.set_rgba(cr, 0.92);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, cx, cy, 42.0, 12.0, pal);
            // Armored bottom auth bay with top & bottom accent stripes
            rounded_rect(cr, cx - 60.0, 82.0, 120.0, 36.0, 3.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(cx - 60.0, 82.0, 120.0, 2.6);
            cr.rectangle(cx - 60.0, 115.6, 120.0, 2.4);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(cx - 48.0, 94.0, 96.0, 13.0), 2.0, false, pal);
        }
        "aurora-dual" => {
            // 07 Aurora Soundstage: flowing northern-lights curtains + TOP clock capsule + open center + BOTTOM auth capsule with 9-bar EQ
            for i in 0..9 {
                let ax = 12.0 + i as f64 * 28.0;
                pal.accent.set_rgba(cr, if i % 2 == 0 { 0.24 } else { 0.13 });
                rounded_rect(cr, ax, 4.0, 16.0, 56.0 + (i % 3) as f64 * 16.0, 8.0);
                let _ = cr.fill();
            }
            // Top clock capsule
            rounded_rect(cr, w * 0.5 - 58.0, 12.0, 116.0, 38.0, 11.0);
            pal.card_bg.set_rgba(cr, 0.84);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.72);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 31.0, 50.0, 14.0, pal);

            // Bottom auth capsule + 9-bar live dancing EQ
            rounded_rect(cr, w * 0.5 - 64.0, 74.0, 128.0, 46.0, 11.0);
            pal.card_bg.set_rgba(cr, 0.84);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.72);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 84.0, 96.0, 13.0), 6.5, false, pal);
            draw_cava_bars(cr, w * 0.5 - 12.0, 108.0, pal);
        }
        "sakura-corner" => {
            // 08 Tokyo Sakura: top-center mini notch pill + TOP-RIGHT floating clock + BOTTOM-LEFT glass pod + diagonal tumbling petals
            rounded_rect(cr, w * 0.5 - 24.0, 0.0, 48.0, 10.0, 5.0);
            pal.card_bg.set_rgba(cr, 0.94);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.75);
            cr.set_line_width(0.9);
            let _ = cr.stroke();

            // Drifting blossom petals across open diagonal
            for (px, py) in [(32.0, 24.0), (74.0, 40.0), (144.0, 70.0), (186.0, 96.0), (224.0, 76.0), (118.0, 30.0)] {
                cr.save().ok();
                cr.translate(px, py);
                cr.rotate(-0.5);
                rounded_rect(cr, -4.0, -2.0, 8.0, 4.0, 2.0);
                pal.accent.set_rgba(cr, 0.76);
                let _ = cr.fill();
                cr.restore().ok();
            }
            // Top-right floating display clock + hairline
            draw_lock_clock_bars(cr, w - 54.0, 34.0, 54.0, 15.0, pal);
            pal.accent.set_rgba(cr, 0.78);
            cr.rectangle(w - 82.0, 48.0, 56.0, 1.8);
            let _ = cr.fill();
            // Bottom-left frosted cherry-blossom glass pod
            rounded_rect(cr, 16.0, 64.0, 114.0, 52.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.78);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(26.0, 88.0, 94.0, 14.0), 7.0, false, pal);
        }
        "frost-glass" => {
            // 09 Glassmorphism Frost: double offset refractive frost frame + 4 gleaming corner vertices + diagonal glass sheen
            rounded_rect(cr, w * 0.5 - 82.0, 12.0, 164.0, h - 24.0, 16.0);
            pal.card_bg.set_rgba(cr, 0.34);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.28);
            cr.set_line_width(0.9);
            let _ = cr.stroke();
            for &(vx, vy) in &[
                (w * 0.5 - 82.0, 12.0),
                (w * 0.5 + 82.0, 12.0),
                (w * 0.5 - 82.0, h - 12.0),
                (w * 0.5 + 82.0, h - 12.0),
            ] {
                cr.arc(vx, vy, 2.5, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.92);
                let _ = cr.fill();
            }
            rounded_rect(cr, w * 0.5 - 70.0, 20.0, 140.0, h - 40.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.68);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.50);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            // Diagonal glass reflection sheen
            pal.window_fg.set_rgba(cr, 0.16);
            cr.new_sub_path();
            cr.move_to(w * 0.5 - 44.0, 20.0);
            cr.line_to(w * 0.5 - 12.0, 20.0);
            cr.line_to(w * 0.5 - 56.0, h - 20.0);
            cr.line_to(w * 0.5 - 70.0, h - 20.0);
            cr.close_path();
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 56.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 80.0, 96.0, 14.0), 7.0, false, pal);
        }
        "rog-deck" => {
            // 10 ROG Cyber-HUD: 4 heavy corner brackets + TOP-LEFT giant clock + TOP-RIGHT Armory telemetry box + BOTTOM-LEFT double-striped chamfered cockpit
            draw_corner_brackets(cr, w, h, 7.0, 12.0, 1.8, pal);
            draw_lock_clock_bars(cr, 56.0, 32.0, 62.0, 16.0, pal);
            pal.accent.set_rgba(cr, 0.95);
            cr.rectangle(24.0, 46.0, 64.0, 2.6);
            let _ = cr.fill();

            // Top-right chamfered ROG Armory telemetry bay
            draw_chamfer_box(cr, w - 82.0, 16.0, 66.0, 34.0, 6.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.78);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            for i in 0..4 {
                let lw = 16.0 + ((i * 11 + 14) % 34) as f64;
                pal.accent.set_rgba(cr, if i % 2 == 0 { 0.94 } else { 0.58 });
                cr.rectangle(w - 74.0, 22.0 + i as f64 * 6.0, lw, 3.0);
                let _ = cr.fill();
            }

            // Heavy bottom-left chamfered cockpit with top & bottom armor rails
            draw_chamfer_box(cr, 20.0, 66.0, 138.0, 48.0, 11.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.94);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(34.0, 66.0, 110.0, 2.6);
            cr.rectangle(34.0, 111.4, 110.0, 2.6);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(32.0, 84.0, 112.0, 14.0), 0.0, false, pal);
        }
        "swiss-sidebar" => {
            // 11 Swiss Editorial: full-height left Bauhaus column (38%) + bold top bar + kinetic rule slider + pulsing square + open right stage
            let sw = w * 0.40;
            pal.card_bg.set_rgba(cr, 0.96);
            cr.rectangle(0.0, 0.0, sw, h);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(0.0, 0.0, sw, 4.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.30);
            cr.rectangle(sw, 0.0, 1.2, h);
            let _ = cr.fill();
            // Pulsing Bauhaus index square top-right of sidebar
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(sw - 18.0, 12.0, 8.0, 8.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, sw * 0.48, 42.0, 56.0, 16.0, pal);
            // Kinetic horizontal rule + sliding thick accent block
            pal.accent.set_rgba(cr, 0.45);
            cr.rectangle(14.0, 66.0, sw - 28.0, 1.5);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(38.0, 64.5, 22.0, 4.5);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(14.0, 86.0, sw - 28.0, 14.0), 0.0, false, pal);
        }
        "retro-tty" => {
            // 12 Retro Terminal: CRT phosphor scanlines + centered sharp terminal window + filled titlebar + blinking cursor LED
            pal.accent.set_rgba(cr, 0.14);
            let mut y = 5.0;
            while y < h {
                cr.rectangle(0.0, y, w, 1.0);
                y += 4.5;
            }
            let _ = cr.fill();
            let tx = 30.0;
            let ty = 14.0;
            let tw = w - 60.0;
            let th = h - 28.0;
            cr.rectangle(tx, ty, tw, th);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.94);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            // Filled terminal titlebar + blinking phosphor block cursor
            cr.rectangle(tx, ty, tw, 14.0);
            pal.accent.set_rgba(cr, 0.24);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(0.9);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(tx + tw - 11.0, ty + 4.0, 6.0, 6.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5, 52.0, 56.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(tx + 18.0, 82.0, tw - 36.0, 14.0), 0.0, false, pal);
        }
        "archipelago-islands" => {
            // 13 Archipelago Float: TRIO DE ILHAS diagonal levitating islands (top-left clock, top-right status islet, bottom-right auth)
            rounded_rect(cr, 16.0, 14.0, 102.0, 44.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.72);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, 67.0, 36.0, 50.0, 14.0, pal);

            // Top-right miniature floating status islet
            rounded_rect(cr, w - 74.0, 22.0, 56.0, 18.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.72);
            let _ = cr.stroke();
            for i in 0..3 {
                cr.arc(w - 58.0 + i as f64 * 12.0, 31.0, 2.2, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, if i == 1 { 0.96 } else { 0.58 });
                let _ = cr.fill();
            }

            // Bottom-right levitating auth island
            rounded_rect(cr, w - 134.0, 68.0, 118.0, 48.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.78);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w - 122.0, 86.0, 94.0, 14.0), 7.0, false, pal);
        }
        "macos-dock" => {
            // 14 macOS Dock: top-center Dynamic Island pill + airy high clock + compact bottom translucent dock capsule with 3 pips
            rounded_rect(cr, w * 0.5 - 24.0, 8.0, 48.0, 10.0, 5.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.30);
            cr.set_line_width(0.8);
            let _ = cr.stroke();
            rounded_rect(cr, w * 0.5 - 10.0, 11.5, 20.0, 3.0, 1.5);
            pal.accent.set_rgba(cr, 0.85);
            let _ = cr.fill();

            draw_lock_clock_bars(cr, w * 0.5, 42.0, 64.0, 18.0, pal);

            rounded_rect(cr, w * 0.5 - 66.0, h - 42.0, 132.0, 32.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.36);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w * 0.5 - 50.0, h - 35.0, 100.0, 13.0), 6.5, false, pal);
            for dx in [-8.0, 0.0, 8.0] {
                cr.arc(w * 0.5 + dx, h - 15.0, 1.8, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, if dx == 0.0 { 0.95 } else { 0.52 });
                let _ = cr.fill();
            }
        }
        "stealth-strip" => {
            // 15 Stealth Dark: TOP-RIGHT floating monospace clock + full-width bottom noir strip
            // + gliding bright laser horizon + LEFT underline input + RIGHT breathing status dot
            draw_lock_clock_bars(cr, w - 50.0, 34.0, 58.0, 16.0, pal);
            let sy = h - 34.0;
            pal.card_bg.set_rgba(cr, 0.96);
            cr.rectangle(0.0, sy, w, 34.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.24);
            cr.set_line_width(0.9);
            cr.move_to(0.0, sy);
            cr.line_to(w, sy);
            let _ = cr.stroke();
            // Bright gliding laser horizon pulse segment
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(w * 0.54, sy - 1.0, 56.0, 2.6);
            let _ = cr.fill();
            // Left underline password bar + right breathing dot
            draw_lock_input(cr, Rect::new(16.0, sy + 11.0, 102.0, 14.0), 0.0, true, pal);
            cr.arc(w - 16.0, sy + 14.0, 2.8, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.98);
            let _ = cr.fill();
        }
        "blueprint-cad" => {
            // 16 Blueprint Cyanotype: technical CAD grid + sheet perimeter border + top moving scanner tick + top-left clock + bottom-right title block
            pal.accent.set_rgba(cr, 0.14);
            cr.set_line_width(0.6);
            let mut gx = 16.0;
            while gx < w {
                cr.move_to(gx, 0.0);
                cr.line_to(gx, h);
                gx += 16.0;
            }
            let mut gy = 16.0;
            while gy < h {
                cr.move_to(0.0, gy);
                cr.line_to(w, gy);
                gy += 16.0;
            }
            let _ = cr.stroke();
            cr.rectangle(9.0, 9.0, w - 18.0, h - 18.0);
            pal.accent.set_rgba(cr, 0.72);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            // Moving top registration slider + vertical scan hairline
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(w * 0.44, 7.5, 28.0, 3.0);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.24);
            cr.rectangle(w * 0.48, 9.0, 1.0, h - 18.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, 56.0, 34.0, 54.0, 15.0, pal);
            // Bottom-right compartmentalized CAD title block
            cr.rectangle(w - 122.0, h - 50.0, 113.0, 41.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            cr.move_to(w - 122.0, h - 39.0);
            cr.line_to(w - 9.0, h - 39.0);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w - 114.0, h - 32.0, 96.0, 13.0), 0.0, false, pal);
        }
        "portal-ring" => {
            // 17 Portal C-137: glowing spiral vortex + counter-rotating concentric rings + 2 orbiting sparks + rounded lower lab tech pod
            let cx = w * 0.5;
            let cy = 44.0;
            cr.arc(cx, cy, 34.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.20);
            let _ = cr.fill();
            for (r, a) in [(33.0, 0.55), (25.0, 0.92)] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                cr.set_line_width(1.5);
                let _ = cr.stroke();
            }
            // Two counter-orbiting dimensional spark satellites
            for &(sx, sy) in &[(cx + 30.0, cy - 14.0), (cx - 28.0, cy + 16.0)] {
                cr.arc(sx, sy, 3.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.98);
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, cx, cy, 38.0, 12.0, pal);
            rounded_rect(cr, cx - 58.0, 82.0, 116.0, 36.0, 8.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(cx - 46.0, 94.0, 92.0, 13.0), 6.5, false, pal);
        }
        "baphomet-altar" => {
            // 18 Baphomet Sigil: tall central engraved double-bezel monolith + huge occult seal ring behind it + rising ember sparks
            for (ex, ey) in [(26.0, 96.0), (42.0, 52.0), (54.0, 24.0), (234.0, 86.0), (216.0, 42.0), (202.0, 108.0)] {
                cr.arc(ex, ey, 2.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.88);
                let _ = cr.fill();
            }
            let cx = w * 0.5;
            let cy = h * 0.5;
            // Huge rotating occult seal ring framing the entire monolith
            cr.arc(cx, cy, 56.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.45);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            // Tall engraved double-bezel ceremonial monolith
            let mw = 96.0;
            let mh = 96.0;
            cr.rectangle(cx - mw * 0.5, cy - mh * 0.5, mw, mh);
            pal.card_bg.set_rgba(cr, 0.94);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.90);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            cr.rectangle(cx - mw * 0.5 + 4.0, cy - mh * 0.5 + 4.0, mw - 8.0, mh - 8.0);
            pal.accent.set_rgba(cr, 0.45);
            cr.set_line_width(0.8);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(cx - mw * 0.5, cy - mh * 0.5, mw, 3.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, cx, 46.0, 48.0, 14.0, pal);
            draw_lock_input(cr, Rect::new(cx - 38.0, 84.0, 76.0, 13.0), 1.0, false, pal);
        }
        "chronos-astrolabe" => {
            // 19 Chronos Astrolabe: triple concentric astrolabe rings + N/S/E/W cardinal ticks + bright orbiting planet dot + bottom engraved brass dock
            let cx = w * 0.5;
            let cy = 44.0;
            for (r, a) in [(34.0, 0.42), (28.0, 0.78), (21.0, 0.52)] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            }
            // Cardinal N/S/E/W ticks
            pal.accent.set_rgba(cr, 0.95);
            cr.set_line_width(1.2);
            cr.move_to(cx, cy - 38.0); cr.line_to(cx, cy - 30.0);
            cr.move_to(cx, cy + 30.0); cr.line_to(cx, cy + 38.0);
            cr.move_to(cx - 38.0, cy); cr.line_to(cx - 30.0, cy);
            cr.move_to(cx + 30.0, cy); cr.line_to(cx + 38.0, cy);
            let _ = cr.stroke();
            // Orbiting celestial planet dot
            cr.arc(cx + 26.0, cy - 22.0, 3.4, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.98);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, cx, cy, 40.0, 12.0, pal);
            rounded_rect(cr, cx - 58.0, 84.0, 116.0, 34.0, 4.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.80);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(cx - 46.0, 95.0, 92.0, 13.0), 3.0, false, pal);
        }
        "sonar-radar" => {
            // 20 Radar Sonar: concentric PPI range rings + full crosshair axes + sweeping radar wedge + 3 glowing target blips + sharp bottom telemetry dock
            let cx = w * 0.5;
            let cy = 46.0;
            for r in [16.0, 27.0, 38.0] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.44);
                cr.set_line_width(0.9);
                let _ = cr.stroke();
            }
            // Crosshair range axes
            pal.accent.set_rgba(cr, 0.28);
            cr.move_to(cx - 46.0, cy); cr.line_to(cx + 46.0, cy);
            cr.move_to(cx, cy - 42.0); cr.line_to(cx, cy + 42.0);
            let _ = cr.stroke();
            // Sweep wedge
            cr.move_to(cx, cy);
            cr.arc(cx, cy, 38.0, -1.1, -0.35);
            cr.close_path();
            pal.accent.set_rgba(cr, 0.34);
            let _ = cr.fill();
            // 3 glowing radar blips with ping halos
            for (bx, by) in [(cx + 16.0, cy - 16.0), (cx - 22.0, cy + 9.0), (cx + 22.0, cy + 16.0)] {
                cr.arc(bx, by, 4.5, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.28);
                let _ = cr.fill();
                cr.arc(bx, by, 2.3, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.98);
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, cx, cy, 40.0, 12.0, pal);
            cr.rectangle(cx - 60.0, 88.0, 120.0, 32.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.86);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(cx - 48.0, 98.0, 96.0, 13.0), 0.0, false, pal);
        }
        "origami-fold" => {
            // 21 Origami Paper: TOP-RIGHT architectural clock + thick sharp underline + BOTTOM-LEFT 0px sharp card with HARD OFFSET SHADOW + 5px left fold bar + bottom-right step
            draw_lock_clock_bars(cr, w - 54.0, 32.0, 56.0, 16.0, pal);
            pal.accent.set_rgba(cr, 0.95);
            cr.rectangle(w - 84.0, 46.0, 58.0, 2.8);
            let _ = cr.fill();
            // Hard offset origami paper shadow
            pal.accent.set_rgba(cr, 0.34);
            cr.rectangle(24.0, 68.0, 122.0, 48.0);
            let _ = cr.fill();
            // Sharp 0px folded left card + bold 4px left fold crease
            cr.rectangle(18.0, 62.0, 122.0, 48.0);
            pal.card_bg.set_rgba(cr, 0.94);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.98);
            cr.rectangle(18.0, 62.0, 4.0, 48.0);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(30.0, 82.0, 98.0, 14.0), 0.0, false, pal);
            // Bottom-right secondary folded ribbon step
            pal.accent.set_rgba(cr, 0.28);
            cr.rectangle(w - 60.0, h - 22.0, 46.0, 12.0);
            let _ = cr.fill();
            cr.rectangle(w - 64.0, h - 25.0, 46.0, 12.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.85);
            let _ = cr.stroke();
        }
        "tape-cassette" => {
            // 22 Synthwave Tape: wide horizontal SPLIT cassette deck (LEFT clock, CENTER live vertical VU meter, RIGHT auth bay, top/bottom neon rails, 2 corner spools)
            let dx = 18.0;
            let dy = 26.0;
            let dw = w - 36.0;
            let dh = h - 52.0;
            // CRT phosphor sweep line behind deck
            pal.accent.set_rgba(cr, 0.22);
            cr.rectangle(0.0, dy + 16.0, w, 3.0);
            let _ = cr.fill();
            rounded_rect(cr, dx, dy, dw, dh, 4.0);
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.84);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            // Thick neon top & bottom cassette rails
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(dx, dy, dw, 2.8);
            pal.window_fg.set_rgba(cr, 0.72);
            cr.rectangle(dx, dy + dh - 2.8, dw, 2.8);
            let _ = cr.fill();
            // Center vertical seam + live vertical stereo VU meter bar
            pal.accent.set_rgba(cr, 0.40);
            cr.rectangle(w * 0.5 - 0.5, dy + 10.0, 1.0, dh - 20.0);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(w * 0.5 - 2.0, dy + dh - 36.0, 4.0, 26.0);
            let _ = cr.fill();
            // Left clock compartment + right auth bay
            draw_lock_clock_bars(cr, dx + dw * 0.25, dy + dh * 0.48, 52.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 + 12.0, dy + dh * 0.44, dw * 0.5 - 22.0, 14.0), 2.0, false, pal);
            // Two rotating cassette spool rings in bottom corners
            for rx in [dx + 12.0, dx + dw - 12.0] {
                cr.arc(rx, dy + dh - 12.0, 5.5, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.82);
                cr.set_line_width(1.1);
                let _ = cr.stroke();
            }
        }
        "biolum-dome" => {
            // 23 Biolum Reef: organic frosted sanctuary dome + 2 levitating corner bubble rings + rising bioluminescent spores
            for (sx, sy, sr) in [(26.0, 96.0, 2.4), (44.0, 34.0, 3.0), (228.0, 84.0, 2.6), (238.0, 28.0, 2.2), (208.0, 108.0, 2.8)] {
                cr.arc(sx, sy, sr * 2.1, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.22);
                let _ = cr.fill();
                cr.arc(sx, sy, sr, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.88);
                let _ = cr.fill();
            }
            // Two floating reef bubble rings perched on dome corners
            cr.arc(w * 0.5 - 66.0, 34.0, 13.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.55);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            cr.arc(w * 0.5 + 66.0, 96.0, 10.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.65);
            let _ = cr.stroke();

            rounded_rect(cr, w * 0.5 - 62.0, 14.0, 124.0, h - 28.0, 24.0);
            pal.card_bg.set_rgba(cr, 0.82);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.84);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 50.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 46.0, 80.0, 92.0, 15.0), 7.5, false, pal);
        }
        "store" => {
            // Custom Store lockscreen architecture preview
            rounded_rect(cr, w * 0.5 - 68.0, 18.0, 136.0, h - 36.0, 10.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            let cx = w * 0.5;
            cr.move_to(cx, 25.0);
            cr.line_to(cx + 7.0, 32.0);
            cr.line_to(cx, 39.0);
            cr.line_to(cx - 7.0, 32.0);
            cr.close_path();
            pal.accent.set_rgba(cr, 0.92);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, cx, 58.0, 50.0, 14.0, pal);
            draw_lock_input(cr, Rect::new(cx - 48.0, 82.0, 96.0, 14.0), 7.0, false, pal);
        }
        _ => {
            rounded_rect(cr, w * 0.5 - 66.0, 18.0, 132.0, h - 36.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.58);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 54.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 80.0, 96.0, 14.0), 7.0, false, pal);
        }
    }
}

/// Renders a live Cairo miniature desktop preview for each Launcher layout + surface material.
pub fn draw_launcher_preview(
    cr: &Context,
    w: f64,
    h: f64,
    layout_key: &str,
    material_key: &str,
    pal: PreviewPalette,
) {
    draw_backdrop(cr, w, h, pal);
    // Subtle desktop wallpaper + dimmed scrim behind the menu
    pal.window_bg.set_rgba(cr, 0.36);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Material visual properties applied live to every miniature (100% Matugen, light & dark safe)
    let is_light_palette = pal.window_bg.luminance() > 0.45;
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum MatFx {
        None,
        Grid,
        Glow,
        Paper,
        Acrylic,
        Wireframe,
        Clay,
        Phosphor,
    }
    let (surf_rgb, surf_alpha, border_rgb, border_alpha, border_w, radius, mat_fx) =
        match material_key {
            "glass" => (pal.window_bg, 0.72, pal.window_fg, 0.36, 1.0, 10.0, MatFx::None),
            "matte" => (pal.window_bg, 0.96, pal.window_fg, 0.24, 1.0, 7.0, MatFx::None),
            "brutalist" => (pal.window_bg, 0.96, pal.accent, 0.94, 1.8, 0.0, MatFx::Grid),
            "neon" => (pal.window_bg, 0.88, pal.accent, 0.96, 1.6, 7.0, MatFx::Glow),
            "paper" => (
                pal.card_bg.mix(pal.window_fg, 0.08),
                0.97,
                pal.window_fg,
                0.28,
                1.0,
                3.0,
                MatFx::Paper,
            ),
            "oled" if is_light_palette => {
                (pal.window_bg, 0.99, pal.accent, 0.40, 1.2, 6.0, MatFx::None)
            }
            "oled" => (Rgb::new(0.0, 0.0, 0.0), 0.98, pal.accent, 0.78, 1.2, 6.0, MatFx::None),
            "acrylic" => (
                pal.window_bg.mix(pal.window_fg, if is_light_palette { 0.06 } else { 0.14 }),
                0.60,
                pal.window_fg,
                0.52,
                1.1,
                12.0,
                MatFx::Acrylic,
            ),
            "wireframe" => (pal.window_bg, 0.22, pal.accent, 0.95, 1.15, 0.0, MatFx::Wireframe),
            "clay" => (
                pal.card_bg.mix(pal.accent, if is_light_palette { 0.12 } else { 0.18 }),
                0.98,
                pal.window_fg,
                0.26,
                1.6,
                14.0,
                MatFx::Clay,
            ),
            "phosphor" => (
                pal.window_bg.mix(pal.accent, if is_light_palette { 0.10 } else { 0.18 }),
                0.94,
                pal.accent,
                0.96,
                1.5,
                4.0,
                MatFx::Phosphor,
            ),
            _ => (
                pal.card_bg.mix(pal.window_bg, 0.45),
                0.92,
                pal.accent,
                0.55,
                1.2,
                8.0,
                MatFx::None,
            ),
        };

    let draw_shell_box = |cr: &Context, x: f64, y: f64, sw: f64, sh: f64, r_override: Option<f64>| {
        let r = r_override.unwrap_or(radius);
        if mat_fx == MatFx::Glow || mat_fx == MatFx::Phosphor {
            pal.accent.set_rgba(cr, if mat_fx == MatFx::Phosphor { 0.28 } else { 0.22 });
            rounded_rect(cr, x - 3.5, y - 3.5, sw + 7.0, sh + 7.0, r + 2.5);
            let _ = cr.fill();
        }
        if mat_fx == MatFx::Clay {
            // Soft outer clay drop cushion
            cr.set_source_rgba(0.0, 0.0, 0.0, if is_light_palette { 0.18 } else { 0.42 });
            rounded_rect(cr, x + 2.5, y + 3.5, sw, sh, r);
            let _ = cr.fill();
        }
        surf_rgb.set_rgba(cr, surf_alpha);
        rounded_rect(cr, x, y, sw, sh, r);
        let _ = cr.fill();

        match mat_fx {
            MatFx::Grid => {
                let _ = cr.save();
                rounded_rect(cr, x, y, sw, sh, r);
                cr.clip();
                pal.accent.set_rgba(cr, 0.14);
                cr.set_line_width(0.6);
                let mut gx = x + 10.0;
                while gx < x + sw {
                    cr.move_to(gx, y);
                    cr.line_to(gx, y + sh);
                    gx += 10.0;
                }
                let mut gy = y + 10.0;
                while gy < y + sh {
                    cr.move_to(x, gy);
                    cr.line_to(x + sw, gy);
                    gy += 10.0;
                }
                let _ = cr.stroke();
                let _ = cr.restore();
            }
            MatFx::Paper => {
                let _ = cr.save();
                rounded_rect(cr, x, y, sw, sh, r);
                cr.clip();
                pal.window_fg.set_rgba(cr, 0.08);
                cr.set_line_width(0.6);
                let mut gy = y + 9.0;
                while gy < y + sh {
                    cr.move_to(x, gy);
                    cr.line_to(x + sw, gy);
                    gy += 9.0;
                }
                let _ = cr.stroke();
                let _ = cr.restore();
            }
            MatFx::Acrylic => {
                // Frosted diagonal sheen + bright top specular edge
                let _ = cr.save();
                rounded_rect(cr, x, y, sw, sh, r);
                cr.clip();
                pal.window_fg.set_rgba(cr, if is_light_palette { 0.14 } else { 0.13 });
                cr.new_path();
                cr.move_to(x + sw * 0.10, y);
                cr.line_to(x + sw * 0.54, y);
                cr.line_to(x + sw * 0.24, y + sh);
                cr.line_to(x - sw * 0.10, y + sh);
                cr.close_path();
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if is_light_palette { 0.45 } else { 0.48 });
                cr.set_line_width(1.6);
                cr.move_to(x + r.max(2.0), y + 1.2);
                cr.line_to(x + sw - r.max(2.0), y + 1.2);
                let _ = cr.stroke();
                let _ = cr.restore();
            }
            MatFx::Wireframe => {
                // Inner architectural inset frame + 4 precision corner L-brackets
                pal.accent.set_rgba(cr, 0.34);
                cr.set_line_width(0.65);
                rounded_rect(cr, x + 3.5, y + 3.5, (sw - 7.0).max(2.0), (sh - 7.0).max(2.0), 0.0);
                let _ = cr.stroke();
                pal.accent.set_rgba(cr, 0.98);
                cr.set_line_width(1.8);
                let tick = 7.0_f64.min(sw * 0.18).min(sh * 0.18);
                cr.move_to(x, y + tick);
                cr.line_to(x, y);
                cr.line_to(x + tick, y);
                cr.move_to(x + sw - tick, y);
                cr.line_to(x + sw, y);
                cr.line_to(x + sw, y + tick);
                cr.move_to(x, y + sh - tick);
                cr.line_to(x, y + sh);
                cr.line_to(x + tick, y + sh);
                cr.move_to(x + sw - tick, y + sh);
                cr.line_to(x + sw, y + sh);
                cr.line_to(x + sw, y + sh - tick);
                let _ = cr.stroke();
            }
            MatFx::Clay => {
                // Sculpted inner highlight rim (top-left) and ceramic cushion shade (bottom-right)
                let _ = cr.save();
                rounded_rect(cr, x, y, sw, sh, r);
                cr.clip();
                pal.window_fg.set_rgba(cr, if is_light_palette { 0.32 } else { 0.24 });
                cr.set_line_width(2.6);
                rounded_rect(cr, x + 1.8, y + 1.8, sw - 2.0, sh - 2.0, (r - 1.5).max(0.0));
                let _ = cr.stroke();
                cr.set_source_rgba(0.0, 0.0, 0.0, if is_light_palette { 0.14 } else { 0.30 });
                cr.set_line_width(2.4);
                rounded_rect(cr, x - 1.2, y - 1.2, sw - 1.5, sh - 1.5, (r - 1.0).max(0.0));
                let _ = cr.stroke();
                let _ = cr.restore();
            }
            MatFx::Phosphor => {
                // Dense horizontal CRT scanlines + luminous top phosphor sweep
                let _ = cr.save();
                rounded_rect(cr, x, y, sw, sh, r);
                cr.clip();
                pal.accent.set_rgba(cr, 0.22);
                cr.set_line_width(0.85);
                let mut gy = y + 3.0;
                while gy < y + sh {
                    cr.move_to(x, gy);
                    cr.line_to(x + sw, gy);
                    gy += 3.2;
                }
                let _ = cr.stroke();
                pal.accent.set_rgba(cr, 0.55);
                cr.rectangle(x, y, sw, 2.2);
                let _ = cr.fill();
                let _ = cr.restore();
            }
            MatFx::None | MatFx::Glow => {}
        }

        border_rgb.set_rgba(cr, border_alpha);
        cr.set_line_width(border_w);
        rounded_rect(cr, x + 0.5, y + 0.5, sw - 1.0, sh - 1.0, r);
        let _ = cr.stroke();
    };

    let draw_search = |cr: &Context, x: f64, y: f64, sw: f64, sh: f64, pill: bool| {
        let r = if pill { sh * 0.5 } else { radius.min(5.0) };
        pal.card_bg.set_rgba(cr, 0.90);
        rounded_rect(cr, x, y, sw, sh, r);
        let _ = cr.fill();
        pal.accent.set_rgba(cr, 0.72);
        cr.set_line_width(0.9);
        rounded_rect(cr, x + 0.4, y + 0.4, sw - 0.8, sh - 0.8, r);
        let _ = cr.stroke();
        // Prompt dot + text bar
        pal.accent.set_rgba(cr, 0.95);
        cr.arc(x + 6.0, y + sh * 0.5, 2.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
        pal.window_fg.set_rgba(cr, 0.65);
        rounded_rect(cr, x + 11.0, y + sh * 0.5 - 1.5, sw * 0.38, 3.0, 1.5);
        let _ = cr.fill();
    };

    match layout_key {
        "auto" => {
            // Adaptive multi-silhouette emblem: Spotlight card + sync orbit + mini tiles
            draw_shell_box(cr, w * 0.17, h * 0.14, w * 0.66, h * 0.72, None);
            draw_search(cr, w * 0.22, h * 0.21, w * 0.56, 12.0, false);
            for i in 0..3 {
                let ry = h * 0.37 + i as f64 * 16.0;
                let sel = i == 0;
                if sel {
                    pal.accent.set_rgba(cr, 0.28);
                } else {
                    pal.card_bg.set_rgba(cr, 0.62);
                }
                rounded_rect(cr, w * 0.22, ry, w * 0.56, 12.0, radius.min(4.0));
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if sel { 0.95 } else { 0.48 });
                rounded_rect(cr, w * 0.24, ry + 3.0, 6.0, 6.0, 2.0);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if sel { 0.90 } else { 0.55 });
                rounded_rect(cr, w * 0.29, ry + 4.5, w * 0.26, 3.0, 1.5);
                let _ = cr.fill();
            }
            // Corner sync ring badge
            pal.accent.set_rgba(cr, 0.92);
            cr.set_line_width(1.8);
            cr.arc(w * 0.77, h * 0.22, 7.0, 0.2, 4.9);
            let _ = cr.stroke();
            cr.arc(w * 0.77, h * 0.22, 2.2, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        "gnome-grid" => {
            // Fullscreen scrim + centered search capsule + 6x3 icon grid
            surf_rgb.set_rgba(cr, (surf_alpha * 0.82).min(0.92));
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
            draw_search(cr, w * 0.26, 11.0, w * 0.48, 12.0, true);
            let cols = 6;
            let rows = 3;
            let gx0 = 26.0;
            let gy0 = 32.0;
            let cw = (w - 52.0 - (cols - 1) as f64 * 8.0) / cols as f64;
            let ch = (h - 46.0 - (rows - 1) as f64 * 8.0) / rows as f64;
            for r in 0..rows {
                for c in 0..cols {
                    let x = gx0 + c as f64 * (cw + 8.0);
                    let y = gy0 + r as f64 * (ch + 8.0);
                    let active = r == 0 && c == 1;
                    if active {
                        pal.accent.set_rgba(cr, 0.30);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.52);
                    }
                    rounded_rect(cr, x, y, cw, ch, radius.min(6.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.95 } else { 0.58 });
                    rounded_rect(cr, x + cw * 0.28, y + 4.0, cw * 0.44, cw * 0.44, 4.0);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, 0.55);
                    rounded_rect(cr, x + 5.0, y + ch - 5.0, cw - 10.0, 2.2, 1.0);
                    let _ = cr.fill();
                }
            }
        }
        "start-tray" => {
            // Bottom-left Kickoff menu with left vertical sidebar + 2-column grid right
            let sx = 12.0;
            let sy = 16.0;
            let sw = w * 0.66;
            let sh = h - 24.0;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            // Sidebar
            let sbw = sw * 0.28;
            pal.card_bg.set_rgba(cr, 0.72);
            rounded_rect(cr, sx + 1.0, sy + 1.0, sbw, sh - 2.0, radius.min(5.0));
            let _ = cr.fill();
            for i in 0..4 {
                let by = sy + 10.0 + i as f64 * 12.0;
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.36);
                } else {
                    pal.window_fg.set_rgba(cr, 0.14);
                }
                rounded_rect(cr, sx + 5.0, by, sbw - 10.0, 8.0, 3.0);
                let _ = cr.fill();
            }
            // Power icons at bottom of sidebar
            pal.accent.set_rgba(cr, 0.85);
            rounded_rect(cr, sx + 6.0, sy + sh - 13.0, sbw - 12.0, 7.0, 2.5);
            let _ = cr.fill();
            // Right pane search + 2x3 tiles
            let rx = sx + sbw + 7.0;
            let rw = sw - sbw - 14.0;
            draw_search(cr, rx, sy + 8.0, rw, 10.0, false);
            let tw = (rw - 6.0) * 0.5;
            for r in 0..3 {
                for c in 0..2 {
                    let tx = rx + c as f64 * (tw + 6.0);
                    let ty = sy + 24.0 + r as f64 * 18.0;
                    if r == 0 && c == 0 {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, tx, ty, tw, 14.0, radius.min(4.0));
                    let _ = cr.fill();
                }
            }
        }
        "android-drawer" => {
            // Bottom sheet anchored at bottom edge, drag handle top, 5x2 icon grid, search at bottom
            let sw = w * 0.76;
            let sh = h * 0.72;
            let sx = (w - sw) * 0.5;
            let sy = h - sh;
            draw_shell_box(cr, sx, sy, sw, sh + 8.0, Some(radius.max(12.0)));
            // Drag handle
            pal.window_fg.set_rgba(cr, 0.45);
            rounded_rect(cr, w * 0.5 - 14.0, sy + 5.0, 28.0, 2.6, 1.3);
            let _ = cr.fill();
            // 5x2 grid
            let cols = 5;
            let gx0 = sx + 12.0;
            let gw = (sw - 24.0 - (cols - 1) as f64 * 6.0) / cols as f64;
            for r in 0..2 {
                for c in 0..cols {
                    let x = gx0 + c as f64 * (gw + 6.0);
                    let y = sy + 13.0 + r as f64 * 24.0;
                    let active = r == 0 && c == 0;
                    if active {
                        pal.accent.set_rgba(cr, 0.30);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.56);
                    }
                    rounded_rect(cr, x, y, gw, 20.0, radius.min(6.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.95 } else { 0.62 });
                    cr.arc(x + gw * 0.5, y + 8.0, 4.2, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }
            // Bottom search bar
            draw_search(cr, sx + 14.0, h - 18.0, sw - 28.0, 11.0, true);
        }
        "split-inspector" => {
            // Wide centered 2-column card: list on left + big inspector pane on right
            let sw = w * 0.80;
            let sh = h * 0.76;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            draw_search(cr, sx + 9.0, sy + 8.0, sw - 18.0, 11.0, false);
            let lw = (sw - 24.0) * 0.56;
            for i in 0..4 {
                let ry = sy + 25.0 + i as f64 * 16.0;
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.30);
                } else {
                    pal.card_bg.set_rgba(cr, 0.54);
                }
                rounded_rect(cr, sx + 9.0, ry, lw, 12.0, radius.min(4.0));
                let _ = cr.fill();
            }
            // Right inspector card
            let ix = sx + 15.0 + lw;
            let iw = sw - 24.0 - lw;
            pal.card_bg.set_rgba(cr, 0.72);
            rounded_rect(cr, ix, sy + 25.0, iw, sh - 34.0, radius.min(6.0));
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.88);
            rounded_rect(cr, ix + iw * 0.5 - 10.0, sy + 32.0, 20.0, 20.0, 5.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.75);
            rounded_rect(cr, ix + 10.0, sy + 57.0, iw - 20.0, 3.5, 1.5);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.42);
            rounded_rect(cr, ix + 14.0, sy + 64.0, iw - 28.0, 2.5, 1.0);
            let _ = cr.fill();
            // CTA button
            pal.accent.set_rgba(cr, 0.90);
            rounded_rect(cr, ix + 8.0, sy + sh - 22.0, iw - 16.0, 9.0, radius.min(4.0));
            let _ = cr.fill();
        }
        "dock-rail" => {
            // Full-height left vertical command rail
            let sw = w * 0.36;
            draw_shell_box(cr, 0.0, 0.0, sw, h, Some(0.0));
            draw_search(cr, 7.0, 10.0, sw - 14.0, 11.0, false);
            for i in 0..6 {
                let ry = 28.0 + i as f64 * 16.0;
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.30);
                } else {
                    pal.card_bg.set_rgba(cr, 0.56);
                }
                rounded_rect(cr, 7.0, ry, sw - 14.0, 12.0, radius.min(4.0));
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if i == 0 { 0.95 } else { 0.50 });
                rounded_rect(cr, 11.0, ry + 3.0, 6.0, 6.0, 2.0);
                let _ = cr.fill();
            }
        }
        "command-bar" => {
            // Sleek full-width top bar strip with horizontal pill results
            let sh = 46.0;
            draw_shell_box(cr, 0.0, 0.0, w, sh, Some(0.0));
            draw_search(cr, 10.0, 7.0, w * 0.52, 12.0, false);
            // Mode pills on right of search
            for i in 0..3 {
                let px = w * 0.65 + i as f64 * 27.0;
                pal.accent.set_rgba(cr, if i == 0 { 0.35 } else { 0.16 });
                rounded_rect(cr, px, 8.0, 23.0, 10.0, 5.0);
                let _ = cr.fill();
            }
            // Horizontal candidate chips
            for i in 0..5 {
                let cx = 10.0 + i as f64 * 49.0;
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.34);
                } else {
                    pal.card_bg.set_rgba(cr, 0.65);
                }
                rounded_rect(cr, cx, 26.0, 44.0, 12.0, 6.0);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if i == 0 { 0.95 } else { 0.55 });
                rounded_rect(cr, cx + 6.0, 30.5, 28.0, 3.0, 1.5);
                let _ = cr.fill();
            }
        }
        "bento-deck" => {
            // Wide centered Bento card with 4 hero frecency pills on top + 2-column Bento grid below
            let sw = w * 0.78;
            let sh = h * 0.80;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            draw_search(cr, sx + 9.0, sy + 7.0, sw - 18.0, 10.0, false);
            // 4 hero frecency cards
            let hw = (sw - 18.0 - 15.0) / 4.0;
            for c in 0..4 {
                let hx = sx + 9.0 + c as f64 * (hw + 5.0);
                pal.accent.set_rgba(cr, if c == 0 { 0.32 } else { 0.16 });
                rounded_rect(cr, hx, sy + 22.0, hw, 15.0, radius.min(5.0));
                let _ = cr.fill();
                pal.accent.set_rgba(cr, 0.92);
                rounded_rect(cr, hx + 4.0, sy + 25.5, 8.0, 8.0, 2.5);
                let _ = cr.fill();
            }
            // 2-column modular Bento grid
            let bw = (sw - 24.0) * 0.5;
            for r in 0..3 {
                for c in 0..2 {
                    let bx = sx + 9.0 + c as f64 * (bw + 6.0);
                    let by = sy + 43.0 + r as f64 * 18.0;
                    if r == 0 && c == 0 {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, bx, by, bw, 14.0, radius.min(5.0));
                    let _ = cr.fill();
                }
            }
        }
        "terminal-deck" => {
            // Centered CLI window: filled titlebar with 3 dots, accent prompt, numbered rows
            let sw = w * 0.80;
            let sh = h * 0.78;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, Some(radius.min(5.0)));
            // Titlebar strip
            pal.window_fg.set_rgba(cr, 0.15);
            rounded_rect(cr, sx + 1.0, sy + 1.0, sw - 2.0, 11.0, radius.min(4.0));
            let _ = cr.fill();
            for i in 0..3 {
                pal.accent.set_rgba(cr, if i == 0 { 0.95 } else { 0.28 });
                cr.arc(sx + 8.0 + i as f64 * 5.5, sy + 6.5, 1.8, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
            pal.window_fg.set_rgba(cr, 0.42);
            rounded_rect(cr, sx + sw * 0.34, sy + 5.2, sw * 0.32, 2.6, 1.3);
            let _ = cr.fill();
            // Prompt line
            pal.accent.set_rgba(cr, 0.95);
            rounded_rect(cr, sx + 9.0, sy + 17.0, 5.0, 5.0, 1.5);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.62);
            rounded_rect(cr, sx + 18.0, sy + 18.0, sw * 0.46, 3.0, 1.5);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.85);
            rounded_rect(cr, sx + 18.0 + sw * 0.48, sy + 17.0, 2.0, 5.0, 0.8);
            let _ = cr.fill();
            // Numbered result rows
            for i in 0..5 {
                let ry = sy + 28.0 + i as f64 * 11.0;
                let sel = i == 0;
                if sel {
                    pal.accent.set_rgba(cr, 0.20);
                    rounded_rect(cr, sx + 7.0, ry, sw - 14.0, 8.5, 2.0);
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, 0.95);
                    rounded_rect(cr, sx + 7.0, ry, 2.0, 8.5, 1.0);
                    let _ = cr.fill();
                }
                pal.accent.set_rgba(cr, if sel { 0.85 } else { 0.42 });
                rounded_rect(cr, sx + 13.0, ry + 2.7, 6.0, 2.6, 1.0);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if sel { 0.88 } else { 0.48 });
                rounded_rect(cr, sx + 24.0, ry + 2.8, sw * (0.34 + (i % 2) as f64 * 0.12), 2.8, 1.2);
                let _ = cr.fill();
            }
            // Scrollbar + status hint
            pal.accent.set_rgba(cr, 0.55);
            rounded_rect(cr, sx + sw - 6.0, sy + 28.0, 2.0, 26.0, 1.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.32);
            rounded_rect(cr, sx + 9.0, sy + sh - 8.0, sw * 0.28, 2.2, 1.0);
            let _ = cr.fill();
        }
        "corner-pad" => {
            // Compact top-right quick pad with search and 2x2 icon grid
            let sw = w * 0.58;
            let sh = h * 0.68;
            let sx = w - sw - 8.0;
            let sy = 8.0;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            draw_search(cr, sx + 7.0, sy + 7.0, sw - 14.0, 10.0, true);
            // Mini mode pills
            pal.accent.set_rgba(cr, 0.42);
            rounded_rect(cr, sx + 8.0, sy + 21.0, 17.0, 4.5, 2.2);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.16);
            rounded_rect(cr, sx + 28.0, sy + 21.0, 14.0, 4.5, 2.2);
            let _ = cr.fill();
            // 2x2 compact tiles
            let gap = 6.0;
            let tw = (sw - 14.0 - gap) * 0.5;
            for r in 0..2 {
                for c in 0..2 {
                    let tx = sx + 7.0 + c as f64 * (tw + gap);
                    let ty = sy + 30.0 + r as f64 * 21.0;
                    let active = r == 0 && c == 0;
                    if active {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, tx, ty, tw, 18.0, radius.min(5.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.95 } else { 0.56 });
                    rounded_rect(cr, tx + tw * 0.5 - 4.0, ty + 3.5, 8.0, 8.0, 2.5);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, if active { 0.85 } else { 0.50 });
                    rounded_rect(cr, tx + 5.0, ty + 13.5, tw - 10.0, 2.2, 1.0);
                    let _ = cr.fill();
                }
            }
            // Tiny footer bar
            pal.window_fg.set_rgba(cr, 0.26);
            rounded_rect(cr, sx + 8.0, sy + sh - 8.0, sw * 0.34, 2.2, 1.0);
            let _ = cr.fill();
        }
        "right-sheet" => {
            // Full-height right edge control sheet with brand, search, pills and list
            let sw = w * 0.31;
            let sx = w - sw;
            draw_shell_box(cr, sx, 0.0, sw, h, Some(0.0));
            pal.accent.set_rgba(cr, 0.90);
            rounded_rect(cr, sx + 8.0, 8.0, sw * 0.48, 4.0, 1.5);
            let _ = cr.fill();
            draw_search(cr, sx + 7.0, 18.0, sw - 14.0, 10.0, false);
            for i in 0..3 {
                pal.accent.set_rgba(cr, if i == 0 { 0.40 } else { 0.14 });
                rounded_rect(cr, sx + 8.0 + i as f64 * 19.0, 33.0, 15.0, 5.0, 2.5);
                let _ = cr.fill();
            }
            for i in 0..6 {
                let ry = 44.0 + i as f64 * 11.5;
                let sel = i == 0;
                if sel {
                    pal.accent.set_rgba(cr, 0.28);
                } else {
                    pal.card_bg.set_rgba(cr, 0.54);
                }
                rounded_rect(cr, sx + 7.0, ry, sw - 14.0, 9.0, radius.min(4.0));
                let _ = cr.fill();
                if sel {
                    pal.accent.set_rgba(cr, 0.95);
                    rounded_rect(cr, sx + 7.0, ry, 2.0, 9.0, 1.0);
                    let _ = cr.fill();
                }
                pal.accent.set_rgba(cr, if sel { 0.92 } else { 0.50 });
                rounded_rect(cr, sx + 12.0, ry + 2.7, 4.0, 3.6, 1.2);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if sel { 0.85 } else { 0.48 });
                rounded_rect(cr, sx + 19.0, ry + 3.1, sw * 0.44, 2.6, 1.1);
                let _ = cr.fill();
            }
            pal.accent.set_rgba(cr, 0.85);
            rounded_rect(cr, sx + 8.0, h - 14.0, sw - 16.0, 7.0, 3.5);
            let _ = cr.fill();
        }
        "halo-search" => {
            // Fullscreen veil, luminous halo ring, oversized centered search pill + floating rows
            surf_rgb.set_rgba(cr, (surf_alpha * 0.46).min(0.55));
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
            // Halo ring behind the search
            pal.accent.set_rgba(cr, 0.34);
            cr.set_line_width(2.4);
            cr.arc(w * 0.5, 40.0, 27.0, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.18);
            cr.set_line_width(1.2);
            cr.arc(w * 0.5, 40.0, 34.0, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            // Oversized search pill
            pal.window_bg.set_rgba(cr, 0.92);
            rounded_rect(cr, w * 0.15, 28.0, w * 0.70, 20.0, 10.0);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.95);
            cr.set_line_width(1.6);
            rounded_rect(cr, w * 0.15 + 0.8, 28.8, w * 0.70 - 1.6, 18.4, 9.2);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.95);
            cr.arc(w * 0.15 + 13.0, 38.0, 3.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.68);
            rounded_rect(cr, w * 0.15 + 21.0, 36.4, w * 0.30, 3.4, 1.7);
            let _ = cr.fill();
            // Floating pill rows
            for i in 0..4 {
                let ry = 60.0 + i as f64 * 13.5;
                let sel = i == 0;
                let rx = w * 0.24;
                let rw = w * 0.52;
                if sel {
                    pal.accent.set_rgba(cr, 0.34);
                } else {
                    pal.card_bg.set_rgba(cr, 0.74);
                }
                rounded_rect(cr, rx, ry, rw, 10.0, 5.0);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if sel { 0.95 } else { 0.55 });
                cr.arc(rx + 10.0, ry + 5.0, 2.6, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if sel { 0.88 } else { 0.52 });
                rounded_rect(cr, rx + 18.0, ry + 3.8, rw * 0.42, 2.6, 1.3);
                let _ = cr.fill();
            }
            pal.window_fg.set_rgba(cr, 0.30);
            rounded_rect(cr, w * 0.5 - 28.0, h - 11.0, 56.0, 2.2, 1.0);
            let _ = cr.fill();
        }
        "stage-hero" => {
            // Wide card: search, full-width hero preview panel, 2-column rich grid below
            let sw = w * 0.86;
            let sh = h * 0.86;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            draw_search(cr, sx + 8.0, sy + 7.0, sw - 16.0, 9.0, false);
            // Hero preview panel
            let hx = sx + 8.0;
            let hy = sy + 21.0;
            let hw = sw - 16.0;
            pal.accent.set_rgba(cr, 0.20);
            rounded_rect(cr, hx, hy, hw, 32.0, radius.min(6.0));
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.62);
            cr.set_line_width(1.0);
            rounded_rect(cr, hx + 0.5, hy + 0.5, hw - 1.0, 31.0, radius.min(6.0));
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.90);
            rounded_rect(cr, hx + 7.0, hy + 6.0, 20.0, 20.0, 5.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.88);
            rounded_rect(cr, hx + 33.0, hy + 8.0, hw * 0.42, 4.0, 1.8);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.55);
            rounded_rect(cr, hx + 33.0, hy + 15.0, hw * 0.30, 3.0, 1.4);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.72);
            rounded_rect(cr, hx + 33.0, hy + 21.0, hw * 0.20, 3.0, 1.4);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.92);
            rounded_rect(cr, hx + hw - 36.0, hy + 11.0, 28.0, 10.0, 5.0);
            let _ = cr.fill();
            // 2-column rich result cards
            let gap = 6.0;
            let cw = (sw - 16.0 - gap) * 0.5;
            for r in 0..2 {
                for c in 0..2 {
                    let cx = sx + 8.0 + c as f64 * (cw + gap);
                    let cy = sy + 58.0 + r as f64 * 20.0;
                    let active = r == 0 && c == 0;
                    if active {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, cx, cy, cw, 16.0, radius.min(5.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.95 } else { 0.56 });
                    rounded_rect(cr, cx + 4.0, cy + 4.0, 8.0, 8.0, 2.2);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, if active { 0.88 } else { 0.50 });
                    rounded_rect(cr, cx + 16.0, cy + 4.5, cw * 0.50, 2.8, 1.2);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, 0.34);
                    rounded_rect(cr, cx + 16.0, cy + 9.5, cw * 0.34, 2.2, 1.0);
                    let _ = cr.fill();
                }
            }
        }
        "category-hub" => {
            // Wide centered catalog shell: left vertical category rail + right search + 4x2 app grid
            let sw = w * 0.88;
            let sh = h * 0.86;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            let rail_w = sw * 0.24;
            pal.card_bg.set_rgba(cr, 0.72);
            rounded_rect(cr, sx + 1.0, sy + 1.0, rail_w, sh - 2.0, radius.min(6.0));
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.45);
            cr.set_line_width(1.0);
            cr.move_to(sx + rail_w + 1.0, sy + 4.0);
            cr.line_to(sx + rail_w + 1.0, sy + sh - 4.0);
            let _ = cr.stroke();
            for i in 0..7 {
                let ty = sy + 7.0 + i as f64 * 14.0;
                let active = i == 0;
                if active {
                    pal.accent.set_rgba(cr, 0.36);
                    rounded_rect(cr, sx + 5.0, ty, rail_w - 9.0, 10.5, radius.min(4.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, 0.96);
                    rounded_rect(cr, sx + 5.0, ty, 2.5, 10.5, 1.2);
                    let _ = cr.fill();
                } else {
                    pal.window_fg.set_rgba(cr, 0.12);
                    rounded_rect(cr, sx + 5.0, ty, rail_w - 9.0, 10.5, radius.min(4.0));
                    let _ = cr.fill();
                }
                pal.accent.set_rgba(cr, if active { 0.96 } else { 0.52 });
                cr.new_path();
                cr.arc(sx + 12.0, ty + 5.2, 2.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if active { 0.90 } else { 0.52 });
                rounded_rect(cr, sx + 17.0, ty + 4.0, rail_w - 26.0, 2.5, 1.2);
                let _ = cr.fill();
            }
            let rx = sx + rail_w + 8.0;
            let rw = sw - rail_w - 15.0;
            draw_search(cr, rx, sy + 8.0, rw, 10.0, true);
            let cols = 4;
            let gap = 5.0;
            let tw = (rw - (cols - 1) as f64 * gap) / cols as f64;
            let th = 36.0;
            for r in 0..2 {
                for c in 0..cols {
                    let tx = rx + c as f64 * (tw + gap);
                    let ty = sy + 24.0 + r as f64 * (th + 6.0);
                    let active = r == 0 && c == 0;
                    if active {
                        pal.accent.set_rgba(cr, 0.30);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, tx, ty, tw, th, radius.min(6.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.96 } else { 0.58 });
                    rounded_rect(cr, tx + tw * 0.5 - 7.0, ty + 6.0, 14.0, 14.0, 4.0);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, if active { 0.90 } else { 0.55 });
                    rounded_rect(cr, tx + 5.0, ty + th - 9.0, tw - 10.0, 2.6, 1.2);
                    let _ = cr.fill();
                }
            }
        }
        "dual-shelf" => {
            // Bottom-center 3-tier shelf: search + 5 pinned cards + 2x2 grid + bottom user/power bar
            let sw = w * 0.78;
            let sh = h * 0.80;
            let sx = (w - sw) * 0.5;
            let sy = h - sh - 4.0;
            draw_shell_box(cr, sx, sy, sw, sh, Some(radius.max(8.0)));
            draw_search(cr, sx + 10.0, sy + 6.0, sw - 20.0, 9.5, true);
            let cols = 5;
            let gap = 5.0;
            let pw = (sw - 20.0 - (cols - 1) as f64 * gap) / cols as f64;
            for c in 0..cols {
                let px = sx + 10.0 + c as f64 * (pw + gap);
                let py = sy + 20.0;
                if c == 0 {
                    pal.accent.set_rgba(cr, 0.32);
                } else {
                    pal.card_bg.set_rgba(cr, 0.62);
                }
                rounded_rect(cr, px, py, pw, 22.0, radius.min(5.0));
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if c == 0 { 0.96 } else { 0.62 });
                cr.new_path();
                cr.arc(px + pw * 0.5, py + 8.0, 4.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, 0.58);
                rounded_rect(cr, px + 5.0, py + 15.5, pw - 10.0, 2.4, 1.1);
                let _ = cr.fill();
            }
            pal.accent.set_rgba(cr, 0.35);
            cr.set_line_width(0.8);
            cr.move_to(sx + 10.0, sy + 46.5);
            cr.line_to(sx + sw - 10.0, sy + 46.5);
            let _ = cr.stroke();
            let gw = (sw - 26.0) * 0.5;
            for r in 0..2 {
                for c in 0..2 {
                    let gx = sx + 10.0 + c as f64 * (gw + 6.0);
                    let gy = sy + 51.0 + r as f64 * 16.0;
                    if r == 0 && c == 0 {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.56);
                    }
                    rounded_rect(cr, gx, gy, gw, 12.5, radius.min(4.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, 0.78);
                    rounded_rect(cr, gx + 4.0, gy + 3.0, 6.5, 6.5, 2.0);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, 0.68);
                    rounded_rect(cr, gx + 14.0, gy + 4.8, gw * 0.52, 2.6, 1.2);
                    let _ = cr.fill();
                }
            }
            pal.card_bg.set_rgba(cr, 0.84);
            rounded_rect(cr, sx + 1.0, sy + sh - 16.0, sw - 2.0, 15.0, radius.min(6.0));
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.92);
            cr.new_path();
            cr.arc(sx + 14.0, sy + sh - 8.5, 4.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.72);
            rounded_rect(cr, sx + 22.0, sy + sh - 10.0, 34.0, 3.0, 1.5);
            let _ = cr.fill();
            for i in 0..3 {
                pal.accent.set_rgba(cr, if i == 2 { 0.94 } else { 0.45 });
                cr.new_path();
                cr.arc(
                    sx + sw - 12.0 - i as f64 * 10.5,
                    sy + sh - 8.5,
                    3.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                let _ = cr.fill();
            }
        }
        "dynamic-island" => {
            // Top-center morphing notch pill expanding into a floating 5x2 horizontal icon ribbon
            let pill_w = w * 0.52;
            let pill_x = (w - pill_w) * 0.5;
            draw_shell_box(cr, pill_x, 6.0, pill_w, 16.0, Some(8.0));
            pal.accent.set_rgba(cr, 0.98);
            cr.new_path();
            cr.arc(pill_x + 10.0, 14.0, 3.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.72);
            rounded_rect(cr, pill_x + 18.0, 12.2, pill_w * 0.46, 3.5, 1.7);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.40);
            rounded_rect(cr, pill_x + pill_w - 26.0, 10.0, 18.0, 8.0, 4.0);
            let _ = cr.fill();
            let sw = w * 0.80;
            let sh = h * 0.50;
            let sx = (w - sw) * 0.5;
            let sy = 26.0;
            draw_shell_box(cr, sx, sy, sw, sh, Some(radius.max(12.0)));
            let cols = 5;
            let gap = 6.0;
            let cw = (sw - 18.0 - (cols - 1) as f64 * gap) / cols as f64;
            for r in 0..2 {
                for c in 0..cols {
                    let cx = sx + 9.0 + c as f64 * (cw + gap);
                    let cy = sy + 8.0 + r as f64 * 27.0;
                    let active = r == 0 && c == 2;
                    if active {
                        pal.accent.set_rgba(cr, 0.34);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.60);
                    }
                    rounded_rect(cr, cx, cy, cw, 22.0, radius.min(6.0));
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.98 } else { 0.60 });
                    rounded_rect(cr, cx + cw * 0.5 - 5.0, cy + 3.5, 10.0, 10.0, 3.0);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, if active { 0.90 } else { 0.54 });
                    rounded_rect(cr, cx + 5.0, cy + 16.5, cw - 10.0, 2.2, 1.0);
                    let _ = cr.fill();
                }
            }
        }
        "arcade-strip" => {
            // Full-width vertically centered console cinema band: hero spotlight + 5 tall poster cards
            let sy = h * 0.12;
            let sh = h * 0.76;
            draw_shell_box(cr, 0.0, sy, w, sh, Some(0.0));
            pal.accent.set_rgba(cr, 0.90);
            cr.rectangle(0.0, sy, w, 2.0);
            cr.rectangle(0.0, sy + sh - 2.0, w, 2.0);
            let _ = cr.fill();
            let hx = 10.0;
            let hy = sy + 6.0;
            let hw = w - 20.0;
            pal.accent.set_rgba(cr, 0.22);
            rounded_rect(cr, hx, hy, hw, 24.0, radius.min(5.0));
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.94);
            rounded_rect(cr, hx + 6.0, hy + 4.0, 16.0, 16.0, 4.0);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.90);
            rounded_rect(cr, hx + 28.0, hy + 6.5, hw * 0.36, 4.0, 1.8);
            let _ = cr.fill();
            pal.window_fg.set_rgba(cr, 0.52);
            rounded_rect(cr, hx + 28.0, hy + 14.0, hw * 0.26, 2.6, 1.2);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.94);
            rounded_rect(cr, hx + hw - 36.0, hy + 7.0, 28.0, 10.0, 5.0);
            let _ = cr.fill();
            let cols = 5;
            let gap = 7.0;
            let pw = (w - 20.0 - (cols - 1) as f64 * gap) / cols as f64;
            let py = sy + 35.0;
            let ph = sh - 43.0;
            for c in 0..cols {
                let px = 10.0 + c as f64 * (pw + gap);
                let active = c == 0;
                if active {
                    pal.accent.set_rgba(cr, 0.32);
                } else {
                    pal.card_bg.set_rgba(cr, 0.62);
                }
                rounded_rect(cr, px, py, pw, ph, radius.min(6.0));
                let _ = cr.fill();
                if active {
                    pal.accent.set_rgba(cr, 0.96);
                    cr.set_line_width(1.4);
                    rounded_rect(cr, px + 0.7, py + 0.7, pw - 1.4, ph - 1.4, radius.min(6.0));
                    let _ = cr.stroke();
                }
                pal.accent.set_rgba(cr, if active { 0.98 } else { 0.58 });
                rounded_rect(cr, px + pw * 0.5 - 8.5, py + 8.0, 17.0, 17.0, 4.5);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if active { 0.92 } else { 0.55 });
                rounded_rect(cr, px + 6.0, py + ph - 13.0, pw - 12.0, 3.0, 1.4);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if active { 0.85 } else { 0.30 });
                rounded_rect(cr, px + 10.0, py + ph - 7.0, pw - 20.0, 2.2, 1.0);
                let _ = cr.fill();
            }
        }
        "radial-orbit" => {
            // Fullscreen veil + concentric Cairo orbital rings & 8 reticle spokes + 4x2 circular medallions
            surf_rgb.set_rgba(cr, (surf_alpha * 0.54).min(0.66));
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
            let cx = w * 0.5;
            let cy = h * 0.54;
            for &(rad, alpha, lw) in &[(56.0, 0.24, 1.2), (41.0, 0.42, 1.4), (24.0, 0.60, 1.2)] {
                pal.accent.set_rgba(cr, alpha);
                cr.set_line_width(lw);
                cr.new_path();
                cr.arc(cx, cy, rad, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            }
            pal.accent.set_rgba(cr, 0.30);
            cr.set_line_width(0.85);
            for s in 0..8 {
                let ang = s as f64 * std::f64::consts::FRAC_PI_4;
                cr.move_to(cx + ang.cos() * 24.0, cy + ang.sin() * 24.0);
                cr.line_to(cx + ang.cos() * 62.0, cy + ang.sin() * 62.0);
            }
            let _ = cr.stroke();
            draw_search(cr, w * 0.24, 9.0, w * 0.52, 13.0, true);
            let cols = 4;
            let dx = 46.0;
            let x0 = cx - dx * 1.5;
            for r in 0..2 {
                for c in 0..cols {
                    let mx = x0 + c as f64 * dx;
                    let my = 46.0 + r as f64 * 46.0;
                    let active = r == 0 && c == 1;
                    if active {
                        pal.accent.set_rgba(cr, 0.32);
                        cr.new_path();
                        cr.arc(mx, my, 16.5, 0.0, std::f64::consts::TAU);
                        let _ = cr.fill();
                    }
                    surf_rgb.set_rgba(cr, surf_alpha.max(0.84));
                    cr.new_path();
                    cr.arc(mx, my, 13.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.98 } else { 0.55 });
                    cr.set_line_width(if active { 1.8 } else { 1.0 });
                    cr.new_path();
                    cr.arc(mx, my, 13.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                    pal.accent.set_rgba(cr, if active { 0.98 } else { 0.65 });
                    cr.new_path();
                    cr.arc(mx, my, 5.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, 0.62);
                    rounded_rect(cr, mx - 11.0, my + 16.0, 22.0, 2.4, 1.2);
                    let _ = cr.fill();
                }
            }
        }
        "tactical-hud" => {
            // Sharp military HUD panel: live telemetry bar [LOAD / RAM / CLOCK] + 2x3 numbered tactical cards
            let sw = w * 0.84;
            let sh = h * 0.84;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, Some(radius.min(2.0)));
            pal.accent.set_rgba(cr, 0.96);
            cr.set_line_width(2.0);
            let bt = 10.0;
            let ox = sx - 4.0;
            let oy = sy - 4.0;
            let ow = sw + 8.0;
            let oh = sh + 8.0;
            cr.move_to(ox, oy + bt);
            cr.line_to(ox, oy);
            cr.line_to(ox + bt, oy);
            cr.move_to(ox + ow - bt, oy);
            cr.line_to(ox + ow, oy);
            cr.line_to(ox + ow, oy + bt);
            cr.move_to(ox, oy + oh - bt);
            cr.line_to(ox, oy + oh);
            cr.line_to(ox + bt, oy + oh);
            cr.move_to(ox + ow - bt, oy + oh);
            cr.line_to(ox + ow, oy + oh);
            cr.line_to(ox + ow, oy + oh - bt);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.18);
            cr.rectangle(sx + 1.0, sy + 1.0, sw - 2.0, 15.0);
            let _ = cr.fill();
            let chip_w = (sw - 28.0) / 3.0;
            for i in 0..3 {
                let cx = sx + 8.0 + i as f64 * (chip_w + 6.0);
                pal.card_bg.set_rgba(cr, 0.82);
                rounded_rect(cr, cx, sy + 3.5, chip_w, 10.0, 2.0);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, 0.95);
                rounded_rect(cr, cx + 3.0, sy + 6.5, chip_w * (0.45 + i as f64 * 0.14), 3.6, 1.0);
                let _ = cr.fill();
            }
            draw_search(cr, sx + 8.0, sy + 20.0, sw - 16.0, 10.0, false);
            let gap = 6.0;
            let cw = (sw - 16.0 - gap) * 0.5;
            for r in 0..3 {
                for c in 0..2 {
                    let cx = sx + 8.0 + c as f64 * (cw + gap);
                    let cy = sy + 35.0 + r as f64 * 23.0;
                    let active = r == 0 && c == 0;
                    if active {
                        pal.accent.set_rgba(cr, 0.28);
                    } else {
                        pal.card_bg.set_rgba(cr, 0.58);
                    }
                    rounded_rect(cr, cx, cy, cw, 19.0, 2.0);
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.98 } else { 0.45 });
                    cr.rectangle(cx, cy, 3.0, 19.0);
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.95 } else { 0.55 });
                    rounded_rect(cr, cx + 6.0, cy + 5.5, 9.0, 8.0, 1.5);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, if active { 0.92 } else { 0.56 });
                    rounded_rect(cr, cx + 19.0, cy + 5.5, cw * 0.44, 3.2, 1.2);
                    let _ = cr.fill();
                    pal.window_fg.set_rgba(cr, 0.36);
                    rounded_rect(cr, cx + 19.0, cy + 11.5, cw * 0.30, 2.2, 1.0);
                    let _ = cr.fill();
                    pal.accent.set_rgba(cr, if active { 0.55 } else { 0.22 });
                    rounded_rect(cr, cx + cw - 20.0, cy + 6.0, 15.0, 7.0, 2.0);
                    let _ = cr.fill();
                }
            }
        }
        "bottom-strip" => {
            // Full-width bottom-anchored horizontal strip: candidate chips on top, search + modes on bottom
            let sh = 48.0;
            let sy = h - sh;
            draw_shell_box(cr, 0.0, sy, w, sh, Some(0.0));
            pal.accent.set_rgba(cr, 0.92);
            cr.rectangle(0.0, sy, w, 2.0);
            let _ = cr.fill();
            for i in 0..5 {
                let cx = 10.0 + i as f64 * 49.0;
                let active = i == 0;
                if active {
                    pal.accent.set_rgba(cr, 0.36);
                } else {
                    pal.card_bg.set_rgba(cr, 0.68);
                }
                rounded_rect(cr, cx, sy + 7.0, 44.0, 14.0, 7.0);
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if active { 0.98 } else { 0.58 });
                cr.new_path();
                cr.arc(cx + 8.0, sy + 14.0, 2.8, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if active { 0.95 } else { 0.58 });
                rounded_rect(cr, cx + 14.0, sy + 12.4, 24.0, 3.0, 1.5);
                let _ = cr.fill();
            }
            draw_search(cr, 10.0, sy + 27.0, w * 0.54, 13.0, true);
            for i in 0..3 {
                let px = w * 0.67 + i as f64 * 26.5;
                pal.accent.set_rgba(cr, if i == 0 { 0.42 } else { 0.16 });
                rounded_rect(cr, px, sy + 28.5, 22.0, 10.0, 5.0);
                let _ = cr.fill();
            }
        }
        _ => {
            // "spotlight": crisp centered list card
            let sw = w * 0.62;
            let sh = h * 0.74;
            let sx = (w - sw) * 0.5;
            let sy = (h - sh) * 0.5;
            draw_shell_box(cr, sx, sy, sw, sh, None);
            draw_search(cr, sx + 10.0, sy + 9.0, sw - 20.0, 11.0, false);
            // 4 rows
            for i in 0..4 {
                let ry = sy + 26.0 + i as f64 * 15.0;
                let sel = i == 0;
                if sel {
                    pal.accent.set_rgba(cr, 0.30);
                } else {
                    pal.card_bg.set_rgba(cr, 0.56);
                }
                rounded_rect(cr, sx + 10.0, ry, sw - 20.0, 11.5, radius.min(4.0));
                let _ = cr.fill();
                pal.accent.set_rgba(cr, if sel { 0.96 } else { 0.52 });
                rounded_rect(cr, sx + 14.0, ry + 2.7, 6.0, 6.0, 2.0);
                let _ = cr.fill();
                pal.window_fg.set_rgba(cr, if sel { 0.92 } else { 0.55 });
                rounded_rect(cr, sx + 24.0, ry + 4.2, sw * 0.36, 3.0, 1.5);
                let _ = cr.fill();
            }
        }
    }
}

/// Live Cairo vector miniature preview for Soberano Steam's 4 structural layouts
/// morphed dynamically by any of the 8 100%-Matugen materials (dark & light adaptive).
pub fn draw_steam_preview(
    cr: &Context,
    w: f64,
    h: f64,
    layout_slug: &str,
    mat_slug: &str,
    pal: PreviewPalette,
) {
    let is_light = pal.window_bg.luminance() > 0.45;
    let mat = soberano_theme_style::SteamMaterial::from_slug(mat_slug)
        .unwrap_or(soberano_theme_style::SteamMaterial::Auto);

    let (bg, surf, radius, border_alpha) = match mat {
        soberano_theme_style::SteamMaterial::DeckOled => {
            if is_light {
                (pal.window_bg, pal.card_bg, 6.0, 0.28)
            } else {
                (Rgb::new(0.02, 0.03, 0.045), Rgb::new(0.06, 0.08, 0.11), 6.0, 0.42)
            }
        }
        soberano_theme_style::SteamMaterial::PrismGlass => {
            (pal.window_bg.mix(pal.accent, 0.08), pal.card_bg.mix(pal.accent, 0.10), 9.0, 0.62)
        }
        soberano_theme_style::SteamMaterial::CyberHud => (pal.window_bg, pal.card_bg, 1.5, 0.80),
        soberano_theme_style::SteamMaterial::CarbonForge => {
            (pal.window_bg.mix(pal.window_fg, 0.03), pal.card_bg, 3.0, 0.48)
        }
        soberano_theme_style::SteamMaterial::EditorialPaper => (pal.window_bg, pal.card_bg, 0.0, 0.35),
        soberano_theme_style::SteamMaterial::PhosphorCrt => {
            (pal.window_bg.mix(pal.accent, 0.05), pal.card_bg, 2.0, 0.65)
        }
        soberano_theme_style::SteamMaterial::MatteStudio => (pal.window_bg, pal.card_bg, 6.0, 0.16),
        soberano_theme_style::SteamMaterial::Auto => (pal.window_bg, pal.card_bg, 6.0, 0.36),
    };

    bg.set_rgba(cr, 1.0);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    match mat {
        soberano_theme_style::SteamMaterial::CyberHud => {
            pal.accent.set_rgba(cr, 0.09);
            cr.set_line_width(0.8);
            let mut gx = 0.0;
            while gx < w {
                cr.move_to(gx, 0.0);
                cr.line_to(gx, h);
                gx += 22.0;
            }
            let mut gy = 0.0;
            while gy < h {
                cr.move_to(0.0, gy);
                cr.line_to(w, gy);
                gy += 22.0;
            }
            let _ = cr.stroke();
        }
        soberano_theme_style::SteamMaterial::CarbonForge => {
            pal.window_fg.set_rgba(cr, 0.07);
            cr.set_line_width(1.2);
            let mut d = -h;
            while d < w + h {
                cr.move_to(d, 0.0);
                cr.line_to(d + h, h);
                d += 9.0;
            }
            let _ = cr.stroke();
        }
        soberano_theme_style::SteamMaterial::EditorialPaper => {
            pal.accent.set_rgba(cr, 0.10);
            cr.move_to(0.0, 0.0);
            cr.line_to(w * 0.44, 0.0);
            cr.line_to(w * 0.24, h);
            cr.line_to(0.0, h);
            cr.close_path();
            let _ = cr.fill();
        }
        soberano_theme_style::SteamMaterial::PhosphorCrt => {
            pal.accent.set_rgba(cr, 0.11);
            cr.set_line_width(1.0);
            let mut y = 1.5;
            while y < h {
                cr.move_to(0.0, y);
                cr.line_to(w, y);
                y += 4.0;
            }
            let _ = cr.stroke();
        }
        soberano_theme_style::SteamMaterial::PrismGlass => {
            pal.accent.set_rgba(cr, 0.13);
            cr.move_to(w * 0.55, 0.0);
            cr.line_to(w, 0.0);
            cr.line_to(w, h * 0.55);
            cr.close_path();
            let _ = cr.fill();
        }
        _ => {}
    }

    let pad = 6.0;
    let sx = pad;
    let sy = pad;
    let sw = w - pad * 2.0;
    let sh = h - pad * 2.0;
    rounded_rect(cr, sx, sy, sw, sh, radius);
    surf.set_rgba(cr, 0.88);
    let _ = cr.fill_preserve();
    pal.accent.set_rgba(cr, border_alpha);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    let tb_h = 15.0;
    rounded_rect(cr, sx + 1.0, sy + 1.0, sw - 2.0, tb_h, (radius - 1.0).max(0.0));
    pal.card_bg.mix(pal.window_bg, 0.25).set_rgba(cr, 0.94);
    let _ = cr.fill();
    cr.new_path();
    pal.accent.set_rgba(cr, 0.95);
    cr.arc(sx + 9.0, sy + 8.5, 3.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();
    rounded_rect(cr, sx + 17.0, sy + 4.5, 28.0, 8.0, (radius * 0.6).max(1.0));
    pal.accent.set_rgba(cr, 0.90);
    let _ = cr.fill();
    for i in 0..3 {
        rounded_rect(cr, sx + 49.0 + i as f64 * 22.0, sy + 5.0, 18.0, 7.0, (radius * 0.5).max(1.0));
        pal.window_fg.set_rgba(cr, 0.20);
        let _ = cr.fill();
    }
    rounded_rect(cr, sx + sw - 34.0, sy + 4.5, 28.0, 8.0, 4.0);
    pal.accent.set_rgba(cr, 0.28);
    let _ = cr.fill();

    let body_y = sy + tb_h + 4.0;
    let body_h = sh - tb_h - 8.0;

    match layout_slug {
        "showcase" => {
            rounded_rect(cr, sx + 6.0, body_y, sw - 12.0, 11.0, (radius * 0.5).max(1.0));
            pal.window_bg.set_rgba(cr, 0.72);
            let _ = cr.fill();
            let card_y = body_y + 16.0;
            let card_h = body_h - 18.0;
            let gap = 7.0;
            let cw = (sw - 12.0 - gap * 2.0) / 3.0;
            for i in 0..3 {
                let cx = sx + 6.0 + i as f64 * (cw + gap);
                rounded_rect(cr, cx, card_y, cw, card_h, radius.min(6.0));
                pal.card_bg.mix(pal.accent, if i == 0 { 0.30 } else { 0.12 }).set_rgba(cr, 0.92);
                let _ = cr.fill_preserve();
                pal.accent.set_rgba(cr, if i == 0 { 0.90 } else { 0.28 });
                cr.set_line_width(if i == 0 { 1.4 } else { 0.8 });
                let _ = cr.stroke();
                rounded_rect(cr, cx + 4.0, card_y + card_h - 10.0, cw * 0.65, 4.0, 1.0);
                pal.window_fg.set_rgba(cr, 0.72);
                let _ = cr.fill();
            }
        }
        "shelf" => {
            rounded_rect(cr, sx + 6.0, body_y, sw * 0.52, 9.0, (radius * 0.5).max(1.0));
            pal.window_bg.set_rgba(cr, 0.72);
            let _ = cr.fill();
            let card_y = body_y + 13.0;
            let card_h = body_h - 15.0;
            let gap = 5.0;
            let cw = (sw - 12.0 - gap * 3.0) / 4.0;
            for i in 0..4 {
                let cx = sx + 6.0 + i as f64 * (cw + gap);
                rounded_rect(cr, cx, card_y, cw, card_h, radius.min(4.0));
                pal.card_bg.mix(pal.accent, 0.14 + (i % 2) as f64 * 0.10).set_rgba(cr, 0.92);
                let _ = cr.fill_preserve();
                pal.window_fg.set_rgba(cr, 0.22);
                cr.set_line_width(0.8);
                let _ = cr.stroke();
            }
        }
        "compact" => {
            let sb_w = sw * 0.24;
            rounded_rect(cr, sx + 4.0, body_y, sb_w, body_h, (radius * 0.5).max(0.0));
            pal.window_bg.set_rgba(cr, 0.58);
            let _ = cr.fill();
            for i in 0..7 {
                let ry = body_y + 4.0 + i as f64 * 12.0;
                if ry + 8.0 > body_y + body_h {
                    break;
                }
                rounded_rect(cr, sx + 7.0, ry, sb_w - 6.0, 8.5, 1.5);
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.45);
                } else {
                    pal.window_fg.set_rgba(cr, 0.14);
                }
                let _ = cr.fill();
            }
            let rx = sx + sb_w + 9.0;
            let rw = sw - sb_w - 13.0;
            rounded_rect(cr, rx, body_y, rw, body_h * 0.44, radius.min(4.0));
            pal.accent.mix(pal.card_bg, 0.62).set_rgba(cr, 0.90);
            let _ = cr.fill();
            let ly = body_y + body_h * 0.48;
            let lh = body_h * 0.50;
            rounded_rect(cr, rx, ly, rw * 0.48, lh, radius.min(4.0));
            pal.window_bg.set_rgba(cr, 0.64);
            let _ = cr.fill();
            rounded_rect(cr, rx + rw * 0.52, ly, rw * 0.48, lh, radius.min(4.0));
            pal.window_bg.set_rgba(cr, 0.64);
            let _ = cr.fill();
        }
        _ => {
            let sb_w = sw * 0.28;
            rounded_rect(cr, sx + 4.0, body_y, sb_w, body_h, (radius * 0.5).max(0.0));
            pal.window_bg.set_rgba(cr, 0.54);
            let _ = cr.fill();
            for i in 0..4 {
                let ry = body_y + 5.0 + i as f64 * 19.0;
                if ry + 14.0 > body_y + body_h {
                    break;
                }
                rounded_rect(cr, sx + 7.0, ry, sb_w - 6.0, 14.0, radius.min(4.0));
                if i == 0 {
                    pal.accent.set_rgba(cr, 0.34);
                } else {
                    pal.card_bg.set_rgba(cr, 0.72);
                }
                let _ = cr.fill();
            }
            let rx = sx + sb_w + 10.0;
            let rw = sw - sb_w - 15.0;
            rounded_rect(cr, rx, body_y, rw, body_h * 0.46, radius.min(6.0));
            pal.accent.mix(pal.card_bg, 0.52).set_rgba(cr, 0.92);
            let _ = cr.fill();
            let py = body_y + body_h * 0.52;
            rounded_rect(cr, rx, py, 34.0, 11.0, radius.min(4.0));
            pal.accent.set_rgba(cr, 0.95);
            let _ = cr.fill();
            for i in 0..3 {
                rounded_rect(cr, rx + 39.0 + i as f64 * 24.0, py + 1.0, 20.0, 9.0, radius.min(4.0));
                pal.window_fg.set_rgba(cr, 0.18);
                let _ = cr.fill();
            }
            rounded_rect(cr, rx, py + 16.0, rw, body_h - (py - body_y) - 18.0, radius.min(5.0));
            pal.window_bg.set_rgba(cr, 0.58);
            let _ = cr.fill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::specs::PRESETS;
    use gtk4::cairo::{Format, ImageSurface};

    #[test]
    fn parse_matugen_css_extracts_dark_and_light_colors() {
        let dark = "@define-color window_bg_color #101418;\n@define-color card_bg_color #1c2024;\n@define-color accent_color #90cdf4;\n";
        let dp = PreviewPalette::from_css(dark);
        assert!(dp.window_bg.luminance() < 0.15);
        assert!(dp.accent.b > 0.8);

        let light = "@define-color window_bg_color #f5f5f4;\n@define-color window_fg_color #18181b;\n@define-color accent_color #b91c1c;\n";
        let lp = PreviewPalette::from_css(light);
        assert!(lp.window_bg.luminance() > 0.85);
        assert!(lp.accent.r > 0.7);
    }

    #[test]
    fn all_26_presets_render_distinct_valid_cairo_previews() {
        let dark_pal = PreviewPalette::default();
        let mut signatures = std::collections::HashSet::new();

        for p in PRESETS {
            let model = PresetPreviewModel::from_preset(p);
            let sig = format!(
                "{:?}:{}:{}:{}:{}",
                model.shape,
                (model.win_radius * 10.0).round() as i32,
                (model.bar_opacity * 100.0).round() as i32,
                model.has_cava,
                p.hud_companion.badge()
            );
            signatures.insert(sig);

            let surface = ImageSurface::create(Format::ARgb32, 264, 132).expect("surface");
            {
                let cr = Context::new(&surface).expect("context");
                draw_preset_preview(&cr, 264.0, 132.0, p, dark_pal);
            }
            let bytes = surface.take_data().expect("surface bytes");
            assert!(bytes.iter().any(|&b| b != 0), "Preset {} produced blank image", p.id);
        }

        assert!(
            signatures.len() >= 18,
            "Expected rich structural variety across 26 presets, got {}",
            signatures.len()
        );
    }

    #[test]
    fn all_23_lock_previews_plus_auto_and_store_render_distinct_non_blank() {
        let pal = PreviewPalette::default();
        let mut rendered: Vec<(&str, Vec<u8>)> = Vec::new();
        let mut styles = vec!["auto", "store"];
        for p in crate::lock_cfg::LOCK_PROFILES {
            styles.push(p.style);
        }
        for style in styles {
            let surface = ImageSurface::create(Format::ARgb32, 264, 132).expect("surface");
            {
                let cr = Context::new(&surface).expect("context");
                draw_lock_preview(&cr, 264.0, 132.0, style, pal);
            }
            let bytes = surface.take_data().expect("surface bytes").to_vec();
            assert!(bytes.iter().any(|&b| b != 0), "Lock preview {style} produced blank image");
            rendered.push((style, bytes));
        }

        // Verify every single pair of the 23 built-in lockscreen miniatures differs visually
        let builtins = &rendered[2..];
        assert_eq!(builtins.len(), 23);
        let total_px = 264 * 132;
        for i in 0..builtins.len() {
            for j in (i + 1)..builtins.len() {
                let (si, bi) = &builtins[i];
                let (sj, bj) = &builtins[j];
                let mut diff_px = 0usize;
                for k in (0..bi.len()).step_by(4) {
                    let delta = (bi[k] as i32 - bj[k] as i32).abs()
                        + (bi[k + 1] as i32 - bj[k + 1] as i32).abs()
                        + (bi[k + 2] as i32 - bj[k + 2] as i32).abs();
                    if delta > 12 {
                        diff_px += 1;
                    }
                }
                let pct = diff_px as f64 * 100.0 / total_px as f64;
                assert!(
                    pct >= 2.5,
                    "Lock miniatures '{si}' and '{sj}' look too similar ({pct:.2}% pixel delta)"
                );
            }
        }
    }

    #[test]
    fn all_launcher_layout_previews_render_distinct_non_blank() {
        let pal = PreviewPalette::default();
        let mut rendered: Vec<(&str, Vec<u8>)> = Vec::new();
        for lm in soberano_theme_style::LAUNCHER_LAYOUTS {
            let surface = ImageSurface::create(Format::ARgb32, 264, 132).expect("surface");
            {
                let cr = Context::new(&surface).expect("context");
                draw_launcher_preview(&cr, 264.0, 132.0, lm.slug, "auto", pal);
            }
            let bytes = surface.take_data().expect("surface bytes").to_vec();
            assert!(
                bytes.iter().any(|&b| b != 0),
                "Launcher preview {} produced blank image",
                lm.slug
            );
            rendered.push((lm.slug, bytes));
        }
        assert_eq!(rendered.len(), 20);
        let total_px = 264 * 132;
        for i in 0..rendered.len() {
            for j in (i + 1)..rendered.len() {
                let (si, bi) = &rendered[i];
                let (sj, bj) = &rendered[j];
                let mut diff_px = 0usize;
                for k in (0..bi.len()).step_by(4) {
                    let delta = (bi[k] as i32 - bj[k] as i32).abs()
                        + (bi[k + 1] as i32 - bj[k + 1] as i32).abs()
                        + (bi[k + 2] as i32 - bj[k + 2] as i32).abs();
                    if delta > 10 {
                        diff_px += 1;
                    }
                }
                let pct = diff_px as f64 * 100.0 / total_px as f64;
                assert!(
                    pct >= 2.0,
                    "Launcher miniatures '{si}' and '{sj}' look too similar ({pct:.2}% pixel delta)"
                );
            }
        }
    }

    #[test]
    fn all_launcher_material_previews_render_distinct_non_blank() {
        let dark_pal = PreviewPalette::default();
        let light_pal = PreviewPalette::from_css(
            "@define-color window_bg_color #f5f5f4;\n@define-color window_fg_color #18181b;\n@define-color card_bg_color #e7e5e4;\n@define-color accent_color #2563eb;\n",
        );
        for (mode_name, pal) in [("dark", dark_pal), ("light", light_pal)] {
            let mut rendered: Vec<(&str, Vec<u8>)> = Vec::new();
            for mm in soberano_theme_style::LAUNCHER_MATERIALS {
                let surface = ImageSurface::create(Format::ARgb32, 264, 132).expect("surface");
                {
                    let cr = Context::new(&surface).expect("context");
                    draw_launcher_preview(&cr, 264.0, 132.0, "spotlight", mm.slug, pal);
                }
                let bytes = surface.take_data().expect("surface bytes").to_vec();
                assert!(
                    bytes.iter().any(|&b| b != 0),
                    "Material preview '{}' ({mode_name}) produced blank image",
                    mm.slug
                );
                rendered.push((mm.slug, bytes));
            }
            assert_eq!(rendered.len(), 10);
            let total_px = 264 * 132;
            for i in 0..rendered.len() {
                for j in (i + 1)..rendered.len() {
                    let (si, bi) = &rendered[i];
                    let (sj, bj) = &rendered[j];
                    let mut diff_px = 0usize;
                    for k in (0..bi.len()).step_by(4) {
                        let delta = (bi[k] as i32 - bj[k] as i32).abs()
                            + (bi[k + 1] as i32 - bj[k + 1] as i32).abs()
                            + (bi[k + 2] as i32 - bj[k + 2] as i32).abs();
                        if delta > 8 {
                            diff_px += 1;
                        }
                    }
                    let pct = diff_px as f64 * 100.0 / total_px as f64;
                    assert!(
                        pct >= 0.8,
                        "Material previews '{si}' and '{sj}' ({mode_name}) look too similar ({pct:.2}% pixel delta)"
                    );
                }
            }
        }
    }

    #[test]
    fn steam_layout_previews_render_visibly_distinct_silhouettes() {
        let pal = PreviewPalette::default();
        let mut rendered = Vec::new();
        for lm in soberano_theme_style::STEAM_LAYOUTS {
            let mut surf = gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, 264, 132)
                .expect("surface");
            {
                let cr = Context::new(&surf).expect("ctx");
                draw_steam_preview(&cr, 264.0, 132.0, lm.slug, "auto", pal);
            }
            surf.flush();
            let bytes = surf.data().expect("data").to_vec();
            assert!(bytes.iter().any(|&b| b != 0));
            rendered.push((lm.slug, bytes));
        }
        for i in 0..rendered.len() {
            for j in (i + 1)..rendered.len() {
                let (si, bi) = &rendered[i];
                let (sj, bj) = &rendered[j];
                let mut diff_px = 0usize;
                for k in (0..bi.len()).step_by(4) {
                    let delta = (bi[k] as i32 - bj[k] as i32).abs()
                        + (bi[k + 1] as i32 - bj[k + 1] as i32).abs()
                        + (bi[k + 2] as i32 - bj[k + 2] as i32).abs();
                    if delta > 8 {
                        diff_px += 1;
                    }
                }
                let pct = diff_px as f64 * 100.0 / (264.0 * 132.0);
                assert!(
                    pct >= 1.5,
                    "Steam previews '{si}' and '{sj}' look too similar ({pct:.2}%)"
                );
            }
        }
    }
}
