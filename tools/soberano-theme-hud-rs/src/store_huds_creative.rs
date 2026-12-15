//! Dedicated Cairo HUD instruments for the 12 reference & original creative Store themes.
//! All palettes remain 100% Matugen-adaptive via `st.accent`, `st.fg`, and `st.err`.

use gtk4::cairo;
use gtk4::glib;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::creative_fx;
use crate::store_huds::{draw_sparkline, draw_text_centered, draw_text_right, rounded_rect};
use crate::{draw_text, HudState};

fn hi_col(st: &HudState) -> (f64, f64, f64) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg, fb) = st.fg;
    (ar * 0.55 + fr * 0.45, ag * 0.55 + fg * 0.45, ab * 0.55 + fb * 0.45)
}

// ============================================================================
// 1. Ink Notebook Marginalia & Sketch Card (`ref0.webp` spirit)
// ============================================================================
pub fn draw_ink_marginalia(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let ph = (h - 14.0).max(48.0);
    let py = 4.0;

    // Hard 3px ink drop-shadow box helper mimicking hand-drawn marker tabs
    let draw_sketch_box = |bx: f64, by: f64, bw: f64, bh: f64| {
        cr.set_source_rgba(ar, ag, ab, 0.86);
        rounded_rect(cr, bx + 3.0, by + 3.0, bw, bh, 5.0);
        let _ = cr.fill();

        rounded_rect(cr, bx, by, bw, bh, 5.0);
        cr.set_source_rgba(0.068, 0.072, 0.086, 0.92);
        let _ = cr.fill();

        rounded_rect(cr, bx, by, bw, bh, 5.0);
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.94);
        cr.set_line_width(1.6);
        let _ = cr.stroke();
    };

    // Left Sketch Index Tab
    let lw = 250.0_f64.min((w - 80.0) * 0.36);
    draw_sketch_box(14.0, py, lw, ph);
    draw_text(
        cr,
        26.0,
        py + 21.0,
        &format!("PG.{:02}  //  SKETCH", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.6,
        true,
        true,
    );
    let focus = if st.has_win { st.win_class.to_uppercase() } else { "NOTEBOOK".into() };
    let sf: String = focus.chars().take(18).collect();
    draw_text(cr, 26.0, py + 38.0, &sf, fr, fg_c, fb, 0.82, 7.6, false, true);

    // Right Ruled Telemetry Index Card
    let rw = 310.0_f64.min((w - 80.0) * 0.42);
    let rx = w - rw - 16.0;
    draw_sketch_box(rx, py, rw, ph);
    draw_text(
        cr,
        rx + 12.0,
        py + 19.0,
        &format!("CPU {:02.0}%  ·  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        hi.0,
        hi.1,
        hi.2,
        0.95,
        8.2,
        true,
        true,
    );
    draw_sparkline(cr, rx + 12.0, py + 23.0, rw - 24.0, ph - 29.0, &st.cpu_hist, st.accent, hi);
}

// ============================================================================
// 2. 80s Analog Cassette Twin-Reel Deck (`ref1.webp` spirit)
// ============================================================================
pub fn draw_cassette_deck(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Left Animated Twin-Spool Compact Cassette Window
    let cw = 186.0;
    let ch = (h - 10.0).max(40.0);
    let cy = 4.0;
    rounded_rect(cr, 14.0, cy, cw, ch, 4.0);
    cr.set_source_rgba(0.052, 0.044, 0.036, 0.88);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.72);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    let spin = st.tick_seq as f64 * 0.45 + st.audio_bands[1] * 1.4;
    for &rcx in &[44.0_f64, 152.0_f64] {
        let rcy = cy + ch * 0.5;
        let rr = 13.5;
        cr.new_path();
        cr.set_source_rgba(ar, ag, ab, 0.24);
        cr.arc(rcx, rcy, rr, 0.0, TAU);
        let _ = cr.fill();
        cr.new_path();
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.88);
        cr.set_line_width(1.2);
        cr.arc(rcx, rcy, rr, 0.0, TAU);
        let _ = cr.stroke();
        // 3 rotating sprocket spokes
        for k in 0..3 {
            let a = spin + k as f64 * (TAU / 3.0);
            cr.move_to(rcx + 3.0 * a.cos(), rcy + 3.0 * a.sin());
            cr.line_to(rcx + (rr - 2.0) * a.cos(), rcy + (rr - 2.0) * a.sin());
            let _ = cr.stroke();
        }
    }
    // Magnetic tape level window between reels
    draw_text_centered(cr, 98.0, cy + 19.0, "C-80 TAPE", ar, ag, ab, 0.90, 7.0, true, true);
    draw_text_centered(cr, 98.0, cy + 33.0, &format!("{:02.0}% LOAD", st.cpu_pct), fr, fg_c, fb, 0.86, 7.0, false, true);

    // Center Vintage Metadata Ribbon (`HYPR ~ fita cassete // 80s`)
    let mw = (w - 240.0).clamp(180.0, 380.0);
    let mx = ((w - mw) * 0.5).max(216.0);
    rounded_rect(cr, mx, cy + 8.0, mw, ch - 14.0, 3.0);
    cr.set_source_rgba(0.052, 0.044, 0.036, 0.78);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.42);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    let focus = if st.has_win {
        st.win_class.to_lowercase()
    } else {
        "fita cassete // 80s".to_string()
    };
    let line = format!("HYPR ~ {}", focus.chars().take(24).collect::<String>());
    draw_text_centered(cr, mx + mw * 0.5, cy + ch * 0.5 + 5.0, &line, hi.0, hi.1, hi.2, 0.92, 8.4, false, true);
}

