//! Dedicated Cairo HUD instruments for the 8 Valve-inspired Soberano Store themes.
//! All palettes remain 100% Matugen-adaptive via `st.accent`, `st.fg`, and `st.err`.

use gtk4::cairo;
use gtk4::glib;
use std::f64::consts::{FRAC_PI_2, TAU};

use crate::creative_fx;
use crate::store_huds::{
    draw_radial_gauge, draw_sparkline, draw_text_centered, draw_text_right, rounded_rect,
};
use crate::{draw_text, HudState};

fn hi_col(st: &HudState) -> (f64, f64, f64) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg, fb) = st.fg;
    (ar * 0.55 + fr * 0.45, ag * 0.55 + fg * 0.45, ab * 0.55 + fb * 0.45)
}

// ============================================================================
// 1. Combine Citadel Overwatch Strip (City 17 — Half-Life 2)
//    Anchored Top+Bottom+Right (`exclusive_zone=0`): Top-Right compact bracket
//    telemetry strip + Bottom-Right micro City 17 sector tag.
// ============================================================================
pub fn draw_combine_citadel(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Top-Right Overwatch Telemetry Capsule (mirrored geometry to Left bar)
    let box_w = (w - 16.0).min(368.0);
    let box_h = 34.0;
    let bx = w - box_w - 12.0;
    let by = 10.0;

    rounded_rect(cr, bx, by, box_w, box_h, 2.0);
    cr.set_source_rgba(0.032, 0.042, 0.058, 0.86);
    let _ = cr.fill();

    // Accent left & right vertical Overwatch brackets
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.set_line_width(2.0);
    cr.move_to(bx + 6.0, by);
    cr.line_to(bx, by);
    cr.line_to(bx, by + box_h);
    cr.line_to(bx + 6.0, by + box_h);
    cr.move_to(bx + box_w - 6.0, by);
    cr.line_to(bx + box_w, by);
    cr.line_to(bx + box_w, by + box_h);
    cr.line_to(bx + box_w - 6.0, by + box_h);
    let _ = cr.stroke();

    // Status beacon pip
    let pulse = 0.55 + 0.45 * ((st.tick_seq as f64) * 0.9).sin().abs();
    cr.set_source_rgba(ar, ag, ab, pulse);
    cr.arc(bx + 14.0, by + box_h * 0.5, 3.0, 0.0, TAU);
    let _ = cr.fill();

    let (hh, mm, ss) = glib::DateTime::now_local()
        .map(|dt| (dt.hour(), dt.minute(), dt.second()))
        .unwrap_or((0, 0, 0));

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    let telem = format!(
        "CPU {:02.0}% · MEM {:.1}G · NET {}",
        st.cpu_pct, st.ram_used_g, rx_s
    );
    draw_text(cr, bx + 24.0, by + 21.0, &telem, hi.0, hi.1, hi.2, 0.94, 8.6, true, true);
    draw_text_right(
        cr,
        bx + box_w - 10.0,
        by + 21.0,
        &format!("{hh:02}:{mm:02}:{ss:02}"),
        fr,
        fg_c,
        fb,
        0.96,
        8.8,
        true,
        true,
    );

    // Bottom-Right Micro City-17 Tag (exact minimalist readout style)
    let tag_w = 276.0_f64.min(w - 16.0);
    let tx = w - tag_w - 14.0;
    let ty = h - 28.0;
    rounded_rect(cr, tx, ty, tag_w, 20.0, 2.0);
    cr.set_source_rgba(0.030, 0.036, 0.048, 0.72);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.36);
    cr.set_line_width(0.8);
    let _ = cr.stroke();

    let win_tag = if st.has_win && !st.fullscreen {
        st.win_class.to_uppercase().chars().take(12).collect::<String>()
    } else {
        format!("C17·SEC{:02}", st.active_ws.max(1))
    };
    let footer = format!(
        "{win_tag} • {}×{}@{}Hz",
        st.mon_w.round() as i64,
        st.mon_h.round() as i64,
        st.mon_hz
    );
    draw_text_centered(
        cr,
        tx + tag_w * 0.5,
        ty + 13.5,
        &footer,
        fr,
        fg_c,
        fb,
        0.86,
        7.8,
        true,
        true,
    );
}

