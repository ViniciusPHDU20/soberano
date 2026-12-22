//! Pure vector annotation engine, mosaic pixelation, color formatting, and full-res Cairo PNG export.

use crate::capture::CapturedFrame;
use gtk4::cairo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Rect,
    Ellipse,
    Freehand,
    Highlight,
    Blur,
    Step,
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct RgbaColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl RgbaColor {
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }
}

#[derive(Clone, Debug)]
pub enum Annotation {
    Arrow {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        color: RgbaColor,
        width: f64,
    },
    Rect {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        color: RgbaColor,
        width: f64,
    },
    Ellipse {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        color: RgbaColor,
        width: f64,
    },
    Freehand {
        points: Vec<(f64, f64)>,
        color: RgbaColor,
        width: f64,
        highlight: bool,
    },
    Blur {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        block_size: u32,
    },
    Step {
        x: f64,
        y: f64,
        number: u32,
        color: RgbaColor,
        radius: f64,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        color: RgbaColor,
        size: f64,
    },
}

pub fn create_base_surface(frame: &CapturedFrame) -> Result<cairo::ImageSurface, String> {
    let data = frame.to_cairo_argb32();
    let stride = (frame.width * 4) as i32;
    cairo::ImageSurface::create_for_data(
        data,
        cairo::Format::ARgb32,
        frame.width as i32,
        frame.height as i32,
        stride,
    )
    .map_err(|e| format!("Cairo ImageSurface: {e}"))
}

/// Draws the base screenshot plus all annotations in image-pixel coordinates.
pub fn render_annotated(
    cr: &cairo::Context,
    base_surface: &cairo::ImageSurface,
    frame: &CapturedFrame,
    annotations: &[Annotation],
    preview: Option<&Annotation>,
) {
    let _ = cr.set_source_surface(base_surface, 0.0, 0.0);
    let _ = cr.paint();

    for ann in annotations {
        draw_annotation(cr, frame, ann);
    }
    if let Some(ann) = preview {
        draw_annotation(cr, frame, ann);
    }
}