// ============================================================================
// 3. CAD Top Schematic Breadcrumb & Vernier Rule (`ref2.webp` spirit)
// ============================================================================
pub fn draw_cad_schematic(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    cr.set_source_rgba(0.024, 0.042, 0.088, 0.88);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Fine drafting vernier graduation ticks along bottom edge of top rule
    for step in (0..w as i32).step_by(12) {
        let major = step % 60 == 0;
        cr.set_source_rgba(ar, ag, ab, if major { 0.62 } else { 0.22 });
        cr.set_line_width(0.8);
        let th = if major { 6.0 } else { 3.0 };
        cr.move_to(step as f64 + 0.5, h - th);
        cr.line_to(step as f64 + 0.5, h);
        let _ = cr.stroke();
    }
    cr.set_source_rgba(ar, ag, ab, 0.72);
    cr.set_line_width(1.2);
    cr.move_to(0.0, h - 0.6);
    cr.line_to(w, h - 0.6);
    let _ = cr.stroke();

    let geo = if st.has_win {
        format!(
            "OBJ: {}  [{:.0},{:.0} : {}×{}]",
            st.win_class.to_uppercase().chars().take(16).collect::<String>(),
            st.win_x,
            st.win_y,
            st.win_w,
            st.win_h
        )
    } else {
        format!(
            "SHEET A0  //  VIEWPORT {}×{} @ {}Hz",
            st.mon_w.round() as i64,
            st.mon_h.round() as i64,
            st.mon_hz
        )
    };
    draw_text(cr, 16.0, 19.0, "CAD-REV.07", hi.0, hi.1, hi.2, 0.96, 8.2, true, true);
    draw_text_centered(cr, w * 0.5, 19.0, &geo, fr, fg_c, fb, 0.88, 8.0, true, true);
    draw_text_right(
        cr,
        w - 16.0,
        19.0,
        &format!("LOAD {}  ·  MEM {:.1}G", st.load_1m, st.ram_used_g),
        hi.0,
        hi.1,
        hi.2,
        0.92,
        8.0,
        true,
        true,
    );
}

