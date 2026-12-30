//! Custom Cairo widgets for Soberano Big Picture:
//! - Live material texture swatch previews (all 12 tactile materials)
//! - Crisp miniature layout schematics (4 console layouts)
//! - Smooth telemetry & drive capacity fill bars
//!
//! All Cairo drawing pulls live colors from GTK's resolved widget color +
//! Matugen tokens so every swatch adapts automatically to dark/light themes.

use crate::config::BigPictureLayout;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::DrawingArea;
use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    cr.new_path();
    if r <= 0.1 {
        cr.rectangle(x, y, w, h);
        return;
    }
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

/// Resolves Matugen accent & fg colors dynamically from `~/.config/gtk-4.0/colors.css`.
pub fn resolve_palette_rgb() -> ((f64, f64, f64), (f64, f64, f64), (f64, f64, f64)) {
    let mut accent = (0.0, 0.85, 1.0);
    let mut bg = (0.05, 0.08, 0.11);
    let mut fg = (0.88, 0.92, 0.96);

    let cfg_dir = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config")
        });

    if let Ok(raw) = std::fs::read_to_string(cfg_dir.join("gtk-4.0/colors.css")) {
        for line in raw.lines() {
            let l = line.trim();
            if let Some(hex) = l.strip_prefix("@define-color accent_color ") {
                if let Some(rgb) = parse_hex_rgb(hex) {
                    accent = rgb;
                }
            } else if let Some(hex) = l.strip_prefix("@define-color window_bg_color ") {
                if let Some(rgb) = parse_hex_rgb(hex) {
                    bg = rgb;
                }
            } else if let Some(hex) = l.strip_prefix("@define-color window_fg_color ") {
                if let Some(rgb) = parse_hex_rgb(hex) {
                    fg = rgb;
                }
            }
        }
    }
    (accent, bg, fg)
}

fn parse_hex_rgb(raw: &str) -> Option<(f64, f64, f64)> {
    let hex = raw.trim().trim_end_matches(';').trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f64 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f64 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f64 / 255.0;
    Some((r, g, b))
}

