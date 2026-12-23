use super::*;

/// Obsidian Pillars — two monolithic slabs with glowing load seams.
pub fn draw_obsidian_pillars(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.10);

    let top = 14.0;
    let base = h - 14.0;
    let pw = (w * 0.16).clamp(26.0, 70.0);
    let gap = w * 0.20;
    for (idx, side) in [-1.0f64, 1.0].iter().enumerate() {
        let cx = w * 0.5 + side * gap * 0.5;
        let x = cx - pw * 0.5;
        cr.set_source_rgba(fr, fg, fb, 0.16);
        cr.move_to(x + 5.0, top);
        cr.line_to(x + pw - 5.0, top);
        cr.line_to(x + pw, base);
        cr.line_to(x, base);
        cr.close_path();
        let _ = cr.fill();

        // Glow seam proportional to CPU (left) / RAM (right).
        let frac = if idx == 0 { cpu_frac(st) } else { ram_frac(st) };
        let seam_y = base - frac * (base - top - 8.0) - 4.0;
        line(cr, x + 7.0, top + 4.0, x + 7.0, base - 4.0, ar, ag, ab, 0.55, 1.4);
        line(cr, x + 7.0, seam_y, x + pw - 7.0, seam_y, ar, ag, ab, 0.95, 2.2);
        for k in 0..5 {
            let ny = top + 10.0 + k as f64 * (base - top - 20.0) / 4.0;
            line(cr, x + 4.0, ny, x + 14.0, ny, fr, fg, fb, 0.32, 1.0);
        }
        let lbl = if idx == 0 { format!("CPU {:03.0}%", st.cpu_pct) } else { format!("RAM {:.1}G", st.ram_used_g) };
        if idx == 0 {
            text(cr, x, top - 3.0, &lbl, ar, ag, ab, 0.90, 7.2, true);
        } else {
            let tw = text_width(cr, &lbl, 7.2);
            text(cr, x + pw - tw, top - 3.0, &lbl, ar, ag, ab, 0.90, 7.2, true);
        }
        // Etched vertical runes.
        for k in 0..4 {
            let ry = top + 18.0 + k as f64 * 16.0;
            line(cr, cx - 3.0, ry, cx + 3.0, ry + 5.0, ar, ag, ab, 0.38, 1.0);
            line(cr, cx + 3.0, ry, cx - 3.0, ry + 5.0, ar, ag, ab, 0.38, 1.0);
        }
    }

    // Central vertical monolith seam + uptime.
    line(cr, w * 0.5, top + 10.0, w * 0.5, base - 10.0, ar, ag, ab, 0.28, 1.0);
    text(cr, w * 0.5 - 32.0, base + 1.0, "OBSIDIAN", ar, ag, ab, 0.80, 7.4, true);
    text(cr, w * 0.5 - 24.0, h - 3.0, &st.uptime, fr, fg, fb, 0.56, 6.8, false);
}