// ============================================================================
// 4. Orbital Orrery Kepler Astrolabe Dial (Vortex Astro — Bottom-Right)
// ============================================================================
pub fn draw_orbital_orrery(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    rounded_rect(cr, 1.5, 1.5, w - 3.0, h - 3.0, 12.0);
    cr.set_source_rgba(0.025, 0.028, 0.048, 0.84);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.48);
    cr.set_line_width(1.1);
    let _ = cr.stroke();

    // Right half: Rotating Keplerian 3-Ring Orrery Dial
    let cx = w - 68.0;
    let cy = h * 0.5;
    let sec = st.tick_seq as f64 * 0.35;

    for (rad, spd, tilt, col) in [
        (46.0, 0.4, 0.25, st.accent),
        (34.0, -0.75, -0.45, hi),
        (22.0, 1.2, 0.10, st.fg),
    ] {
        cr.new_path();
        cr.set_source_rgba(col.0, col.1, col.2, 0.36);
        cr.set_line_width(1.0);
        cr.arc(cx, cy, rad, 0.0, TAU);
        let _ = cr.stroke();
        let ang = sec * spd + tilt;
        let px = cx + rad * ang.cos();
        let py = cy + rad * ang.sin();
        cr.new_path();
        cr.set_source_rgba(col.0, col.1, col.2, 0.96);
        cr.arc(px, py, 3.0, 0.0, TAU);
        let _ = cr.fill();
    }
    // Central event-horizon eclipse core
    cr.new_path();
    cr.set_source_rgba(0.01, 0.01, 0.02, 0.95);
    cr.arc(cx, cy, 12.0, 0.0, TAU);
    let _ = cr.fill();
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.set_line_width(1.5);
    cr.arc(cx, cy, 12.0, 0.0, TAU);
    let _ = cr.stroke();

    // Left Ephemeris Readout Column
    draw_text(cr, 14.0, 26.0, "KEPLER // ORBIT", ar, ag, ab, 0.92, 7.6, true, true);
    draw_text(cr, 14.0, 50.0, &format!("CPU {:02.0}%", st.cpu_pct), hi.0, hi.1, hi.2, 0.96, 11.5, true, true);
    draw_text(
        cr,
        14.0,
        72.0,
        &format!("MEM {:.1}/{:.0}G", st.ram_used_g, st.ram_total_g),
        fr,
        fg_c,
        fb,
        0.86,
        8.2,
        false,
        true,
    );
    draw_text(
        cr,
        14.0,
        92.0,
        &format!("NET ↓{}", creative_fx::format_rate_compact(st.net_rx_kbps)),
        fr,
        fg_c,
        fb,
        0.82,
        8.0,
        false,
        true,
    );
    draw_text(cr, 14.0, h - 16.0, &format!("EPOCH {}", st.uptime), ar, ag, ab, 0.80, 7.4, true, true);
}