// ============================================================================
// 2. Aperture Overgrown Chamber 07 Placard (Portal 2 Overgrown)
// ============================================================================
pub fn draw_aperture_overgrown(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Bottom-Left Test Chamber Signboard Card
    let lw = 336.0_f64.min((w - 60.0) * 0.44);
    let lh = (h - 10.0).max(66.0);
    let lx = 14.0;
    let ly = 4.0;

    rounded_rect(cr, lx, ly, lw, lh, 0.0);
    cr.set_source_rgba(0.045, 0.052, 0.044, 0.88);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.55);
    cr.set_line_width(1.2);
    cr.rectangle(lx, ly, lw, lh);
    let _ = cr.stroke();

    // Accent header block showing Test Chamber index (= active workspace)
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.rectangle(lx + 1.0, ly + 1.0, 58.0, lh - 2.0);
    let _ = cr.fill();
    draw_text_centered(
        cr,
        lx + 30.0,
        ly + 32.0,
        &format!("{:02}", st.active_ws.max(1)),
        0.05,
        0.06,
        0.05,
        0.96,
        21.0,
        true,
        false,
    );
    draw_text_centered(
        cr,
        lx + 30.0,
        ly + lh - 10.0,
        "CHAMBER",
        0.05,
        0.06,
        0.05,
        0.85,
        6.5,
        true,
        true,
    );

    // Chamber telemetry title + 5 test-element status icon tiles
    draw_text(
        cr,
        lx + 70.0,
        ly + 17.0,
        "APERTURE // SECTOR 7 OVERGROWN",
        hi.0,
        hi.1,
        hi.2,
        0.95,
        7.8,
        true,
        true,
    );
    let glyphs = [
        ("CUBE", (st.cpu_pct / 100.0).clamp(0.1, 1.0)),
        ("MEM", (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.1, 1.0)),
        ("NET", (st.net_rx_kbps.ln_1p() / 10.0).clamp(0.1, 1.0)),
        ("AUD", st.audio_bands[2].max(0.15)),
        ("SYNC", if st.has_win { 0.95 } else { 0.30 }),
    ];
    let tile_w = ((lw - 84.0) / 5.0).max(34.0);
    for (idx, (lbl, lvl)) in glyphs.iter().enumerate() {
        let tx = lx + 70.0 + idx as f64 * tile_w;
        let ty = ly + 25.0;
        let tw = tile_w - 5.0;
        let th = lh - 35.0;
        cr.set_source_rgba(fr, fg_c, fb, 0.08);
        cr.rectangle(tx, ty, tw, th);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.25 + lvl * 0.65);
        cr.rectangle(tx, ty + th * (1.0 - lvl), tw, th * lvl);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.45);
        cr.set_line_width(0.8);
        cr.rectangle(tx, ty, tw, th);
        let _ = cr.stroke();
        draw_text_centered(cr, tx + tw * 0.5, ty + th - 6.0, lbl, hi.0, hi.1, hi.2, 0.94, 6.8, true, true);
    }

    // Bottom-Right Aperture Personality Core Monitor
    let rw = 266.0_f64.min((w - 60.0) * 0.36);
    let rx = w - rw - 14.0;
    let ry = ly + 18.0;
    let rh = lh - 18.0;
    cr.set_source_rgba(0.042, 0.048, 0.042, 0.86);
    cr.rectangle(rx, ry, rw, rh);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.48);
    cr.set_line_width(1.1);
    cr.rectangle(rx, ry, rw, rh);
    let _ = cr.stroke();

    // Glowing optic core circle on left of right pod
    let ocx = rx + 24.0;
    let ocy = ry + rh * 0.5;
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.28);
    cr.arc(ocx, ocy, 12.0, 0.0, TAU);
    let _ = cr.fill();
    cr.new_path();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.92);
    cr.set_line_width(1.6);
    cr.arc(ocx, ocy, 10.0, 0.0, TAU);
    let _ = cr.stroke();
    let look_dx = ((st.tick_seq as f64) * 0.7).sin() * 2.5;
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.95);
    cr.arc(ocx + look_dx, ocy, 4.0, 0.0, TAU);
    let _ = cr.fill();

    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "OK".into());
    draw_text(
        cr,
        rx + 46.0,
        ry + 21.0,
        &format!("CPU {:02.0}%  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        hi.0,
        hi.1,
        hi.2,
        0.94,
        8.4,
        true,
        true,
    );
    draw_text(
        cr,
        rx + 46.0,
        ry + 38.0,
        &format!("TEMP {t_s}  •  UP {}", st.uptime),
        fr,
        fg_c,
        fb,
        0.78,
        7.4,
        false,
        true,
    );
}