pub fn draw_annotation(cr: &cairo::Context, frame: &CapturedFrame, ann: &Annotation) {
    let _ = cr.save();
    match ann {
        Annotation::Arrow {
            x0,
            y0,
            x1,
            y1,
            color,
            width,
        } => {
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len = (dx * dx + dy * dy).sqrt();
            if len < 2.0 {
                let _ = cr.restore();
                return;
            }
            let angle = dy.atan2(dx);
            let head_len = (width * 4.2).clamp(14.0, len * 0.45);
            let head_ang = 0.46_f64;
            let shaft_end_x = x1 - (head_len * 0.72) * angle.cos();
            let shaft_end_y = y1 - (head_len * 0.72) * angle.sin();

            // Subtle dark outline for contrast on light backgrounds
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.42);
            cr.set_line_width(width + 3.0);
            cr.new_path();
            cr.move_to(*x0, *y0);
            cr.line_to(shaft_end_x, shaft_end_y);
            let _ = cr.stroke();

            cr.set_source_rgba(color.r, color.g, color.b, color.a);
            cr.set_line_width(*width);
            cr.new_path();
            cr.move_to(*x0, *y0);
            cr.line_to(shaft_end_x, shaft_end_y);
            let _ = cr.stroke();

            let p1x = x1 - head_len * (angle - head_ang).cos();
            let p1y = y1 - head_len * (angle - head_ang).sin();
            let p2x = x1 - head_len * (angle + head_ang).cos();
            let p2y = y1 - head_len * (angle + head_ang).sin();

            cr.new_path();
            cr.move_to(*x1, *y1);
            cr.line_to(p1x, p1y);
            cr.line_to(p2x, p2y);
            cr.close_path();
            let _ = cr.fill();
        }
        Annotation::Rect {
            x0,
            y0,
            x1,
            y1,
            color,
            width,
        } => {
            let rx = x0.min(*x1);
            let ry = y0.min(*y1);
            let rw = (x1 - x0).abs();
            let rh = (y1 - y0).abs();
            cr.set_line_join(cairo::LineJoin::Round);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
            cr.set_line_width(width + 2.5);
            cr.new_path();
            cr.rectangle(rx, ry, rw, rh);
            let _ = cr.stroke();

            cr.set_source_rgba(color.r, color.g, color.b, color.a);
            cr.set_line_width(*width);
            cr.new_path();
            cr.rectangle(rx, ry, rw, rh);
            let _ = cr.stroke();
        }
        Annotation::Ellipse {
            x0,
            y0,
            x1,
            y1,
            color,
            width,
        } => {
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let rx = ((x1 - x0).abs() * 0.5).max(1.0);
            let ry = ((y1 - y0).abs() * 0.5).max(1.0);
            cr.translate(cx, cy);
            cr.scale(rx, ry);
            cr.new_path();
            cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.restore();
            let _ = cr.save();
            cr.set_source_rgba(color.r, color.g, color.b, color.a);
            cr.set_line_width(*width);
            let _ = cr.stroke();
        }
        Annotation::Freehand {
            points,
            color,
            width,
            highlight,
        } => {
            if points.len() < 2 {
                let _ = cr.restore();
                return;
            }
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            let (lw, alpha) = if *highlight {
                ((width * 4.5).max(18.0), 0.36)
            } else {
                (*width, color.a)
            };
            cr.set_source_rgba(color.r, color.g, color.b, alpha);
            cr.set_line_width(lw);
            cr.new_path();
            cr.move_to(points[0].0, points[0].1);
            for &(px, py) in &points[1..] {
                cr.line_to(px, py);
            }
            let _ = cr.stroke();
        }
        Annotation::Blur {
            x0,
            y0,
            x1,
            y1,
            block_size,
        } => {
            let bx0 = (x0.min(*x1).max(0.0) as u32).min(frame.width);
            let by0 = (y0.min(*y1).max(0.0) as u32).min(frame.height);
            let bx1 = (x0.max(*x1).max(0.0) as u32).min(frame.width);
            let by1 = (y0.max(*y1).max(0.0) as u32).min(frame.height);
            let step = (*block_size).max(6);
            let mut y = by0;
            while y < by1 {
                let bh = step.min(by1 - y);
                let mut x = bx0;
                while x < bx1 {
                    let bw = step.min(bx1 - x);
                    let [r, g, b] = average_block_rgb(frame, x, y, bw, bh);
                    cr.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
                    cr.new_path();
                    cr.rectangle(x as f64, y as f64, bw as f64, bh as f64);
                    let _ = cr.fill();
                    x += step;
                }
                y += step;
            }
        }
        Annotation::Step {
            x,
            y,
            number,
            color,
            radius,
        } => {
            cr.new_path();
            cr.arc(*x, *y, *radius + 2.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
            let _ = cr.fill();

            cr.new_path();
            cr.arc(*x, *y, *radius, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(color.r, color.g, color.b, 1.0);
            let _ = cr.fill();

            let label = number.to_string();
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(radius * 1.15);
            if let Ok(ext) = cr.text_extents(&label) {
                let lum = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
                if lum > 0.58 {
                    cr.set_source_rgb(0.06, 0.07, 0.10);
                } else {
                    cr.set_source_rgb(0.98, 0.99, 1.0);
                }
                cr.move_to(
                    x - ext.width() * 0.5 - ext.x_bearing(),
                    y - ext.height() * 0.5 - ext.y_bearing(),
                );
                let _ = cr.show_text(&label);
                cr.new_path();
            }
        }
        Annotation::Text {
            x,
            y,
            text,
            color,
            size,
        } => {
            if text.trim().is_empty() {
                let _ = cr.restore();
                return;
            }
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(*size);
            if let Ok(ext) = cr.text_extents(text) {
                let pad_x = 10.0;
                let pad_y = 6.0;
                cr.set_source_rgba(0.06, 0.07, 0.10, 0.80);
                cr.new_path();
                cr.rectangle(
                    x - pad_x,
                    y - ext.height() - pad_y,
                    ext.width() + pad_x * 2.0,
                    ext.height() + pad_y * 2.0,
                );
                let _ = cr.fill();

                cr.set_source_rgba(color.r, color.g, color.b, 1.0);
                cr.set_line_width(1.5);
                cr.new_path();
                cr.rectangle(
                    x - pad_x,
                    y - ext.height() - pad_y,
                    ext.width() + pad_x * 2.0,
                    ext.height() + pad_y * 2.0,
                );
                let _ = cr.stroke();

                cr.move_to(*x - ext.x_bearing(), *y);
                let _ = cr.show_text(text);
                cr.new_path();
            }
        }
    }
    let _ = cr.restore();
}

pub fn average_block_rgb(frame: &CapturedFrame, x0: u32, y0: u32, w: u32, h: u32) -> [u8; 3] {
    let mut sr = 0u64;
    let mut sg = 0u64;
    let mut sb = 0u64;
    let mut count = 0u64;
    for y in y0..(y0 + h).min(frame.height) {
        for x in x0..(x0 + w).min(frame.width) {
            let p = frame.pixel_rgba(x, y);
            sr += p[0] as u64;
            sg += p[1] as u64;
            sb += p[2] as u64;
            count += 1;
        }
    }
    if count == 0 {
        return [0, 0, 0];
    }
    [(sr / count) as u8, (sg / count) as u8, (sb / count) as u8]
}

/// Renders full-resolution annotated screenshot into PNG bytes via gdk-pixbuf.
pub fn export_png_bytes(
    frame: &CapturedFrame,
    annotations: &[Annotation],
) -> Result<Vec<u8>, String> {
    let base = create_base_surface(frame)?;
    let w = frame.width as i32;
    let h = frame.height as i32;
    let mut out_surf = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h)
        .map_err(|e| format!("Cairo output surface: {e}"))?;
    {
        let cr = cairo::Context::new(&out_surf).map_err(|e| format!("Cairo context: {e}"))?;
        render_annotated(&cr, &base, frame, annotations, None);
    }
    out_surf.flush();
    let stride = out_surf.stride() as usize;
    let data = out_surf
        .data()
        .map_err(|e| format!("Cairo surface data: {e}"))?;

    // Convert Cairo premultiplied ARgb32 (little-endian BGRA) back to straight RGBA8 for PNG
    let mut rgba = vec![0u8; (frame.width * frame.height * 4) as usize];
    for y in 0..(frame.height as usize) {
        let src_row = &data[y * stride..y * stride + (frame.width as usize) * 4];
        let dst_row = &mut rgba[y * (frame.width as usize) * 4..(y + 1) * (frame.width as usize) * 4];
        for x in 0..(frame.width as usize) {
            let s = &src_row[x * 4..x * 4 + 4];
            let d = &mut dst_row[x * 4..x * 4 + 4];
            #[cfg(target_endian = "little")]
            let (b, g, r, a) = (s[0], s[1], s[2], s[3]);
            #[cfg(target_endian = "big")]
            let (a, r, g, b) = (s[0], s[1], s[2], s[3]);
            if a == 255 {
                d[0] = r;
                d[1] = g;
                d[2] = b;
                d[3] = 255;
            } else if a == 0 {
                d[0] = 0;
                d[1] = 0;
                d[2] = 0;
                d[3] = 0;
            } else {
                let af = a as u16;
                d[0] = (((r as u16) * 255 + af / 2) / af).min(255) as u8;
                d[1] = (((g as u16) * 255 + af / 2) / af).min(255) as u8;
                d[2] = (((b as u16) * 255 + af / 2) / af).min(255) as u8;
                d[3] = a;
            }
        }
    }

    let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
        &gtk4::glib::Bytes::from_owned(rgba),
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        w,
        h,
        w * 4,
    );
    pixbuf
        .save_to_bufferv("png", &[])
        .map_err(|e| format!("PNG encode: {e}"))
}