// ============================================================================
// 5. Constructivist Bauhaus Kinetic Poster Card (Top-Right)
// ============================================================================
pub fn draw_bauhaus_poster(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    cr.set_source_rgba(0.055, 0.052, 0.048, 0.92);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.set_line_width(2.0);
    cr.rectangle(1.0, 1.0, w - 2.0, h - 2.0);
    let _ = cr.stroke();

    // Thick primary geometric triad: Circle (CPU), Square Bar (RAM), Triangle (WS)
    let cpu_f = (st.cpu_pct / 100.0).clamp(0.08, 1.0);
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.08, 1.0);

    // 1. Bauhaus Bold Arc Sector Circle
    let cx = 42.0;
    let cy = 44.0;
    cr.new_path();
    cr.set_source_rgba(fr, fg_c, fb, 0.14);
    cr.arc(cx, cy, 24.0, 0.0, TAU);
    let _ = cr.fill();
    cr.new_path();
    cr.move_to(cx, cy);
    cr.arc(cx, cy, 24.0, -FRAC_PI_2, -FRAC_PI_2 + cpu_f * TAU);
    cr.close_path();
    cr.set_source_rgba(ar, ag, ab, 0.92);
    let _ = cr.fill();
    draw_text_centered(cr, cx, 84.0, &format!("{:02.0}% CPU", st.cpu_pct), hi.0, hi.1, hi.2, 0.94, 7.5, true, true);

    // 2. Constructivist Triangle + Vertical Divider
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.72);
    cr.set_line_width(2.0);
    cr.move_to(84.0, 12.0);
    cr.line_to(84.0, h - 12.0);
    let _ = cr.stroke();

    cr.move_to(102.0, 68.0);
    cr.line_to(122.0, 24.0);
    cr.line_to(142.0, 68.0);
    cr.close_path();
    cr.set_source_rgba(st.err.0, st.err.1, st.err.2, 0.86);
    let _ = cr.fill();
    draw_text_centered(
        cr,
        122.0,
        84.0,
        &format!("SEC {:02}", st.active_ws.max(1)),
        fr,
        fg_c,
        fb,
        0.92,
        7.5,
        true,
        true,
    );

    // 3. Monolithic Square RAM Pillar + Clock
    let (hh, mm, _) = glib::DateTime::now_local()
        .map(|dt| (dt.hour(), dt.minute(), dt.second()))
        .unwrap_or((0, 0, 0));
    draw_text(cr, 158.0, 38.0, &format!("{hh:02}:{mm:02}"), hi.0, hi.1, hi.2, 0.98, 17.5, true, false);
    cr.set_source_rgba(fr, fg_c, fb, 0.16);
    cr.rectangle(158.0, 52.0, 82.0, 16.0);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.92);
    cr.rectangle(158.0, 52.0, 82.0 * ram_f, 16.0);
    let _ = cr.fill();
    draw_text(
        cr,
        158.0,
        84.0,
        &format!("MEM {:.1}G", st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.88,
        7.5,
        true,
        true,
    );
}

// ============================================================================
// 6. Akira Superbike RPM & Boost Tachometer (Top-Left)
// ============================================================================
pub fn draw_tachometer_arc(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Chamfered anime speed casing
    let cut = 14.0;
    cr.move_to(0.0, 0.0);
    cr.line_to(w - cut, 0.0);
    cr.line_to(w, cut);
    cr.line_to(w, h);
    cr.line_to(cut, h);
    cr.line_to(0.0, h - cut);
    cr.close_path();
    cr.set_source_rgba(0.032, 0.030, 0.058, 0.88);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.set_line_width(1.6);
    let _ = cr.stroke();

    // 14-segment 190° tach arc on left
    let cx = 56.0;
    let cy = 62.0;
    let r = 40.0;
    let rpm_frac = ((st.cpu_pct * 0.7 + st.audio_bands[2] * 30.0) / 100.0).clamp(0.06, 1.0);
    let segs = 14;
    let lit = (rpm_frac * segs as f64).ceil() as usize;
    for i in 0..segs {
        let a0 = PI * 0.92 + (i as f64 / segs as f64) * PI * 1.16;
        let a1 = a0 + 0.12;
        if i < lit {
            if i >= segs - 3 {
                cr.set_source_rgba(st.err.0, st.err.1, st.err.2, 0.96);
            } else {
                cr.set_source_rgba(ar, ag, ab, 0.95);
            }
        } else {
            cr.set_source_rgba(fr, fg_c, fb, 0.16);
        }
        cr.set_line_width(6.5);
        cr.new_path();
        cr.arc(cx, cy, r, a0, a1);
        let _ = cr.stroke();
    }
    // Sweeping tach needle
    let n_ang = PI * 0.92 + rpm_frac * PI * 1.16;
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.98);
    cr.set_line_width(2.0);
    cr.move_to(cx, cy);
    cr.line_to(cx + (r - 6.0) * n_ang.cos(), cy + (r - 6.0) * n_ang.sin());
    let _ = cr.stroke();
    draw_text_centered(cr, cx, cy + 16.0, &format!("G{:02}", st.active_ws.max(1)), hi.0, hi.1, hi.2, 0.96, 10.5, true, true);

    draw_text(cr, 114.0, 26.0, "NEO-TOKYO // ECU", ar, ag, ab, 0.90, 7.6, true, true);
    draw_text(
        cr,
        114.0,
        48.0,
        &format!("CPU {:02.0}%", st.cpu_pct),
        hi.0,
        hi.1,
        hi.2,
        0.98,
        11.2,
        true,
        true,
    );
    draw_text(
        cr,
        114.0,
        68.0,
        &format!("NET ↓{}", creative_fx::format_rate_compact(st.net_rx_kbps)),
        fr,
        fg_c,
        fb,
        0.86,
        8.2,
        false,
        true,
    );
    draw_text(cr, 114.0, 84.0, &format!("MEM {:.1}G", st.ram_used_g), ar, ag, ab, 0.86, 8.0, true, true);
}

