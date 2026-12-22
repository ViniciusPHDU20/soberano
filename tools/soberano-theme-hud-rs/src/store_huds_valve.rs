//! Dedicated Layer::Bottom Cairo HUD instruments for the 6 Valve-inspired Soberano Store themes.
//! Designed strictly as atmospheric desktop readouts (`Layer::Bottom`, `exclusive_zone = 0`):
//! opened windows sit naturally above them, and fullscreen suppresses rendering.
//! All palettes adapt dynamically via Matugen (`st.accent`, `st.fg`, `st.err`, `st.bg`).

use gtk4::cairo;
use gtk4::glib;
use std::f64::consts::{PI, TAU};

use crate::creative_fx;
use crate::store_huds::{draw_radial_gauge, draw_text_centered, draw_text_right, rounded_rect};
use crate::{adaptive_hud_bg, draw_text, HudState};

fn hi_col(st: &HudState) -> (f64, f64, f64) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg, fb) = st.fg;
    (ar * 0.55 + fr * 0.45, ag * 0.55 + fg * 0.45, ab * 0.55 + fb * 0.45)
}

// ============================================================================
// 1. Combine Citadel Overwatch Tag (Half-Life 2 — City 17)
//    286x58 Bottom-Right desktop bracket placard (`file (3).enc` spirit).
// ============================================================================
pub fn draw_combine_citadel(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(40.0);

    rounded_rect(cr, bx, by, bw, bh, 2.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.86);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();

    // Overwatch left/right heavy structural brackets
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.set_line_width(2.0);
    cr.move_to(bx + 8.0, by);
    cr.line_to(bx, by);
    cr.line_to(bx, by + bh);
    cr.line_to(bx + 8.0, by + bh);
    cr.move_to(bx + bw - 8.0, by);
    cr.line_to(bx + bw, by);
    cr.line_to(bx + bw, by + bh);
    cr.line_to(bx + bw - 8.0, by + bh);
    let _ = cr.stroke();

    // Combine claw chevron mark
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.arc(bx + 18.0, by + bh * 0.5, 6.0, -PI * 0.72, PI * 0.72);
    let _ = cr.stroke();
    let pulse = 0.55 + 0.45 * ((st.tick_seq as f64) * 0.9).sin().abs();
    cr.set_source_rgba(ar, ag, ab, pulse);
    cr.arc(bx + 18.0, by + bh * 0.5, 2.4, 0.0, TAU);
    let _ = cr.fill();

    let (hh, mm, _ss) = glib::DateTime::now_local()
        .map(|dt| (dt.hour(), dt.minute(), dt.second()))
        .unwrap_or((0, 0, 0));

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    draw_text(
        cr,
        bx + 32.0,
        by + 20.0,
        &format!("CITY 17 // SECTOR {:02}", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.6,
        true,
        true,
    );
    draw_text_right(
        cr,
        bx + bw - 10.0,
        by + 20.0,
        &format!("{hh:02}:{mm:02}"),
        fr,
        fg_c,
        fb,
        0.90,
        8.6,
        true,
        true,
    );
    draw_text(
        cr,
        bx + 32.0,
        by + 38.0,
        &format!("CPU {:02.0}% · MEM {:.1}G · NET {rx_s}", st.cpu_pct, st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.74,
        7.6,
        false,
        true,
    );
}

// ============================================================================
// 2. Aperture Overgrown Chamber Card (Portal 2 — `file (4).enc` spirit)
//    268x68 Bottom-Right 5-glyph chamber test signboard + acoustic pulse.
// ============================================================================
pub fn draw_aperture_overgrown(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(46.0);

    rounded_rect(cr, bx, by, bw, bh, 3.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.86);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.34);
    cr.set_line_width(1.1);
    let _ = cr.stroke();

    // Aperture clean header line
    let num = format!("{:02}", st.active_ws.max(1));
    draw_text(cr, bx + 12.0, by + 24.0, &num, fr, fg_c, fb, 0.96, 15.0, true, true);
    draw_text(
        cr,
        bx + 44.0,
        by + 18.0,
        &format!("TEST CHAMBER // CPU {:02.0}%", st.cpu_pct),
        hi.0,
        hi.1,
        hi.2,
        0.92,
        8.2,
        true,
        true,
    );
    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "—".into());
    draw_text_right(
        cr,
        bx + bw - 12.0,
        by + 18.0,
        &t_s,
        ar,
        ag,
        ab,
        0.88,
        8.0,
        true,
        true,
    );

    // 5 tactile Aperture hazard squares (lit dynamically by load/audio)
    let active_tiles = [
        st.cpu_pct > 10.0,
        st.ram_used_g > 1.0,
        st.audio_peak > 0.05,
        st.net_rx_kbps > 5.0,
        st.has_win,
    ];
    for (i, lit) in active_tiles.iter().enumerate() {
        let tx = bx + 44.0 + i as f64 * 24.0;
        let ty = by + 28.0;
        rounded_rect(cr, tx, ty, 19.0, 19.0, 2.0);
        if *lit {
            cr.set_source_rgba(ar, ag, ab, 0.24);
            let _ = cr.fill();
            cr.set_source_rgba(ar, ag, ab, 0.88);
        } else {
            cr.set_source_rgba(fr, fg_c, fb, 0.06);
            let _ = cr.fill();
            cr.set_source_rgba(fr, fg_c, fb, 0.26);
        }
        cr.set_line_width(1.0);
        rounded_rect(cr, tx, ty, 19.0, 19.0, 2.0);
        let _ = cr.stroke();
    }

    // Dual blue/orange portal beacon pips on right side
    let pulse = 0.55 + 0.45 * ((st.tick_seq as f64) * 0.8).sin().abs();
    cr.set_source_rgba(ar, ag, ab, 0.90 * pulse);
    cr.arc(bx + bw - 34.0, by + 37.5, 4.5, 0.0, TAU);
    let _ = cr.stroke();
    cr.set_source_rgba(er, eg, eb, 0.90);
    cr.arc(bx + bw - 18.0, by + 37.5, 4.5, 0.0, TAU);
    let _ = cr.stroke();
}