pub fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let l = (max + min) * 0.5;
    let s = if d == 0.0 {
        0.0
    } else {
        d / (1.0 - (2.0 * l - 1.0).abs())
    };
    let h = if d == 0.0 {
        0.0
    } else if (max - rf).abs() < f64::EPSILON {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max - gf).abs() < f64::EPSILON {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    (
        h.round() as u16 % 360,
        (s * 100.0).round() as u8,
        (l * 100.0).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversions_and_png_export_work() {
        assert_eq!(rgb_to_hex(0x8c, 0xb4, 0xe8), "#8CB4E8");
        assert_eq!(rgb_to_hsl(255, 0, 0), (0, 100, 50));
        assert_eq!(rgb_to_hsl(0, 255, 0), (120, 100, 50));

        let frame = CapturedFrame {
            width: 32,
            height: 32,
            rgba: vec![120u8; 32 * 32 * 4],
            output_name: "test".into(),
            logical_width: 32.0,
            logical_height: 32.0,
        };
        let png = export_png_bytes(
            &frame,
            &[
                Annotation::Rect {
                    x0: 4.0,
                    y0: 4.0,
                    x1: 24.0,
                    y1: 24.0,
                    color: RgbaColor::new(1.0, 0.2, 0.2, 1.0),
                    width: 2.0,
                },
                Annotation::Blur {
                    x0: 8.0,
                    y0: 8.0,
                    x1: 20.0,
                    y1: 20.0,
                    block_size: 6,
                },
            ],
        )
        .unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