// ============================================================================
// 7. Runic Monolith Engraved Basalt Pillar (Valkyrie Nord — Left Center)
// ============================================================================
pub fn draw_runic_monolith(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Tapered monolithic basalt stone slab
    cr.move_to(8.0, 4.0);
    cr.line_to(w - 8.0, 4.0);
    cr.line_to(w - 2.0, 22.0);
    cr.line_to(w - 2.0, h - 22.0);
    cr.line_to(w - 8.0, h - 4.0);
    cr.line_to(8.0, h - 4.0);
    cr.line_to(2.0, h - 22.0);
    cr.line_to(2.0, 22.0);
    cr.close_path();
    cr.set_source_rgba(0.034, 0.040, 0.050, 0.88);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.72);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    let cx = w * 0.5;
    // Top Engraved 8-Spoke Nordic Compass Seal
    let cy = 42.0;
    let cr_r = 18.0;
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.52);
    cr.set_line_width(1.0);
    cr.arc(cx, cy, cr_r, 0.0, TAU);
    let _ = cr.stroke();
    for k in 0..8 {
        let a = k as f64 * (TAU / 8.0) + st.tick_seq as f64 * 0.05;
        cr.move_to(cx, cy);
        cr.line_to(cx + cr_r * a.cos(), cy + cr_r * a.sin());
    }
    let _ = cr.stroke();

    // Central Vertical Twin Engraved Rune Load Bars
    let col_h = 128.0;
    let y0 = 76.0;
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.05, 1.0);
    let cpu_f = (st.cpu_pct / 100.0).clamp(0.05, 1.0);
    for &(bx, frac, col) in &[(cx - 11.0, cpu_f, st.accent), (cx + 5.0, ram_f, hi)] {
        cr.set_source_rgba(fr, fg_c, fb, 0.14);
        cr.rectangle(bx, y0, 6.0, col_h);
        let _ = cr.fill();
        let fh = col_h * frac;
        cr.set_source_rgba(col.0, col.1, col.2, 0.90);
        cr.rectangle(bx, y0 + col_h - fh, 6.0, fh);
        let _ = cr.fill();
    }

    draw_text_centered(cr, cx, y0 + col_h + 18.0, &format!("{:02.0}%", st.cpu_pct), hi.0, hi.1, hi.2, 0.95, 8.2, true, true);
    draw_text_centered(cr, cx, y0 + col_h + 32.0, &format!("{:.1}G", st.ram_used_g), fr, fg_c, fb, 0.80, 7.4, false, true);
    let ws = st.active_ws.max(1);
    draw_text_centered(cr, cx, h - 22.0, &format!("ᚦ{ws}"), ar, ag, ab, 0.92, 11.0, true, false);
}