// ============================================================================
// 3. Black Mesa HEV Mk.IV Bio-Suit Meter & Geiger Pod
// ============================================================================
pub fn draw_hev_biosuit(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let pod_h = (h - 10.0).max(54.0);
    let py = 4.0;

    // Left HEV Pod: Lambda crest + chunky segmented SUIT & AUX bars
    let lw = 352.0_f64.min((w - 60.0) * 0.42);
    let lx = 14.0;
    rounded_rect(cr, lx, py, lw, pod_h, 4.0);
    cr.set_source_rgba(0.048, 0.036, 0.024, 0.86);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.65);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    // Big Lambda glyph + numeric CPU index
    draw_text(cr, lx + 12.0, py + 32.0, "λ", ar, ag, ab, 0.98, 22.0, true, false);
    draw_text(
        cr,
        lx + 34.0,
        py + 31.0,
        &format!("{:03.0}", st.cpu_pct),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        18.0,
        true,
        true,
    );
    draw_text(cr, lx + 35.0, py + 48.0, "HEV AUX%", ar, ag, ab, 0.82, 6.8, true, true);

    // Dual slanted segmented meter stacks (Top=MEM/ARMOR, Bottom=CPU/AUX)
    let bar_x = lx + 108.0;
    let bar_w = lw - 122.0;
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.0, 1.0);
    let cpu_f = (st.cpu_pct / 100.0).clamp(0.0, 1.0);
    for (row, (lbl, frac)) in [("MEM", ram_f), ("LOAD", cpu_f)].iter().enumerate() {
        let ry = py + 12.0 + row as f64 * 24.0;
        draw_text(cr, bar_x, ry + 10.0, lbl, fr, fg_c, fb, 0.80, 7.2, true, true);
        let sx0 = bar_x + 36.0;
        let seg_count = 12;
        let step = (bar_w - 36.0) / seg_count as f64;
        let lit = (frac * seg_count as f64).ceil() as usize;
        for i in 0..seg_count {
            let sx = sx0 + i as f64 * step;
            if i < lit {
                cr.set_source_rgba(ar, ag, ab, 0.94);
            } else {
                cr.set_source_rgba(fr, fg_c, fb, 0.16);
            }
            // Slanted parallelogram pip
            cr.move_to(sx + 2.5, ry);
            cr.line_to(sx + step - 1.5, ry);
            cr.line_to(sx + step - 4.0, ry + 11.0);
            cr.line_to(sx, ry + 11.0);
            cr.close_path();
            let _ = cr.fill();
        }
    }

    // Right HEV Geiger / Net Cascade Pod
    let rw = 280.0_f64.min((w - 60.0) * 0.36);
    let rx = w - rw - 14.0;
    rounded_rect(cr, rx, py, rw, pod_h, 4.0);
    cr.set_source_rgba(0.048, 0.036, 0.024, 0.86);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.55);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    let tx_s = creative_fx::format_rate_compact(st.net_tx_kbps);
    draw_text(
        cr,
        rx + 12.0,
        py + 16.0,
        &format!("CASCADE NET  ↓{} ↑{}", rx_s, tx_s),
        hi.0,
        hi.1,
        hi.2,
        0.92,
        7.6,
        true,
        true,
    );
    draw_sparkline(cr, rx + 12.0, py + 22.0, rw - 24.0, pod_h - 30.0, &st.net_hist, st.accent, hi);
}