/// Renders a crisp 42×28 tactile material preview swatch in Cairo.
pub fn make_material_swatch(slug: &'static str) -> DrawingArea {
    let da = DrawingArea::new();
    da.set_content_width(42);
    da.set_content_height(28);
    da.set_draw_func(move |_, cr, w, h| {
        let w = w as f64;
        let h = h as f64;
        let ((ar, ag, ab), (br, bg, bb), (fr, fg, fb)) = resolve_palette_rgb();
        let radius = match slug {
            "cyber-hud" | "editorial-paper" | "arcade-wireframe" => 1.0,
            "carbon-forge" | "phosphor-crt" => 3.0,
            "prism-glass" | "aurora-acrylic" | "ceramic-tactile" => 8.0,
            _ => 5.0,
        };

        // Base clip
        rounded_rect(cr, 1.0, 1.0, w - 2.0, h - 2.0, radius);
        cr.save().ok();
        cr.clip();

        // Fill base depending on material character
        match slug {
            "deck-oled" | "obsidian-cinema" => {
                cr.set_source_rgb(0.02, 0.03, 0.05);
                cr.paint().ok();
                let grad = cairo::RadialGradient::new(w * 0.5, 0.0, 2.0, w * 0.5, 0.0, w * 0.75);
                grad.add_color_stop_rgba(0.0, ar, ag, ab, 0.55);
                grad.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
                let _ = cr.set_source(&grad);
                cr.paint().ok();
            }
            "prism-glass" | "aurora-acrylic" => {
                let grad = cairo::LinearGradient::new(0.0, 0.0, w, h);
                grad.add_color_stop_rgba(0.0, ar, ag, ab, 0.45);
                grad.add_color_stop_rgba(0.5, br + 0.08, bg + 0.08, bb + 0.08, 0.90);
                grad.add_color_stop_rgba(1.0, ar, ag, ab, 0.30);
                let _ = cr.set_source(&grad);
                cr.paint().ok();
                // Diagonal specular sheen
                cr.new_path();
                cr.move_to(w * 0.15, 0.0);
                cr.line_to(w * 0.45, 0.0);
                cr.line_to(w * 0.20, h);
                cr.line_to(0.0, h);
                cr.close_path();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.24);
                cr.fill().ok();
            }
            "cyber-hud" => {
                cr.set_source_rgb(br * 0.8, bg * 0.8, bb * 0.8);
                cr.paint().ok();
                cr.set_source_rgba(ar, ag, ab, 0.28);
                cr.set_line_width(0.8);
                let mut x = 6.0;
                while x < w {
                    cr.new_path();
                    cr.move_to(x, 0.0);
                    cr.line_to(x, h);
                    cr.stroke().ok();
                    x += 7.0;
                }
                let mut y = 6.0;
                while y < h {
                    cr.new_path();
                    cr.move_to(0.0, y);
                    cr.line_to(w, y);
                    cr.stroke().ok();
                    y += 7.0;
                }
                cr.set_source_rgba(ar, ag, ab, 0.95);
                cr.rectangle(1.0, 1.0, 3.0, h - 2.0);
                cr.fill().ok();
            }
            "carbon-forge" => {
                cr.set_source_rgb(br * 0.75, bg * 0.75, bb * 0.75);
                cr.paint().ok();
                cr.set_line_width(1.6);
                let mut k = -h;
                while k < w + h {
                    cr.set_source_rgba(fr, fg, fb, 0.16);
                    cr.new_path();
                    cr.move_to(k, 0.0);
                    cr.line_to(k + h, h);
                    cr.stroke().ok();
                    cr.set_source_rgba(ar, ag, ab, 0.20);
                    cr.new_path();
                    cr.move_to(k, h);
                    cr.line_to(k + h, 0.0);
                    cr.stroke().ok();
                    k += 6.0;
                }
                cr.set_source_rgba(ar, ag, ab, 0.95);
                cr.rectangle(1.0, 1.0, w - 2.0, 2.5);
                cr.fill().ok();
            }
            "phosphor-crt" => {
                cr.set_source_rgb(0.02, 0.04, 0.05);
                cr.paint().ok();
                cr.set_source_rgba(ar, ag, ab, 0.34);
                let mut y = 2.0;
                while y < h {
                    cr.rectangle(0.0, y, w, 1.0);
                    y += 3.0;
                }
                cr.fill().ok();
            }
            "editorial-paper" => {
                cr.set_source_rgb(br + 0.05, bg + 0.05, bb + 0.05);
                cr.paint().ok();
                cr.new_path();
                cr.move_to(0.0, 0.0);
                cr.line_to(w * 0.52, 0.0);
                cr.line_to(w * 0.28, h);
                cr.line_to(0.0, h);
                cr.close_path();
                cr.set_source_rgba(ar, ag, ab, 0.28);
                cr.fill().ok();
            }
            "arcade-wireframe" => {
                cr.set_source_rgb(br * 0.6, bg * 0.6, bb * 0.6);
                cr.paint().ok();
                cr.set_source_rgba(ar, ag, ab, 0.55);
                cr.set_line_width(1.0);
                cr.new_path();
                cr.rectangle(5.0, 5.0, w - 10.0, h - 10.0);
                cr.stroke().ok();
            }
            "ceramic-tactile" => {
                let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
                grad.add_color_stop_rgba(0.0, br + 0.14, bg + 0.14, bb + 0.14, 1.0);
                grad.add_color_stop_rgba(1.0, br, bg, bb, 1.0);
                let _ = cr.set_source(&grad);
                cr.paint().ok();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.22);
                cr.rectangle(3.0, 2.0, w - 6.0, 1.5);
                cr.fill().ok();
            }
            _ => {
                // auto / matte-studio
                let grad = cairo::LinearGradient::new(0.0, 0.0, w, h);
                grad.add_color_stop_rgba(0.0, br + 0.06, bg + 0.06, bb + 0.06, 1.0);
                grad.add_color_stop_rgba(1.0, ar, ag, ab, 0.28);
                let _ = cr.set_source(&grad);
                cr.paint().ok();
            }
        }

        // Mini accent focus dot
        cr.new_path();
        cr.arc(w - 7.5, h - 7.5, 2.5, 0.0, 2.0 * PI);
        cr.set_source_rgba(ar, ag, ab, 0.95);
        cr.fill().ok();

        cr.restore().ok();

        // Crisp outer outline
        rounded_rect(cr, 1.0, 1.0, w - 2.0, h - 2.0, radius);
        cr.set_source_rgba(ar, ag, ab, 0.65);
        cr.set_line_width(1.2);
        cr.stroke().ok();
    });
    da
}

