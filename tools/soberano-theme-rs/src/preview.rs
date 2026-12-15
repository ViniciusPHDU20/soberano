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
}