// ============================================================================
// 8. Analog CRT Phosphor Dual-Trace Oscilloscope (Amber Oscilloscope — BR)
// ============================================================================
pub fn draw_crt_waveform(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    rounded_rect(cr, 1.5, 1.5, w - 3.0, h - 3.0, 8.0);
    cr.set_source_rgba(0.036, 0.032, 0.022, 0.90);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.70);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    // Recessed CRT Screen Graticule Box on Left (132x76)
    let sx = 10.0;
    let sy = 10.0;
    let sw = 132.0;
    let sh = h - 20.0;
    rounded_rect(cr, sx, sy, sw, sh, 6.0);
    cr.set_source_rgba(0.015, 0.012, 0.008, 0.95);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.25);
    cr.set_line_width(0.6);
    for gx in 1..6 {
        let px = sx + gx as f64 * (sw / 6.0);
        cr.move_to(px, sy);
        cr.line_to(px, sy + sh);
    }
    for gy in 1..4 {
        let py = sy + gy as f64 * (sh / 4.0);
        cr.move_to(sx, py);
        cr.line_to(sx + sw, py);
    }
    let _ = cr.stroke();

    // Real-time Lissajous / Harmonic Phosphor Beam inside CRT Screen
    let cx = sx + sw * 0.5;
    let cy = sy + sh * 0.5;
    let phase = st.tick_seq as f64 * 0.42;
    let amp = (0.35 + (st.cpu_pct / 100.0) * 0.40 + st.audio_bands[1] * 0.25).clamp(0.25, 0.95);
    cr.new_path();
    for i in 0..=80 {
        let t = (i as f64 / 80.0) * TAU;
        let lx = cx + (sw * 0.42 * amp) * (2.0 * t + phase).sin();
        let ly = cy + (sh * 0.38 * amp) * (3.0 * t).sin();
        if i == 0 { cr.move_to(lx, ly); } else { cr.line_to(lx, ly); }
    }
    cr.set_source_rgba(ar, ag, ab, 0.94);
    cr.set_line_width(1.6);
    let _ = cr.stroke();

    // Right Telemetry Control Knobs & Readout
    let rx = sx + sw + 12.0;
    draw_text(cr, rx, 24.0, "CRT-LAB // XY", ar, ag, ab, 0.92, 7.6, true, true);
    draw_text(cr, rx, 44.0, &format!("CH1 {:02.0}%", st.cpu_pct), hi.0, hi.1, hi.2, 0.96, 9.2, true, true);
    draw_text(cr, rx, 62.0, &format!("CH2 {:.1}G", st.ram_used_g), fr, fg_c, fb, 0.86, 8.6, false, true);
    draw_text(
        cr,
        rx,
        80.0,
        &format!("SYNC {}Hz", st.mon_hz),
        ar,
        ag,
        ab,
        0.82,
        7.6,
        true,
        true,
    );
}

// ============================================================================
// 9. Art-Nouveau Botanical Arch Filigree Card (Top-Right)
// ============================================================================
pub fn draw_herbarium_arch(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    rounded_rect(cr, 1.5, 1.5, w - 3.0, h - 3.0, 18.0);
    cr.set_source_rgba(0.022, 0.044, 0.036, 0.84);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.62);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Decorative curved double arch motif in left frame
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.55);
    cr.set_line_width(1.1);
    cr.arc(40.0, 56.0, 22.0, PI, TAU);
    let _ = cr.stroke();
    draw_text_centered(cr, 40.0, 58.0, &format!("V{:02}", st.active_ws.max(1)), hi.0, hi.1, hi.2, 0.96, 10.5, true, false);

    // Organic stem telemetry bars on right
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.05, 1.0);
    let cpu_f = (st.cpu_pct / 100.0).clamp(0.05, 1.0);
    draw_text(cr, 78.0, 26.0, "HERBARIUM // FLORA", ar, ag, ab, 0.90, 7.4, true, false);

    for (idx, (lbl, val, frac)) in [
        ("VITAL", format!("{:02.0}%", st.cpu_pct), cpu_f),
        ("CANOPY", format!("{:.1}G", st.ram_used_g), ram_f),
    ]
    .iter()
    .enumerate()
    {
        let yy = 44.0 + idx as f64 * 22.0;
        draw_text(cr, 78.0, yy, lbl, fr, fg_c, fb, 0.84, 7.2, false, true);
        rounded_rect(cr, 126.0, yy - 7.0, 68.0, 6.0, 3.0);
        cr.set_source_rgba(fr, fg_c, fb, 0.14);
        let _ = cr.fill();
        rounded_rect(cr, 126.0, yy - 7.0, (68.0 * frac).max(5.0), 6.0, 3.0);
        cr.set_source_rgba(ar, ag, ab, 0.90);
        let _ = cr.fill();
        draw_text_right(cr, w - 12.0, yy, val, hi.0, hi.1, hi.2, 0.94, 7.8, true, true);
    }
}