/// Renders a crisp 38×26 miniature schematic icon of one of the 4 console layouts.
pub fn make_layout_schematic(layout: BigPictureLayout) -> DrawingArea {
    let da = DrawingArea::new();
    da.set_content_width(38);
    da.set_content_height(26);
    da.set_draw_func(move |_, cr, w, h| {
        let w = w as f64;
        let h = h as f64;
        let ((ar, ag, ab), _, (fr, fg, fb)) = resolve_palette_rgb();

        // Outer frame
        rounded_rect(cr, 1.0, 1.0, w - 2.0, h - 2.0, 3.0);
        cr.set_source_rgba(fr, fg, fb, 0.28);
        cr.set_line_width(1.0);
        cr.stroke().ok();

        match layout {
            BigPictureLayout::Cinema => {
                // Big hero backdrop + bottom carousel strip
                rounded_rect(cr, 3.5, 3.5, w - 7.0, 11.5, 1.5);
                cr.set_source_rgba(ar, ag, ab, 0.35);
                cr.fill().ok();
                for i in 0..4 {
                    let x = 3.5 + i as f64 * 8.0;
                    rounded_rect(cr, x, 17.0, 6.2, 5.5, 1.0);
                    cr.set_source_rgba(ar, ag, ab, if i == 0 { 0.95 } else { 0.40 });
                    cr.fill().ok();
                }
            }
            BigPictureLayout::Showcase => {
                // Mid hero + 4x2 grid
                rounded_rect(cr, 3.5, 3.5, w - 7.0, 7.5, 1.5);
                cr.set_source_rgba(ar, ag, ab, 0.42);
                cr.fill().ok();
                for r in 0..2 {
                    for c in 0..4 {
                        rounded_rect(
                            cr,
                            3.5 + c as f64 * 8.0,
                            12.8 + r as f64 * 5.2,
                            6.2,
                            3.8,
                            1.0,
                        );
                        cr.set_source_rgba(fr, fg, fb, if r == 0 && c == 0 { 0.90 } else { 0.32 });
                        cr.fill().ok();
                    }
                }
            }
            BigPictureLayout::Grid => {
                // Dense 5x3 tactical wall
                for r in 0..3 {
                    for c in 0..5 {
                        rounded_rect(
                            cr,
                            3.5 + c as f64 * 6.4,
                            3.8 + r as f64 * 6.5,
                            4.8,
                            4.8,
                            1.0,
                        );
                        cr.set_source_rgba(ar, ag, ab, if r == 0 && c == 0 { 0.95 } else { 0.36 });
                        cr.fill().ok();
                    }
                }
            }
            BigPictureLayout::Shelf => {
                // 3 horizontal console shelves
                for r in 0..3 {
                    let y = 3.8 + r as f64 * 6.6;
                    for c in 0..4 {
                        rounded_rect(cr, 3.5 + c as f64 * 8.0, y, 6.4, 4.4, 1.0);
                        cr.set_source_rgba(ar, ag, ab, if r == 0 && c == 0 { 0.95 } else { 0.34 });
                        cr.fill().ok();
                    }
                }
            }
        }
    });
    da
}

/// Smooth Cairo linear gauge bar (0.0..=1.0) with live value update.
#[derive(Clone)]
pub struct FillMeter {
    pub widget: DrawingArea,
    frac: Rc<Cell<f64>>,
}

impl FillMeter {
    pub fn new(initial_frac: f64) -> Self {
        let frac = Rc::new(Cell::new(initial_frac.clamp(0.0, 1.0)));
        let da = DrawingArea::new();
        da.set_content_height(6);
        da.set_hexpand(true);
        let f_ref = Rc::clone(&frac);
        da.set_draw_func(move |_, cr, w, h| {
            let w = w as f64;
            let h = h as f64;
            let ((ar, ag, ab), _, (fr, fg, fb)) = resolve_palette_rgb();
            let v = f_ref.get().clamp(0.0, 1.0);

            rounded_rect(cr, 0.0, 0.0, w, h, h * 0.5);
            cr.set_source_rgba(fr, fg, fb, 0.14);
            cr.fill().ok();

            let fw = (w * v).max(if v > 0.01 { h } else { 0.0 });
            if fw > 0.5 {
                rounded_rect(cr, 0.0, 0.0, fw, h, h * 0.5);
                let grad = cairo::LinearGradient::new(0.0, 0.0, fw, 0.0);
                grad.add_color_stop_rgba(0.0, ar, ag, ab, 0.72);
                grad.add_color_stop_rgba(1.0, ar, ag, ab, 1.0);
                let _ = cr.set_source(&grad);
                cr.fill().ok();
            }
        });
        Self { widget: da, frac }
    }

    pub fn set_fraction(&self, f: f64) {
        self.frac.set(f.clamp(0.0, 1.0));
        self.widget.queue_draw();
    }
}