// ============================================================================
// 3. Black Mesa HEV Mark IV Telemetry Block (Half-Life 1)
//    276x68 Bottom-Left ambient biosuit power/armor bar card.
// ============================================================================
pub fn draw_hev_biosuit(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(46.0);

    rounded_rect(cr, bx, by, bw, bh, 4.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.86);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.48);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Minimal Lambda insignia on left
    draw_text(cr, bx + 12.0, by + 38.0, "λ", ar, ag, ab, 0.96, 22.0, true, false);

    // HEV twin segmented gauges: SUIT (CPU) & PWR (RAM)
    let draw_hev_bar = |label: &str, pct: f64, y: f64| {
        draw_text(cr, bx + 40.0, y + 10.0, label, hi.0, hi.1, hi.2, 0.88, 7.8, true, true);
        let filled = ((pct / 100.0) * 10.0).round() as usize;
        for seg in 0..10 {
            let sx = bx + 84.0 + seg as f64 * 12.0;
            cr.set_source_rgba(ar, ag, ab, if seg < filled { 0.92 } else { 0.14 });
            cr.rectangle(sx, y + 1.0, 9.0, 10.0);
            let _ = cr.fill();
        }
        draw_text_right(
            cr,
            bx + bw - 12.0,
            y + 10.0,
            &format!("{:02.0}%", pct),
            fr,
            fg_c,
            fb,
            0.94,
            8.2,
            true,
            true,
        );
    };

    let ram_pct = if st.ram_total_g > 0.1 {
        (st.ram_used_g / st.ram_total_g * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    draw_hev_bar("SUIT", st.cpu_pct, by + 13.0);
    draw_hev_bar("PWR", ram_pct, by + 34.0);
}

// ============================================================================
// 4. Counter-Strike Tactical Radar Reticle (Top-Left 236x84)
//    Clean rotating azimuth ring + compact RX/TX & CPU vector readout.
// ============================================================================
pub fn draw_cs_tactical(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(52.0);

    rounded_rect(cr, bx, by, bw, bh, 4.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.84);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.36);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Circular miniature tactical radar
    let cx = bx + 38.0;
    let cy = by + bh * 0.5;
    let r = 24.0;
    cr.set_source_rgba(ar, ag, ab, 0.28);
    cr.set_line_width(1.0);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.stroke();
    cr.arc(cx, cy, r * 0.55, 0.0, TAU);
    let _ = cr.stroke();

    let sweep = creative_fx::sonar_sweep_deg(creative_fx::unix_secs_f64()).to_radians();
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.set_line_width(1.4);
    cr.move_to(cx, cy);
    cr.line_to(cx + r * sweep.cos(), cy + r * sweep.sin());
    let _ = cr.stroke();

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    let site = if st.active_ws % 2 == 1 { "SITE A" } else { "SITE B" };
    draw_text(
        cr,
        cx + 34.0,
        by + 24.0,
        &format!("{site} // WS {:02}", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.6,
        true,
        true,
    );
    draw_text(
        cr,
        cx + 34.0,
        by + 42.0,
        &format!("CPU {:02.0}% · MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.84,
        8.0,
        false,
        true,
    );
    draw_text(
        cr,
        cx + 34.0,
        by + 58.0,
        &format!("RX {rx_s} · {}HZ", st.mon_hz),
        ar,
        ag,
        ab,
        0.86,
        7.4,
        true,
        true,
    );
}

// ============================================================================
// 5. Ancient Battle — Twin Radiant/Dire Crystal Gauges (Dota 2)
//    264x70 Bottom-Right stone bezel card with symmetric gauges.
// ============================================================================
pub fn draw_ancient_battle(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(46.0);

    rounded_rect(cr, bx, by, bw, bh, 3.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.86);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.40);
    cr.set_line_width(1.1);
    let _ = cr.stroke();

    // Central Dota river-diagonal glyph
    let mx = bx + bw * 0.5;
    let my = by + bh * 0.5;
    cr.set_source_rgba(er, eg, eb, 0.86);
    cr.rectangle(mx - 10.0, my - 10.0, 20.0, 20.0);
    let _ = cr.stroke();
    cr.move_to(mx - 6.0, my - 6.0);
    cr.line_to(mx + 6.0, my + 6.0);
    let _ = cr.stroke();

    let ram_pct = if st.ram_total_g > 0.1 {
        (st.ram_used_g / st.ram_total_g).clamp(0.0, 1.0)
    } else {
        0.0
    };
    draw_radial_gauge(
        cr,
        bx + 46.0,
        my + 2.0,
        20.0,
        st.cpu_pct / 100.0,
        &format!("{:02.0}%", st.cpu_pct),
        "RADIANT",
        (ar, ag, ab),
        (fr, fg_c, fb),
    );
    draw_radial_gauge(
        cr,
        bx + bw - 46.0,
        my + 2.0,
        20.0,
        ram_pct,
        &format!("{:.1}G", st.ram_used_g),
        "DIRE",
        (er, eg, eb),
        (fr, fg_c, fb),
    );
}

// ============================================================================
// 6. Mann Co. Brass Boiler Pressure Dial (TF2 — Top-Right 256x74)
//    Vintage riveted workshop dial card.
// ============================================================================
pub fn draw_mannco_brass(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(46.0);

    rounded_rect(cr, bx, by, bw, bh, 4.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.88);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.56);
    cr.set_line_width(1.6);
    let _ = cr.stroke();

    // Corner industrial brass rivets
    cr.set_source_rgba(ar, ag, ab, 0.72);
    for (rx, ry) in [
        (bx + 7.0, by + 7.0),
        (bx + bw - 7.0, by + 7.0),
        (bx + 7.0, by + bh - 7.0),
        (bx + bw - 7.0, by + bh - 7.0),
    ] {
        cr.arc(rx, ry, 1.8, 0.0, TAU);
        let _ = cr.fill();
    }

    // Analog PSI needle dial on left
    let gx = bx + 38.0;
    let gy = by + bh * 0.5 + 4.0;
    let r = 20.0;
    cr.set_source_rgba(fr, fg_c, fb, 0.24);
    cr.set_line_width(2.0);
    cr.arc(gx, gy, r, PI, TAU);
    let _ = cr.stroke();
    let needle = PI + (st.cpu_pct.clamp(0.0, 100.0) / 100.0) * PI;
    cr.set_source_rgba(er, eg, eb, 0.94);
    cr.set_line_width(1.8);
    cr.move_to(gx, gy);
    cr.line_to(gx + (r - 2.0) * needle.cos(), gy + (r - 2.0) * needle.sin());
    let _ = cr.stroke();
    draw_text_centered(
        cr,
        gx,
        gy + 12.0,
        &format!("{:02.0} PSI", st.cpu_pct),
        hi.0,
        hi.1,
        hi.2,
        0.92,
        6.8,
        true,
        true,
    );

    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "WARM".into());
    draw_text(
        cr,
        bx + 72.0,
        by + 25.0,
        &format!("MANN CO. // CP-{:02}", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.6,
        true,
        true,
    );
    draw_text(
        cr,
        bx + 72.0,
        by + 44.0,
        &format!("STEAM {t_s} · MEM {:.1}G · UP {}", st.ram_used_g, st.uptime),
        fr,
        fg_c,
        fb,
        0.82,
        7.6,
        false,
        true,
    );
}