// ============================================================================
// 10. Magma Foundry Smelter Crucible Pressure Pod (Top-Right)
// ============================================================================
pub fn draw_foundry_crucible(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Chamfered heavy basalt crucible frame
    let cut = 12.0;
    cr.move_to(cut, 1.0);
    cr.line_to(w - 1.0, 1.0);
    cr.line_to(w - 1.0, h - cut);
    cr.line_to(w - cut, h - 1.0);
    cr.line_to(1.0, h - 1.0);
    cr.line_to(1.0, cut);
    cr.close_path();
    cr.set_source_rgba(0.044, 0.028, 0.022, 0.90);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.78);
    cr.set_line_width(1.4);
    let _ = cr.stroke();

    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "HOT".into());
    draw_text(cr, 14.0, 22.0, &format!("FOUNDRY // THERM {t_s}"), hi.0, hi.1, hi.2, 0.95, 8.0, true, true);
    draw_text_right(cr, w - 14.0, 22.0, &format!("L {}", st.load_1m), ar, ag, ab, 0.90, 8.0, true, true);

    // Twin Molten Ingot Load Bars (10 beveled ingots each)
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.05, 1.0);
    for (row, (lbl, frac, txt)) in [
        ("SMELT", st.cpu_pct / 100.0, format!("{:02.0}%", st.cpu_pct)),
        ("SLAG", ram_f, format!("{:.1}G", st.ram_used_g)),
    ]
    .iter()
    .enumerate()
    {
        let ry = 36.0 + row as f64 * 22.0;
        draw_text(cr, 14.0, ry + 10.0, lbl, fr, fg_c, fb, 0.80, 7.2, true, true);
        let x0 = 58.0;
        let step = (w - 118.0) / 10.0;
        let lit = (frac * 10.0).ceil() as usize;
        for i in 0..10 {
            let ix = x0 + i as f64 * step;
            if i < lit {
                cr.set_source_rgba(ar, ag, ab, 0.94);
            } else {
                cr.set_source_rgba(fr, fg_c, fb, 0.14);
            }
            cr.rectangle(ix, ry + 1.0, (step - 3.0).max(3.0), 10.0);
            let _ = cr.fill();
        }
        draw_text_right(cr, w - 12.0, ry + 10.0, txt, hi.0, hi.1, hi.2, 0.94, 7.8, true, true);
    }
}