// ============================================================================
// 4. CS2 Competitive Circular Tactical Radar + Match Telemetry Badges
// ============================================================================
pub fn draw_cs_tactical(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Top-Left Circular Tactical Minimap Radar
    let r = (h * 0.42).clamp(44.0, 56.0);
    let cx = r + 18.0;
    let cy = r + 10.0;

    cr.new_path();
    cr.set_source_rgba(0.036, 0.044, 0.058, 0.84);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.fill();

    // Inner range circles + crosshairs
    cr.set_source_rgba(fr, fg_c, fb, 0.14);
    cr.set_line_width(0.8);
    cr.arc(cx, cy, r * 0.66, 0.0, TAU);
    let _ = cr.stroke();
    cr.arc(cx, cy, r * 0.33, 0.0, TAU);
    let _ = cr.stroke();
    cr.move_to(cx - r, cy);
    cr.line_to(cx + r, cy);
    cr.move_to(cx, cy - r);
    cr.line_to(cx, cy + r);
    let _ = cr.stroke();

    // View FOV cone sweeping smoothly
    let cone_ang = -FRAC_PI_2 + ((st.tick_seq as f64) * 0.12).sin() * 0.55;
    cr.new_path();
    cr.move_to(cx, cy);
    cr.arc(cx, cy, r - 2.0, cone_ang - 0.38, cone_ang + 0.38);
    cr.close_path();
    cr.set_source_rgba(ar, ag, ab, 0.22);
    let _ = cr.fill();

    // Outer calibrated bezel + North triangle
    cr.new_path();
    cr.set_source_rgba(ar, ag, ab, 0.85);
    cr.set_line_width(1.6);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.stroke();
    draw_text_centered(cr, cx, cy - r + 11.0, "N", hi.0, hi.1, hi.2, 0.94, 7.2, true, true);

    // Active window normalized blip inside radar!
    if st.has_win {
        let bx = cx + ((st.win_x as f64 + st.win_w as f64 * 0.5) / st.mon_w.max(1.0) - 0.5) * r * 1.4;
        let by = cy + ((st.win_y as f64 + st.win_h as f64 * 0.5) / st.mon_h.max(1.0) - 0.5) * r * 1.4;
        cr.new_path();
        cr.set_source_rgba(st.err.0, st.err.1, st.err.2, 0.92);
        cr.arc(bx, by, 3.6, 0.0, TAU);
        let _ = cr.fill();
    }
    // Player center dot
    cr.new_path();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.98);
    cr.arc(cx, cy, 3.2, 0.0, TAU);
    let _ = cr.fill();
    draw_text_centered(
        cr,
        cx,
        cy + r - 8.0,
        &format!("SITE {:02}", st.active_ws.max(1)),
        fr,
        fg_c,
        fb,
        0.86,
        6.8,
        true,
        true,
    );

    // Top-Right Compact Tactical Telemetry Readout Strip
    let tr_w = 276.0_f64.min(w - (cx + r + 32.0));
    if tr_w > 120.0 {
        let tx = w - tr_w - 14.0;
        let ty = 8.0;
        rounded_rect(cr, tx, ty, tr_w, 34.0, 2.0);
        cr.set_source_rgba(0.036, 0.044, 0.058, 0.84);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.92);
        cr.rectangle(tx + tr_w - 3.5, ty, 3.5, 34.0);
        let _ = cr.fill();
        let line = format!(
            "CPU {:02.0}%  ·  MEM {:.1}G  ·  {}Hz",
            st.cpu_pct, st.ram_used_g, st.mon_hz
        );
        draw_text_centered(cr, tx + tr_w * 0.5, ty + 20.5, &line, hi.0, hi.1, hi.2, 0.94, 8.2, true, true);
    }
}