/// Black Mesa HEV — suit HUD with health/armor arc gauges and lambda core.
pub fn draw_hev_wings(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.14);

    let cx = w * 0.5;
    let cy = h * 0.48;
    let gauge = |gx: f64, frac: f64, lbl: &str, val: &str| {
        let gr = (h * 0.24).max(14.0);
        cr.set_source_rgba(fr, fg, fb, 0.16);
        cr.set_line_width(5.0);
        cr.arc(gx, cy, gr, PI * 0.80, PI * 2.20);
        let _ = cr.stroke();
        cr.set_source_rgba(ar, ag, ab, 0.92);
        cr.arc(gx, cy, gr, PI * 0.80, PI * 0.80 + frac.clamp(0.03, 1.0) * 1.4 * PI);
        let _ = cr.stroke();
        for k in 0..9 {
            let a = PI * 0.80 + k as f64 / 8.0 * 1.4 * PI;
            line(cr, gx + a.cos() * (gr + 4.0), cy + a.sin() * (gr + 4.0), gx + a.cos() * (gr + 8.0), cy + a.sin() * (gr + 8.0), fr, fg, fb, 0.42, 1.0);
        }
        text(cr, gx - 16.0, cy + 3.0, val, fr, fg, fb, 0.94, 9.0, true);
        text(cr, gx - 15.0, cy + 15.0, lbl, ar, ag, ab, 0.86, 6.8, true);
    };
    gauge(w * 0.20, ram_frac(st), "HEALTH", &format!("{:03.0}", (100.0 * ram_frac(st)).min(100.0)));
    gauge(w * 0.80, cpu_frac(st), "ARMOR", &format!("{:03.0}", (100.0 * cpu_frac(st)).min(100.0)));

    // Lambda core ring and crosshair.
    let core = (h * 0.16).max(11.0);
    stroke_circle(cr, cx, cy, core, ar, ag, ab, 0.82, 1.8);
    stroke_circle(cr, cx, cy, core * 0.62, fr, fg, fb, 0.30, 1.0);
    let lh = core * 0.62;
    cr.set_source_rgba(ar, ag, ab, 0.95);
    cr.set_line_width(2.2);
    cr.move_to(cx - lh * 0.55, cy - lh);
    cr.line_to(cx + lh * 0.10, cy);
    cr.line_to(cx - lh * 0.55, cy + lh);
    cr.move_to(cx + lh * 0.42, cy - lh);
    cr.line_to(cx - lh * 0.05, cy);
    cr.line_to(cx + lh * 0.42, cy + lh);
    let _ = cr.stroke();
    line(cr, cx - core - 10.0, cy, cx - core - 2.0, cy, ar, ag, ab, 0.70, 1.4);
    line(cr, cx + core + 2.0, cy, cx + core + 10.0, cy, ar, ag, ab, 0.70, 1.4);

    text(cr, 12.0, 17.0, "HEV MK-IV // BLACK MESA", ar, ag, ab, 0.92, 8.0, true);
    text(cr, w - 92.0, 17.0, &format!("T {:02.0}°C  WS{:02}", temp_val(st), st.active_ws), fr, fg, fb, 0.72, 7.8, true);
    text(cr, 12.0, h - 8.0, &format!("TOX 0.00  RAD {:.2}  MEM {:.1}G", 0.10 + cpu_frac(st) * 0.4, st.ram_used_g), fr, fg, fb, 0.60, 7.2, false);
}

/// Counter-Strike Tactical — reticle console with utility pips and ammo bars.
pub fn draw_cs_reticle(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.12);

    let cx = w * 0.5;
    let cy = h * 0.50;
    let gap = 6.0 + cpu_frac(st) * 5.0;
    let len = 16.0;
    line(cr, cx - gap - len, cy, cx - gap, cy, ar, ag, ab, 0.95, 2.0);
    line(cr, cx + gap, cy, cx + gap + len, cy, ar, ag, ab, 0.95, 2.0);
    line(cr, cx, cy - gap - len, cx, cy - gap, ar, ag, ab, 0.95, 2.0);
    line(cr, cx, cy + gap, cx, cy + gap + len, ar, ag, ab, 0.95, 2.0);
    stroke_circle(cr, cx, cy, 22.0, fr, fg, fb, 0.24, 1.0);
    fill_circle(cr, cx, cy, 1.6, ar, ag, ab, 0.95);

    // Corner brackets.
    for (ox, oy, dx, dy) in [
        (12.0, 24.0, 1.0, 1.0),
        (w - 12.0, 24.0, -1.0, 1.0),
        (12.0, h - 10.0, 1.0, -1.0),
        (w - 12.0, h - 10.0, -1.0, -1.0),
    ] {
        line(cr, ox, oy, ox + dx * 16.0, oy, fr, fg, fb, 0.50, 1.2);
        line(cr, ox, oy, ox, oy + dy * 10.0, fr, fg, fb, 0.50, 1.2);
    }

    // Left: utility pips (4 slots), one lit per CPU band.
    for i in 0..4 {
        let px = 18.0 + i as f64 * 13.0;
        let py = h * 0.5 - 6.0;
        let lit = i as f64 <= cpu_frac(st) * 3.0;
        let (r, g, b, a) = if lit { (ar, ag, ab, 0.92) } else { (fr, fg, fb, 0.20) };
        fill_rect(cr, px, py, 9.0, 12.0, r, g, b, a);
    }
    text(cr, 18.0, h * 0.5 + 22.0, "UTIL", fr, fg, fb, 0.56, 6.8, true);

    // Right: ammo bars (magazine proportional to CPU load).
    let ax = w - 60.0;
    let ay = h * 0.5 - 6.0;
    let mag = ((cpu_frac(st) * 30.0).round() as u32).max(1);
    for i in 0..10 {
        let lit = (i as f64 / 10.0) <= cpu_frac(st).max(0.08);
        let (r, g, b, a) = if lit { (ar, ag, ab, 0.92) } else { (fr, fg, fb, 0.18) };
        fill_rect(cr, ax + i as f64 * 4.2, ay, 2.6, 12.0, r, g, b, a);
    }
    text(cr, ax - 2.0, h * 0.5 + 22.0, &format!("{:02}/90", mag), ar, ag, ab, 0.90, 7.2, true);

    // Bottom radar strip with sweep.
    let rx0 = 18.0;
    let rx1 = w - 18.0;
    let ry = h - 17.0;
    line(cr, rx0, ry, rx1, ry, fr, fg, fb, 0.22, 1.0);
    let sw = rx0 + cpu_frac(st) * (rx1 - rx0);
    line(cr, sw, ry - 4.0, sw, ry + 4.0, ar, ag, ab, 0.95, 1.6);
    fill_circle(cr, sw, ry, 2.0, ar, ag, ab, 0.95);

    text(cr, 18.0, 15.0, "CT // TACTICAL CONSOLE", ar, ag, ab, 0.92, 8.0, true);
    text(cr, w - 96.0, 15.0, &format!("CPU {:03.0}%  T{:02.0}", st.cpu_pct, temp_val(st)), fr, fg, fb, 0.74, 7.6, true);
    text(cr, w * 0.5 - 26.0, 15.0, &format!("WS{:02}", st.active_ws), ar, ag, ab, 0.80, 7.6, true);
}