// ============================================================================
// 11. Arctic Sonar Sub-Glacial Hydrophone Acoustic Ribbon (Full Bottom Edge)
// ============================================================================
pub fn draw_hydrophone_strip(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    cr.set_source_rgba(0.014, 0.032, 0.062, 0.88);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.65);
    cr.set_line_width(1.1);
    cr.move_to(0.0, 0.6);
    cr.line_to(w, 0.6);
    let _ = cr.stroke();

    draw_text(
        cr,
        16.0,
        21.0,
        &format!("HYDROPHONE // DEPTH {:02}  ·  CPU {:02.0}%", st.active_ws.max(1), st.cpu_pct),
        hi.0,
        hi.1,
        hi.2,
        0.92,
        8.0,
        true,
        true,
    );

    // Centered Symmetric 28-Bar Sub-Glacial Acoustic Waterfall Wave
    let cx = w * 0.5;
    let max_h = h - 10.0;
    for i in 0..14 {
        let band = st.audio_bands[i].clamp(0.0, 1.0);
        let idle = 0.14 + 0.10 * ((i as f64 * 0.7 + st.tick_seq as f64 * 0.45).sin().abs());
        let bh = (band.max(idle) * max_h).clamp(3.0, max_h);
        let off = 4.0 + i as f64 * 7.0;
        cr.set_source_rgba(ar, ag, ab, if band > 0.04 { 0.92 } else { 0.44 });
        cr.rectangle(cx + off, (h - bh) * 0.5, 4.0, bh);
        cr.rectangle(cx - off - 4.0, (h - bh) * 0.5, 4.0, bh);
        let _ = cr.fill();
    }

    draw_text_right(
        cr,
        w - 16.0,
        21.0,
        &format!(
            "MEM {:.1}/{:.0}G  ·  NET ↓{}  ·  UP {}",
            st.ram_used_g,
            st.ram_total_g,
            creative_fx::format_rate_compact(st.net_rx_kbps),
            st.uptime
        ),
        fr,
        fg_c,
        fb,
        0.88,
        7.8,
        true,
        true,
    );
}

// ============================================================================
// 12. Velvet Vinyl Audiophile Spinning Platter Plinth (Top-Left)
// ============================================================================
pub fn draw_vinyl_plinth(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    rounded_rect(cr, 1.5, 1.5, w - 3.0, h - 3.0, 8.0);
    cr.set_source_rgba(0.042, 0.028, 0.032, 0.88);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.58);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Miniature Spinning 12" Vinyl Platter + Strobe Rim & Pivoted Tonearm
    let cx = 44.0;
    let cy = h * 0.5;
    let vr = 30.0;
    cr.new_path();
    cr.set_source_rgba(0.015, 0.012, 0.016, 0.96);
    cr.arc(cx, cy, vr, 0.0, TAU);
    let _ = cr.fill();
    cr.set_source_rgba(fr, fg_c, fb, 0.16);
    cr.set_line_width(0.8);
    cr.arc(cx, cy, vr - 6.0, 0.0, TAU);
    let _ = cr.stroke();
    cr.arc(cx, cy, vr - 12.0, 0.0, TAU);
    let _ = cr.stroke();

    // Spinning specular label notch
    let spin = st.tick_seq as f64 * 0.52 + st.audio_bands[0] * 1.8;
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.arc(cx, cy, 10.0, 0.0, TAU);
    let _ = cr.fill();
    cr.set_source_rgba(0.04, 0.03, 0.03, 0.96);
    cr.arc(cx, cy, 2.5, 0.0, TAU);
    let _ = cr.fill();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.90);
    cr.set_line_width(1.6);
    cr.arc(cx, cy, vr - 3.0, spin, spin + 0.65);
    let _ = cr.stroke();

    // Sleek angled tonearm resting on right shoulder of platter
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.92);
    cr.set_line_width(1.8);
    cr.move_to(cx + vr + 4.0, 14.0);
    cr.line_to(cx + vr - 3.0, cy + 8.0);
    cr.line_to(cx + vr - 12.0, cy + 16.0);
    let _ = cr.stroke();

    draw_text(cr, 92.0, 26.0, "HI-FI // 33⅓ RPM", ar, ag, ab, 0.92, 7.6, true, false);
    draw_text(
        cr,
        92.0,
        47.0,
        &format!("CPU {:02.0}%  ·  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        hi.0,
        hi.1,
        hi.2,
        0.95,
        8.2,
        true,
        true,
    );
    let label = if st.has_win { st.win_class.to_uppercase() } else { "WARM TUBE".into() };
    let short_l: String = label.chars().take(16).collect();
    draw_text(cr, 92.0, 67.0, &format!("TRACK // {short_l}"), fr, fg_c, fb, 0.82, 7.4, false, true);
}