// ============================================================================
// 5. Dota 2 Ancients Liquid Orb Wells & Carved Ability Strip
// ============================================================================
pub fn draw_ancient_battle(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let orb_r = 28.0;
    let cy = h - orb_r - 12.0;
    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.04, 1.0);
    let cpu_f = (st.cpu_pct / 100.0).clamp(0.04, 1.0);

    let orbs = [
        (54.0, cpu_f, &format!("{:02.0}%", st.cpu_pct), "CPU", st.accent),
        (124.0, ram_f, &format!("{:.1}G", st.ram_used_g), "MANA", hi),
    ];
    for &(cx, frac, val, lbl, col) in &orbs {
        cr.new_path();
        cr.set_source_rgba(0.036, 0.038, 0.052, 0.90);
        cr.arc(cx, cy, orb_r, 0.0, TAU);
        let _ = cr.fill();

        // Clipped wavy liquid fill proportional to metric
        let _ = cr.save();
        cr.new_path();
        cr.arc(cx, cy, orb_r - 2.5, 0.0, TAU);
        cr.clip();
        let fill_top = (cy + orb_r) - frac * (orb_r * 2.0);
        cr.set_source_rgba(col.0, col.1, col.2, 0.56);
        cr.move_to(cx - orb_r, cy + orb_r);
        for step in 0..=16 {
            let lx = (cx - orb_r) + (step as f64 / 16.0) * (orb_r * 2.0);
            let wave = (step as f64 * 0.65 + st.tick_seq as f64 * 0.7).sin() * 2.2;
            cr.line_to(lx, fill_top + wave);
        }
        cr.line_to(cx + orb_r, cy + orb_r);
        cr.close_path();
        let _ = cr.fill();
        let _ = cr.restore();

        // Beveled bronze outer bezel ring
        cr.new_path();
        cr.set_source_rgba(col.0, col.1, col.2, 0.90);
        cr.set_line_width(2.0);
        cr.arc(cx, cy, orb_r, 0.0, TAU);
        let _ = cr.stroke();
        draw_text_centered(cr, cx, cy + 3.0, val, hi.0, hi.1, hi.2, 0.98, 9.2, true, true);
        draw_text_centered(cr, cx, cy + 14.0, lbl, fr, fg_c, fb, 0.76, 6.2, true, true);
    }

    // Bottom-Right Rune Slot Bar (4 beveled skill tiles)
    let rw = 304.0_f64.min(w - 220.0);
    let rx = w - rw - 16.0;
    let ry = h - 58.0;
    rounded_rect(cr, rx, ry, rw, 48.0, 4.0);
    cr.set_source_rgba(0.036, 0.038, 0.052, 0.88);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.55);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "—".into());
    let slots = [
        ("ANCIENT", format!("SEC {:02}", st.active_ws.max(1))),
        ("NET", rx_s),
        ("TEMP", t_s),
        ("UP", st.uptime.clone()),
    ];
    let sw = (rw - 16.0) / 4.0;
    for (i, (k, v)) in slots.iter().enumerate() {
        let sx = rx + 8.0 + i as f64 * sw;
        rounded_rect(cr, sx + 2.0, ry + 6.0, sw - 4.0, 36.0, 3.0);
        cr.set_source_rgba(ar, ag, ab, 0.14);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.40);
        cr.set_line_width(0.8);
        let _ = cr.stroke();
        draw_text_centered(cr, sx + sw * 0.5, ry + 19.0, k, ar, ag, ab, 0.85, 6.4, true, true);
        draw_text_centered(cr, sx + sw * 0.5, ry + 34.0, v, hi.0, hi.1, hi.2, 0.95, 8.2, true, true);
    }
}

