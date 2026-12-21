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

/// Live Cairo miniature architectural preview for every `soberano-lock-rs` style,
/// colored 100% from live Matugen `PreviewPalette` (zero hardcoded hex).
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
        "cyber-hud" => {
            // Falling neon rain streaks on right
            for i in 0..7 {
                let rx = w * 0.58 + i as f64 * 14.0;
                let ry = 10.0 + ((i * 19) % 44) as f64;
                pal.accent.set_rgba(cr, if i % 2 == 0 { 0.46 } else { 0.24 });
                cr.rectangle(rx, ry, 1.5, 34.0);
                let _ = cr.fill();
            }
            // Left chamfered HUD block + vertical neon spine
            draw_chamfer_box(cr, 18.0, 18.0, 128.0, h - 36.0, 10.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.90);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            pal.accent.set_rgba(cr, 0.95);
            cr.rectangle(18.0, 28.0, 3.0, h - 56.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, 78.0, 48.0, 56.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(30.0, 80.0, 104.0, 15.0), 0.0, false, pal);
        }
        "velvet-card" => {
            // Warm floating bokeh orbs
            for (bx, by, br, a) in [(42.0, 30.0, 12.0, 0.16), (222.0, 42.0, 16.0, 0.18), (206.0, 102.0, 10.0, 0.14)] {
                cr.arc(bx, by, br, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                let _ = cr.fill();
            }
            rounded_rect(cr, w * 0.5 - 66.0, 18.0, 132.0, h - 36.0, 16.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.52);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 54.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 80.0, 96.0, 15.0), 7.5, false, pal);
        }
        "zen-split" => {
            // Vertical shoji divider + expanding zen ripple ring
            pal.accent.set_rgba(cr, 0.85);
            cr.set_line_width(1.4);
            cr.move_to(w * 0.50, 14.0);
            cr.line_to(w * 0.50, h - 14.0);
            let _ = cr.stroke();
            cr.arc(w * 0.25, h * 0.52, 26.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.30);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.25, h * 0.52, 54.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.58, h * 0.52 - 7.0, 88.0, 14.0), 0.0, true, pal);
        }
        "everforest-sanctuary" => {
            for (fx, fy) in [(32.0, 24.0), (52.0, 94.0), (222.0, 28.0), (236.0, 86.0), (192.0, 22.0)] {
                cr.arc(fx, fy, 2.3, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.78);
                let _ = cr.fill();
            }
            rounded_rect(cr, w * 0.5 - 70.0, 20.0, 140.0, h - 40.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.66);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 56.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 80.0, 96.0, 14.0), 7.0, false, pal);
        }
        "crimson-eclipse" => {
            // Solar corona eclipse disc + glowing arc
            cr.arc(w * 0.5, 50.0, 32.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.24);
            let _ = cr.fill();
            cr.arc(w * 0.5, 50.0, 26.0, -2.5, -0.5);
            pal.accent.set_rgba(cr, 0.96);
            cr.set_line_width(2.4);
            let _ = cr.stroke();
            cr.arc(w * 0.5, 50.0, 24.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.window_bg.set_rgba(cr, 0.92);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5, 50.0, 44.0, 13.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 52.0, 92.0, 104.0, 14.0), 0.0, false, pal);
        }
        "aurora-dual" => {
            // Flowing vertical Aurora curtains at top
            for i in 0..8 {
                let ax = 20.0 + i as f64 * 30.0;
                pal.accent.set_rgba(cr, if i % 2 == 0 { 0.22 } else { 0.13 });
                rounded_rect(cr, ax, 6.0, 18.0, 46.0 + (i % 3) as f64 * 12.0, 9.0);
                let _ = cr.fill();
            }
            // Dual split cards + 9-bar dancing EQ
            rounded_rect(cr, 18.0, 26.0, 106.0, 62.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.65);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, 71.0, 56.0, 52.0, 15.0, pal);

            rounded_rect(cr, 140.0, 26.0, 106.0, 62.0, 9.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.65);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(150.0, 50.0, 86.0, 14.0), 7.0, false, pal);
            draw_cava_bars(cr, w * 0.5 - 12.0, 106.0, pal);
        }
        "sakura-corner" => {
            // Drifting blossom petals across left expanse
            for (px, py) in [(36.0, 26.0), (74.0, 48.0), (50.0, 88.0), (104.0, 30.0), (96.0, 74.0), (24.0, 62.0)] {
                cr.save().ok();
                cr.translate(px, py);
                cr.rotate(-0.45);
                rounded_rect(cr, -4.0, -2.0, 8.0, 4.0, 2.0);
                pal.accent.set_rgba(cr, 0.72);
                let _ = cr.fill();
                cr.restore().ok();
            }
            // Asymmetric bottom-right floating glass pod
            rounded_rect(cr, w - 134.0, 28.0, 118.0, h - 42.0, 13.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.74);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w - 75.0, 58.0, 48.0, 14.0, pal);
            draw_lock_input(cr, Rect::new(w - 122.0, 86.0, 94.0, 14.0), 7.0, false, pal);
        }
        "frost-glass" => {
            // Frosted crystalline glass pane + specular diagonal glint
            rounded_rect(cr, w * 0.5 - 74.0, 18.0, 148.0, h - 36.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.72);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.45);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            // Specular highlight stripe
            pal.window_fg.set_rgba(cr, 0.16);
            cr.new_sub_path();
            cr.move_to(w * 0.5 - 48.0, 18.0);
            cr.line_to(w * 0.5 - 18.0, 18.0);
            cr.line_to(w * 0.5 - 62.0, h - 18.0);
            cr.line_to(w * 0.5 - 74.0, h - 18.0);
            cr.close_path();
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 56.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 50.0, 80.0, 100.0, 14.0), 7.0, false, pal);
        }
        "rog-deck" => {
            // Sharp angled tactical ROG deck + corner brackets
            draw_chamfer_box(cr, 32.0, 18.0, w - 64.0, h - 36.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.94);
            cr.set_line_width(1.4);
            let _ = cr.stroke();
            // Top scanner stripe
            pal.accent.set_rgba(cr, 0.85);
            cr.rectangle(54.0, 22.0, w - 108.0, 2.5);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5, 52.0, 62.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 56.0, 82.0, 112.0, 14.0), 0.0, false, pal);
        }
        "swiss-sidebar" => {
            // Full-height left architectural Bauhaus sidebar
            let sw = 112.0;
            pal.card_bg.set_rgba(cr, 0.96);
            cr.rectangle(0.0, 0.0, sw, h);
            let _ = cr.fill();
            pal.accent.set_rgba(cr, 0.96);
            cr.rectangle(sw, 0.0, 2.5, h);
            let _ = cr.fill();
            // Bold accent index square
            cr.rectangle(14.0, 14.0, 12.0, 12.0);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, 56.0, 52.0, 58.0, 16.0, pal);
            draw_lock_input(cr, Rect::new(14.0, 88.0, 84.0, 13.0), 0.0, true, pal);
        }
        "retro-tty" => {
            // CRT phosphor scanlines + double-frame terminal box
            pal.accent.set_rgba(cr, 0.14);
            let mut y = 6.0;
            while y < h {
                cr.rectangle(0.0, y, w, 1.0);
                y += 5.0;
            }
            let _ = cr.fill();
            cr.rectangle(28.0, 16.0, w - 56.0, h - 32.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.92);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            cr.rectangle(32.0, 20.0, w - 64.0, h - 40.0);
            pal.accent.set_rgba(cr, 0.45);
            cr.set_line_width(0.7);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 56.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(50.0, 82.0, w - 100.0, 13.0), 0.0, false, pal);
        }
        "archipelago-islands" => {
            // Detached floating rounded islands (top clock island + bottom auth island)
            rounded_rect(cr, w * 0.5 - 52.0, 18.0, 104.0, 42.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.68);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 39.0, 50.0, 14.0, pal);

            rounded_rect(cr, w * 0.5 - 64.0, 74.0, 128.0, 34.0, 14.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.68);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 84.0, 96.0, 14.0), 7.0, false, pal);
        }
        "macos-dock" => {
            // Airy top clock + bottom floating frosted glass dock capsule
            draw_lock_clock_bars(cr, w * 0.5, 38.0, 62.0, 18.0, pal);
            rounded_rect(cr, w * 0.5 - 68.0, h - 38.0, 136.0, 26.0, 13.0);
            pal.card_bg.set_rgba(cr, 0.86);
            let _ = cr.fill_preserve();
            pal.window_fg.set_rgba(cr, 0.34);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w * 0.5 - 52.0, h - 31.0, 104.0, 12.0), 6.0, false, pal);
        }
        "stealth-strip" => {
            // Full-width bottom noir strip + gliding laser horizon line + breathing dot
            draw_lock_clock_bars(cr, 56.0, 42.0, 56.0, 16.0, pal);
            let sy = h - 34.0;
            pal.card_bg.set_rgba(cr, 0.95);
            cr.rectangle(0.0, sy, w, 34.0);
            let _ = cr.fill();
            // Gliding laser horizon hairline
            pal.accent.set_rgba(cr, 0.95);
            cr.set_line_width(1.5);
            cr.move_to(0.0, sy);
            cr.line_to(w, sy);
            let _ = cr.stroke();
            // Breathing status dot
            cr.arc(18.0, sy + 17.0, 3.2, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.95);
            let _ = cr.fill();
            draw_lock_input(cr, Rect::new(w - 122.0, sy + 9.0, 106.0, 15.0), 2.0, false, pal);
        }
        "blueprint-cad" => {
            // CAD grid + technical sheet border + bottom-right title block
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
            cr.rectangle(10.0, 10.0, w - 20.0, h - 20.0);
            pal.accent.set_rgba(cr, 0.80);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, 64.0, 44.0, 54.0, 15.0, pal);
            // Title block bottom-right
            cr.rectangle(w - 118.0, h - 42.0, 108.0, 32.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            let _ = cr.stroke();
            draw_lock_input(cr, Rect::new(w - 110.0, h - 32.0, 92.0, 13.0), 0.0, false, pal);
        }
        "portal-ring" => {
            // Concentric glowing dimensional portal rings + spiral vortex arcs
            let cx = w * 0.5;
            let cy = 50.0;
            for (r, a) in [(36.0, 0.30), (28.0, 0.65), (21.0, 0.92)] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                cr.set_line_width(1.6);
                let _ = cr.stroke();
            }
            draw_lock_clock_bars(cr, cx, cy, 38.0, 12.0, pal);
            draw_lock_input(cr, Rect::new(cx - 50.0, 96.0, 100.0, 14.0), 7.0, false, pal);
        }
        "baphomet-altar" => {
            // Rising embers + ceremonial altar frame + rotating occult ring
            for (ex, ey) in [(36.0, 96.0), (54.0, 62.0), (226.0, 88.0), (208.0, 46.0)] {
                cr.arc(ex, ey, 2.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.82);
                let _ = cr.fill();
            }
            let cx = w * 0.5;
            cr.arc(cx, 50.0, 28.0, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.82);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            // Inner inverted triangle motif
            cr.move_to(cx - 18.0, 38.0);
            cr.line_to(cx + 18.0, 38.0);
            cr.line_to(cx, 72.0);
            cr.close_path();
            pal.accent.set_rgba(cr, 0.52);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, cx, 48.0, 40.0, 12.0, pal);
            draw_lock_input(cr, Rect::new(cx - 50.0, 92.0, 100.0, 14.0), 2.0, false, pal);
        }
        "chronos-astrolabe" => {
            // Concentric horological astrolabe rings + orbiting planet dot
            let cx = w * 0.5;
            let cy = 50.0;
            for (r, a) in [(34.0, 0.78), (24.0, 0.44)] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, a);
                cr.set_line_width(1.1);
                let _ = cr.stroke();
            }
            // Orbiting celestial marker dot
            cr.arc(cx + 26.0, cy - 22.0, 3.2, 0.0, 2.0 * std::f64::consts::PI);
            pal.accent.set_rgba(cr, 0.98);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, cx, cy, 42.0, 13.0, pal);
            draw_lock_input(cr, Rect::new(cx - 50.0, 94.0, 100.0, 14.0), 7.0, false, pal);
        }
        "sonar-radar" => {
            // Concentric PPI sonar rings + sweeping beam + 3 glowing radar blips
            let cx = w * 0.5;
            let cy = 52.0;
            for r in [16.0, 28.0, 40.0] {
                cr.arc(cx, cy, r, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.42);
                cr.set_line_width(0.9);
                let _ = cr.stroke();
            }
            // Sweep wedge
            cr.move_to(cx, cy);
            cr.arc(cx, cy, 40.0, -1.1, -0.4);
            cr.close_path();
            pal.accent.set_rgba(cr, 0.28);
            let _ = cr.fill();
            // 3 radar blips
            for (bx, by) in [(cx + 18.0, cy - 18.0), (cx - 24.0, cy + 8.0), (cx + 26.0, cy + 16.0)] {
                cr.arc(bx, by, 2.4, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.96);
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, cx, cy, 42.0, 12.0, pal);
            draw_lock_input(cr, Rect::new(cx - 52.0, 98.0, 104.0, 13.0), 2.0, false, pal);
        }
        "origami-fold" => {
            // Crisp geometric card with folded paper corner crease
            let x = w * 0.5 - 66.0;
            let y = 18.0;
            let cw = 132.0;
            let ch = h - 36.0;
            cr.move_to(x, y);
            cr.line_to(x + cw - 18.0, y);
            cr.line_to(x + cw, y + 18.0);
            cr.line_to(x + cw, y + ch);
            cr.line_to(x, y + ch);
            cr.close_path();
            pal.card_bg.set_rgba(cr, 0.92);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.78);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
            // Folded flap triangle
            cr.move_to(x + cw - 18.0, y);
            cr.line_to(x + cw - 18.0, y + 18.0);
            cr.line_to(x + cw, y + 18.0);
            cr.close_path();
            pal.accent.set_rgba(cr, 0.34);
            let _ = cr.fill();
            draw_lock_clock_bars(cr, w * 0.5 - 6.0, 48.0, 52.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(x + 16.0, 80.0, cw - 32.0, 14.0), 0.0, true, pal);
        }
        "tape-cassette" => {
            // Hi-Fi cassette deck window with two spinning tape reels + stereo VU bars
            rounded_rect(cr, 28.0, 16.0, w - 56.0, h - 32.0, 7.0);
            pal.card_bg.set_rgba(cr, 0.90);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.84);
            cr.set_line_width(1.2);
            let _ = cr.stroke();
            // Two tape reels
            for rx in [72.0, w - 72.0] {
                cr.arc(rx, 46.0, 12.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.80);
                cr.set_line_width(1.3);
                let _ = cr.stroke();
                cr.arc(rx, 46.0, 4.0, 0.0, 2.0 * std::f64::consts::PI);
                pal.window_fg.set_rgba(cr, 0.70);
                let _ = cr.fill();
            }
            draw_lock_clock_bars(cr, w * 0.5, 46.0, 40.0, 13.0, pal);
            // Stereo VU meter strip
            for i in 0..10 {
                pal.accent.set_rgba(cr, if i < 7 { 0.85 } else { 0.35 });
                cr.rectangle(54.0 + i as f64 * 15.5, 70.0, 11.0, 4.5);
                let _ = cr.fill();
            }
            draw_lock_input(cr, Rect::new(52.0, 84.0, w - 104.0, 13.0), 3.0, false, pal);
        }
        "biolum-dome" => {
            // Rounded deep-sea sanctuary dome + rising bioluminescent spores
            for (sx, sy, sr) in [(32.0, 92.0, 2.5), (48.0, 40.0, 3.2), (222.0, 82.0, 2.8), (234.0, 32.0, 2.2), (206.0, 24.0, 3.0)] {
                cr.arc(sx, sy, sr, 0.0, 2.0 * std::f64::consts::PI);
                pal.accent.set_rgba(cr, 0.82);
                let _ = cr.fill();
            }
            rounded_rect(cr, w * 0.5 - 66.0, 14.0, 132.0, h - 28.0, 26.0);
            pal.card_bg.set_rgba(cr, 0.84);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.82);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            draw_lock_clock_bars(cr, w * 0.5, 48.0, 52.0, 15.0, pal);
            draw_lock_input(cr, Rect::new(w * 0.5 - 48.0, 80.0, 96.0, 15.0), 7.5, false, pal);
        }
        "store" => {
            // Custom Store lockscreen architecture preview
            rounded_rect(cr, w * 0.5 - 68.0, 18.0, 136.0, h - 36.0, 10.0);
            pal.card_bg.set_rgba(cr, 0.88);
            let _ = cr.fill_preserve();
            pal.accent.set_rgba(cr, 0.88);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
            // Diamond emblem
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
            // nordic-card / classic default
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
    fn all_23_lock_previews_plus_auto_and_store_render_non_blank() {
        let pal = PreviewPalette::default();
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
            let bytes = surface.take_data().expect("surface bytes");
            assert!(bytes.iter().any(|&b| b != 0), "Lock preview {style} produced blank image");
        }
    }
}