/// Dota Ancients — Radiant vs Dire orbs across the river with live load bars.
pub fn draw_ancients_orb(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.12);

    // River diagonal across the middle.
    cr.set_source_rgba(fr, fg, fb, 0.10);
    cr.move_to(w * 0.30, 0.0);
    cr.line_to(w * 0.42, 0.0);
    cr.line_to(w * 0.70, h);
    cr.line_to(w * 0.58, h);
    cr.close_path();
    let _ = cr.fill();
    line(cr, w * 0.36, 0.0, w * 0.64, h, ar, ag, ab, 0.24, 1.0);

    let cy = h * 0.46;
    let orb_r = (h * 0.22).max(13.0);
    let lx = w * 0.20;
    let rx = w * 0.80;
    let (dr, dg, db) = (fr * 0.55 + ar * 0.45, fg * 0.55 + ag * 0.45, fb * 0.55 + ab * 0.45);

    for (ox, frac, is_left, orb_col) in [
        (lx, cpu_frac(st), true, (ar, ag, ab)),
        (rx, ram_frac(st), false, (dr, dg, db)),
    ] {
        let (cr_, cg_, cb_) = orb_col;
        let glow = cairo::RadialGradient::new(ox, cy, orb_r * 0.3, ox, cy, orb_r * 2.1);
        glow.add_color_stop_rgba(0.0, cr_, cg_, cb_, 0.42);
        glow.add_color_stop_rgba(1.0, cr_, cg_, cb_, 0.0);
        let _ = cr.set_source(&glow);
        cr.arc(ox, cy, orb_r * 2.1, 0.0, TAU);
        let _ = cr.fill();
        fill_circle(cr, ox, cy, orb_r, cr_, cg_, cb_, 0.88);
        stroke_circle(cr, ox, cy, orb_r + 5.0, cr_, cg_, cb_, 0.55, 1.4);
        for k in 0..8 {
            let a = k as f64 * TAU / 8.0 + frac * 1.6;
            let px = ox + a.cos() * (orb_r + 9.0);
            let py = cy + a.sin() * (orb_r + 9.0);
            fill_circle(cr, px, py, 1.6, fr, fg, fb, 0.62);
        }
        // Load bar below the orb.
        let bar_w = orb_r * 2.0;
        segments(cr, ox - bar_w * 0.5, h - 20.0, bar_w, 5.0, frac, 10, cr_, cg_, cb_, fr, fg, fb);
        let name = if is_left { "RADIANT" } else { "DIRE" };
        let val = if is_left { format!("CPU {:03.0}%", st.cpu_pct) } else { format!("RAM {:.1}G", st.ram_used_g) };
        let nw = text_width(cr, name, 7.4);
        text(cr, ox - nw * 0.5, 17.0, name, cr_, cg_, cb_, 0.92, 7.4, true);
        let vw = text_width(cr, &val, 6.8);
        text(cr, ox - vw * 0.5, h - 26.0, &val, fr, fg, fb, 0.68, 6.8, false);
    }

    // Crossing swords glyph in the center.
    let mx = w * 0.5;
    line(cr, mx - 9.0, cy - 9.0, mx + 9.0, cy + 9.0, ar, ag, ab, 0.72, 1.8);
    line(cr, mx + 9.0, cy - 9.0, mx - 9.0, cy + 9.0, ar, ag, ab, 0.72, 1.8);
    fill_circle(cr, mx, cy, 2.4, fr, fg, fb, 0.72);
    text(cr, mx - 26.0, h - 8.0, &format!("WS{:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.56, 6.8, false);
}

/// Mann Co. TF2 — pressure gauge, steam pipe and crate stencil.
pub fn draw_mannco_gauge(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    // Gauge dial.
    let gx = w * 0.26;
    let gy = h * 0.52;
    let gr = (h * 0.34).max(16.0);
    fill_circle(cr, gx, gy, gr, fr, fg, fb, 0.08);
    stroke_circle(cr, gx, gy, gr, ar, ag, ab, 0.80, 2.0);
    for i in 0..13 {
        let a = PI * 0.75 + i as f64 / 12.0 * 1.5 * PI;
        let inner = if i % 3 == 0 { gr - 8.0 } else { gr - 4.0 };
        line(cr, gx + a.cos() * inner, gy + a.sin() * inner, gx + a.cos() * (gr - 1.5), gy + a.sin() * (gr - 1.5), fr, fg, fb, 0.62, 1.2);
    }
    let needle = PI * 0.75 + cpu_frac(st).clamp(0.02, 0.98) * 1.5 * PI;
    line(cr, gx, gy, gx + needle.cos() * (gr - 7.0), gy + needle.sin() * (gr - 7.0), ar, ag, ab, 0.96, 2.2);
    fill_circle(cr, gx, gy, 3.2, ar, ag, ab, 0.95);
    text(cr, gx - 18.0, gy + gr + 12.0, &format!("{:03.0} PSI", st.cpu_pct), ar, ag, ab, 0.88, 7.4, true);

    // Steam pipe with flanges across the right side.
    let px = w * 0.50;
    let py = h * 0.42;
    fill_rect(cr, px, py, w * 0.40, 10.0, fr, fg, fb, 0.14);
    stroke_rect(cr, px, py, w * 0.40, 10.0, ar, ag, ab, 0.62, 1.2);
    for k in 0..3 {
        let fx = px + w * 0.08 + k as f64 * w * 0.12;
        fill_rect(cr, fx, py - 3.0, 5.0, 16.0, ar, ag, ab, 0.78);
    }
    // Steam puffs scaled by temperature.
    for k in 0..3 {
        let puff = (temp_val(st) - 30.0).max(0.0) / 50.0;
        stroke_circle(cr, px + w * 0.36 + k as f64 * 6.0, py - 8.0 - k as f64 * 4.0, 4.5 + k as f64 * 2.0 + puff * 4.0, ar, ag, ab, 0.34 - k as f64 * 0.08, 1.2);
    }

    // Crate stencil block.
    let cx = w * 0.54;
    let cy = h * 0.60;
    let cw = w * 0.30;
    let ch = (h * 0.24).max(18.0);
    stroke_rect(cr, cx, cy, cw, ch, fr, fg, fb, 0.34, 1.2);
    text(cr, cx + 6.0, cy + ch * 0.46, "MANN CO.", ar, ag, ab, 0.92, 8.0, true);
    text(cr, cx + 6.0, cy + ch * 0.82, &format!("MEM {:.1}G  T{:02.0}", st.ram_used_g, temp_val(st)), fr, fg, fb, 0.70, 6.8, true);

    text(cr, 12.0, 16.0, "MANN CO. // RELIABLE MFG", ar, ag, ab, 0.90, 8.0, true);
    text(cr, w - 88.0, 16.0, &format!("WS{:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.66, 7.4, false);
}

/// Cyanotype CAD Pro — blueprint grid, isometric block and dimension arrows.
pub fn draw_cad_blueprint(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.10);

    // Blueprint grid.
    let step = 14.0;
    let mut gx = step;
    while gx < w {
        line(cr, gx, 1.0, gx, h - 1.0, ar, ag, ab, 0.10, 1.0);
        gx += step;
    }
    let mut gy = step;
    while gy < h {
        line(cr, 1.0, gy, w - 1.0, gy, ar, ag, ab, 0.10, 1.0);
        gy += step;
    }

    // Isometric block.
    let cx = w * 0.34;
    let cy = h * 0.54;
    let s = (h * 0.26).max(14.0);
    let dx = s * 0.87;
    let dy = s * 0.5;
    let hh = s * (0.7 + ram_frac(st) * 0.6);
    let top = [(cx, cy - hh - s * 0.2), (cx + dx, cy - hh + dy - s * 0.2), (cx, cy - hh + 2.0 * dy - s * 0.2), (cx - dx, cy - hh + dy - s * 0.2)];
    cr.set_source_rgba(ar, ag, ab, 0.10);
    cr.move_to(top[0].0, top[0].1);
    for p in top.iter().skip(1) {
        cr.line_to(p.0, p.1);
    }
    cr.close_path();
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.85);
    cr.set_line_width(1.4);
    let _ = cr.stroke();
    line(cr, top[1].0, top[1].1, top[1].0, top[1].1 + hh, ar, ag, ab, 0.75, 1.2);
    line(cr, top[2].0, top[2].1, top[2].0, top[2].1 + hh, ar, ag, ab, 0.75, 1.2);
    line(cr, top[3].0, top[3].1, top[3].0, top[3].1 + hh, ar, ag, ab, 0.55, 1.2);
    line(cr, top[1].0, top[1].1 + hh, top[2].0, top[2].1 + hh, ar, ag, ab, 0.55, 1.2);
    line(cr, top[2].0, top[2].1 + hh, top[3].0, top[3].1 + hh, ar, ag, ab, 0.55, 1.2);

    // Dimension arrows (CPU width, RAM height).
    let dim_y = cy + dy + 8.0;
    line(cr, cx - dx, dim_y, cx + dx, dim_y, fr, fg, fb, 0.55, 1.0);
    for t in [-1.0, 1.0] {
        line(cr, cx + t * dx, dim_y - 3.0, cx + t * dx, dim_y + 3.0, ar, ag, ab, 0.80, 1.2);
    }
    text(cr, cx - 20.0, dim_y + 11.0, &format!("W {:05.1}", 300.0 + st.cpu_pct * 0.6), ar, ag, ab, 0.84, 7.0, true);
    let hx = top[1].0 + 10.0;
    line(cr, hx, top[1].1, hx, top[1].1 + hh, fr, fg, fb, 0.50, 1.0);
    line(cr, hx - 3.0, top[1].1, hx + 3.0, top[1].1, ar, ag, ab, 0.78, 1.0);
    line(cr, hx - 3.0, top[1].1 + hh, hx + 3.0, top[1].1 + hh, ar, ag, ab, 0.78, 1.0);
    text(cr, hx + 6.0, top[1].1 + hh * 0.5, &format!("H {:.0}", 40.0 + st.ram_used_g * 3.0), fr, fg, fb, 0.70, 6.8, true);

    // Title block bottom-right.
    let tb_w = w * 0.30;
    let tb_h = 26.0;
    let tbx = w - tb_w - 10.0;
    let tby = h - tb_h - 8.0;
    stroke_rect(cr, tbx, tby, tb_w, tb_h, ar, ag, ab, 0.60, 1.1);
    line(cr, tbx, tby + tb_h * 0.5, tbx + tb_w, tby + tb_h * 0.5, ar, ag, ab, 0.40, 1.0);
    text(cr, tbx + 4.0, tby + 10.0, "DWG S-024  CYANOTYPE", ar, ag, ab, 0.86, 6.6, true);
    text(cr, tbx + 4.0, tby + 21.0, &format!("SCALE 1:2  T{:02.0}°C  WS{:02}", temp_val(st), st.active_ws), fr, fg, fb, 0.64, 6.4, false);
}

/// Celadon Porcelain — crackle-glazed plate, kiln seal and a blossom branch.
pub fn draw_celadon_seal(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.10);

    let cx = w * 0.58;
    let cy = h * 0.5;
    let pr = (h * 0.40).max(16.0);
    fill_circle(cr, cx, cy, pr, fr, fg, fb, 0.06);
    stroke_circle(cr, cx, cy, pr, ar, ag, ab, 0.68, 1.6);
    stroke_circle(cr, cx, cy, pr * 0.78, ar, ag, ab, 0.30, 1.0);

    // Kiln crackle lines (deterministic branches clipped to the plate).
    let _ = cr.save();
    cr.arc(cx, cy, pr - 2.0, 0.0, TAU);
    cr.clip();
    let cracks = [
        (0.0, -pr, 0.22, pr * 0.22, -0.35, pr * 0.55),
        (-0.4, -pr * 0.55, -0.1, -pr * 0.15, 0.35, pr * 0.3),
        (0.5, -pr * 0.2, 0.15, pr * 0.1, 0.1, pr * 0.65),
        (-0.7, pr * 0.1, -0.25, pr * 0.28, -0.15, pr * 0.7),
        (0.25, pr * 0.35, 0.55, pr * 0.5, 0.15, pr * 0.6),
    ];
    for (x1, y1, x2, y2, x3, y3) in cracks {
        cr.set_source_rgba(ar, ag, ab, 0.30);
        cr.set_line_width(1.0);
        cr.move_to(cx + x1 * pr, cy + y1 * pr);
        cr.line_to(cx + x2 * pr, cy + y2 * pr);
        cr.line_to(cx + x3 * pr, cy + y3 * pr);
        let _ = cr.stroke();
    }
    let _ = cr.restore();

    // Square red-seal stamp (accent) in the center.
    let sw = pr * 0.52;
    rrect(cr, cx - sw * 0.5, cy - sw * 0.5, sw, sw, 3.0);
    cr.set_source_rgba(ar, ag, ab, 0.88);
    let _ = cr.fill();
    text(cr, cx - sw * 0.30, cy + 1.0, "陶", fr, fg, fb, 0.95, sw * 0.48, true);
    text(cr, cx - sw * 0.30, cy + sw * 0.36, &format!("{:02}", st.active_ws), fr, fg, fb, 0.86, sw * 0.28, true);

    // Blossom branch from the left edge.
    cr.set_source_rgba(ar, ag, ab, 0.72);
    cr.set_line_width(1.5);
    cr.move_to(10.0, h - 8.0);
    cr.curve_to(w * 0.12, h * 0.66, w * 0.16, h * 0.34, w * 0.34, 18.0);
    let _ = cr.stroke();
    for (i, (bx, by)) in [(w * 0.14, h * 0.72), (w * 0.19, h * 0.48), (w * 0.27, h * 0.28)].iter().enumerate() {
        for p in 0..5 {
            let a = p as f64 * TAU / 5.0 + i as f64 * 0.5;
            fill_circle(cr, bx + a.cos() * 3.6, by + a.sin() * 3.6, 2.6, ar, ag, ab, 0.72);
        }
        fill_circle(cr, *bx, *by, 1.6, fr, fg, fb, 0.86);
    }

    text(cr, 12.0, 16.0, "CELADON // KILN SEAL", ar, ag, ab, 0.90, 8.0, true);
    text(cr, 12.0, h - 12.0, &format!("CPU {:03.0}%  RAM {:.1}G", st.cpu_pct, st.ram_used_g), fr, fg, fb, 0.68, 7.2, true);
    text(cr, w - 84.0, h - 12.0, &format!("T {:02.0}°C {}", temp_val(st), st.uptime), fr, fg, fb, 0.58, 7.0, false);
}