// ============================================================================
// 6. Mann Co. Vintage Brass Control Point Badge (Team Fortress 2)
// ============================================================================
pub fn draw_mannco_brass(cr: &cairo::Context, w: f64, _h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Top-Left Slanted Control Point & Analog Brass Meter
    let bx = 14.0;
    let by = 8.0;
    let bw = 270.0;
    let bh = 48.0;

    rounded_rect(cr, bx, by, bw, bh, 4.0);
    cr.set_source_rgba(0.068, 0.052, 0.038, 0.88);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.78);
    cr.set_line_width(1.6);
    let _ = cr.stroke();

    // Brass rivets in corners
    for &(rx, ry) in &[(bx + 6.0, by + 6.0), (bx + bw - 6.0, by + 6.0), (bx + 6.0, by + bh - 6.0), (bx + bw - 6.0, by + bh - 6.0)] {
        cr.new_path();
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.65);
        cr.arc(rx, ry, 1.5, 0.0, TAU);
        let _ = cr.fill();
    }

    draw_radial_gauge(
        cr,
        bx + 36.0,
        by + 25.0,
        15.0,
        st.cpu_pct / 100.0,
        &format!("{:02.0}%", st.cpu_pct),
        "LOAD",
        st.accent,
        st.fg,
    );
    draw_text(
        cr,
        bx + 66.0,
        by + 20.0,
        &format!("MANN CO. // CP-{:02}", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.6,
        true,
        false,
    );
    draw_text(
        cr,
        bx + 66.0,
        by + 36.0,
        &format!("MEM {:.1}/{:.0}G  •  UP {}", st.ram_used_g, st.ram_total_g, st.uptime),
        fr,
        fg_c,
        fb,
        0.84,
        7.4,
        false,
        true,
    );

    // Top-Right Intel Dispatch Tag
    if w > 640.0 {
        let iw = 230.0;
        let ix = w - iw - 14.0;
        rounded_rect(cr, ix, by, iw, 34.0, 4.0);
        cr.set_source_rgba(0.068, 0.052, 0.038, 0.84);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.56);
        cr.set_line_width(1.2);
        let _ = cr.stroke();
        let focus = if st.has_win { st.win_class.to_uppercase() } else { "BADLANDS".into() };
        let short_f: String = focus.chars().take(16).collect();
        draw_text_centered(
            cr,
            ix + iw * 0.5,
            by + 21.0,
            &format!("INTEL · {short_f}"),
            hi.0,
            hi.1,
            hi.2,
            0.94,
            8.2,
            true,
            true,
        );
    }
}

// ============================================================================
// 7. Quarantine Saferoom 4-Card Survivors EKG Telemetry Deck (L4D2)
// ============================================================================
pub fn draw_saferoom_stash(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let gap = 10.0;
    let card_w = ((w - 80.0 - gap * 3.0) / 4.0).clamp(110.0, 162.0);
    let total_w = card_w * 4.0 + gap * 3.0;
    let x0 = (w - total_w) * 0.5;
    let card_h = (h - 10.0).max(50.0);
    let cy = 4.0;

    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.0, 1.0);
    let net_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    let win_s = if st.has_win {
        st.win_class.to_uppercase().chars().take(10).collect::<String>()
    } else {
        "SAFEROOM".to_string()
    };

    let cards = [
        ("HEARTLINE", format!("{:02.0}%", st.cpu_pct), st.cpu_pct / 100.0, true),
        ("MEDSTASH", format!("{:.1}G", st.ram_used_g), ram_f, false),
        ("RADIO", net_s, (st.net_rx_kbps.ln_1p() / 10.0).clamp(0.08, 1.0), false),
        ("ZONE", format!("{:02} · {}", st.active_ws.max(1), win_s), 0.75, false),
    ];

    for (i, (title, val, frac, draw_ekg)) in cards.iter().enumerate() {
        let cx = x0 + i as f64 * (card_w + gap);
        rounded_rect(cr, cx, cy, card_w, card_h, 2.0);
        cr.set_source_rgba(0.036, 0.042, 0.040, 0.88);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 0.52);
        cr.set_line_width(1.1);
        let _ = cr.stroke();

        // Top stencil bar
        cr.set_source_rgba(ar, ag, ab, 0.85);
        cr.rectangle(cx, cy, card_w, 2.5);
        let _ = cr.fill();

        draw_text(cr, cx + 8.0, cy + 16.0, title, ar, ag, ab, 0.86, 6.8, true, true);
        draw_text_right(cr, cx + card_w - 8.0, cy + 16.5, val, hi.0, hi.1, hi.2, 0.96, 8.2, true, true);

        if *draw_ekg {
            // Crisp scrolling EKG pulse wave inside slot 1
            let e_x0 = cx + 8.0;
            let e_w = card_w - 16.0;
            let e_mid = cy + card_h - 14.0;
            cr.new_path();
            for (k, &s) in st.cpu_hist.iter().enumerate() {
                let px = e_x0 + (k as f64 / 23.0) * e_w;
                let spike = if k % 6 == 3 { -(s * 11.0 + 3.0) } else if k % 6 == 4 { s * 5.0 + 1.5 } else { 0.0 };
                if k == 0 { cr.move_to(px, e_mid); } else { cr.line_to(px, e_mid + spike); }
            }
            cr.set_source_rgba(ar, ag, ab, 0.92);
            cr.set_line_width(1.3);
            let _ = cr.stroke();
        } else {
            // Horizontal vitality meter
            cr.set_source_rgba(fr, fg_c, fb, 0.14);
            cr.rectangle(cx + 8.0, cy + card_h - 15.0, card_w - 16.0, 6.0);
            let _ = cr.fill();
            cr.set_source_rgba(ar, ag, ab, 0.88);
            cr.rectangle(cx + 8.0, cy + card_h - 15.0, ((card_w - 16.0) * frac).max(4.0), 6.0);
            let _ = cr.fill();
        }
    }
}

// ============================================================================
// 8. Xen Crystal Constellation Pillar (Half-Life Xen — Left Edge Capsule)
// ============================================================================
pub fn draw_xen_resonance(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    // Chamfered crystalline hex capsule
    let pad = 3.0;
    let cut = 18.0;
    cr.move_to(pad + cut, pad);
    cr.line_to(w - pad - cut, pad);
    cr.line_to(w - pad, pad + cut);
    cr.line_to(w - pad, h - pad - cut);
    cr.line_to(w - pad - cut, h - pad);
    cr.line_to(pad + cut, h - pad);
    cr.line_to(pad, h - pad - cut);
    cr.line_to(pad, pad + cut);
    cr.close_path();
    cr.set_source_rgba(0.042, 0.032, 0.072, 0.86);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.82);
    cr.set_line_width(1.4);
    let _ = cr.stroke();

    let cx = w * 0.5;
    draw_text_centered(cr, cx, 36.0, &format!("X{:02}", st.active_ws.max(1)), hi.0, hi.1, hi.2, 0.96, 11.0, true, true);

    // Faceted crystal diamond gauge for CPU & RAM
    let draw_diamond_fill = |dy: f64, frac: f64, lbl: &str, c: (f64, f64, f64)| {
        let r = 20.0;
        let _ = cr.save();
        cr.move_to(cx, dy - r);
        cr.line_to(cx + r, dy);
        cr.line_to(cx, dy + r);
        cr.line_to(cx - r, dy);
        cr.close_path();
        cr.set_source_rgba(fr, fg_c, fb, 0.10);
        let _ = cr.fill_preserve();
        cr.clip();
        cr.set_source_rgba(c.0, c.1, c.2, 0.72);
        cr.rectangle(cx - r, dy + r - frac * (2.0 * r), 2.0 * r, frac * (2.0 * r));
        let _ = cr.fill();
        let _ = cr.restore();

        cr.move_to(cx, dy - r);
        cr.line_to(cx + r, dy);
        cr.line_to(cx, dy + r);
        cr.line_to(cx - r, dy);
        cr.close_path();
        cr.set_source_rgba(c.0, c.1, c.2, 0.88);
        cr.set_line_width(1.3);
        let _ = cr.stroke();
        draw_text_centered(cr, cx, dy + 3.0, lbl, hi.0, hi.1, hi.2, 0.96, 7.6, true, true);
    };

    let ram_f = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.05, 1.0);
    draw_diamond_fill(78.0, (st.cpu_pct / 100.0).clamp(0.05, 1.0), &format!("{:02.0}%", st.cpu_pct), st.accent);
    draw_diamond_fill(134.0, ram_f, &format!("{:.1}G", st.ram_used_g), hi);

    // 10 Resonance PipeWire Crystal Shards
    let sy0 = 178.0;
    for i in 0..10 {
        let band = st.audio_bands[i].clamp(0.0, 1.0);
        let lvl = band.max(0.14 + 0.08 * ((i as f64 + st.tick_seq as f64 * 0.4).sin().abs()));
        let sw = lvl * (w - 22.0);
        let sy = sy0 + i as f64 * 9.5;
        cr.set_source_rgba(ar, ag, ab, if band > 0.04 { 0.92 } else { 0.45 });
        cr.rectangle(cx - sw * 0.5, sy, sw, 4.0);
        let _ = cr.fill();
    }

    draw_text_centered(cr, cx, h - 20.0, "XEN", ar, ag, ab, 0.86, 7.2, true, true);
}
