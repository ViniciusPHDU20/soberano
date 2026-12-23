use super::*;

/// Aero Cockpit — quad-corner viewfinder with pitch ladder and speed/alt tapes.
pub fn draw_aero_viewfinder(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.16);

    let m = 12.0;
    for (ox, oy, dx, dy) in [
        (m, m, 1.0, 1.0),
        (w - m, m, -1.0, 1.0),
        (m, h - m, 1.0, -1.0),
        (w - m, h - m, -1.0, -1.0),
    ] {
        line(cr, ox, oy, ox + dx * 22.0, oy, ar, ag, ab, 0.85, 1.8);
        line(cr, ox, oy, ox, oy + dy * 16.0, ar, ag, ab, 0.85, 1.8);
    }

    // Central artificial horizon with pitch ladder driven by live CPU load.
    let cx = w * 0.5;
    let cy = h * 0.5;
    let tilt = (cpu_frac(st) - 0.5) * 0.30;
    let _ = cr.save();
    cr.translate(cx, cy);
    cr.rotate(tilt);
    line(cr, -86.0, 0.0, -14.0, 0.0, ar, ag, ab, 0.90, 2.2);
    line(cr, 14.0, 0.0, 86.0, 0.0, ar, ag, ab, 0.90, 2.2);
    for step in [-2i32, -1, 1, 2] {
        let y = step as f64 * 13.0;
        let half = if step.abs() == 1 { 18.0 } else { 10.0 };
        line(cr, -half, y, half, y, fr, fg, fb, 0.45, 1.1);
        text(cr, half + 4.0, y + 3.0, &format!("{:02}", step.abs() * 10), fr, fg, fb, 0.55, 7.5, false);
    }
    let _ = cr.restore();

    // Center reticle.
    stroke_circle(cr, cx, cy, 7.0, ar, ag, ab, 0.90, 1.4);
    fill_circle(cr, cx, cy, 1.8, ar, ag, ab, 0.95);

    // Left speed tape (CPU) and right altitude tape (RAM).
    let tape_x_l = 26.0;
    let tape_x_r = w - 34.0;
    segments(cr, tape_x_l, 22.0, 8.0, h - 44.0, cpu_frac(st), 12, ar, ag, ab, fr, fg, fb);
    segments(cr, tape_x_r, 22.0, 8.0, h - 44.0, ram_frac(st), 12, ar, ag, ab, fr, fg, fb);
    text(cr, 22.0, 14.0, &format!("SPD {:03.0}", st.cpu_pct), ar, ag, ab, 0.90, 7.5, true);
    text(cr, w - 54.0, 14.0, &format!("ALT {:.1}G", st.ram_used_g), ar, ag, ab, 0.90, 7.5, true);

    // Auto-pilot tag and live temperature.
    text(cr, cx - 52.0, 20.0, "AUTO // NAV", fr, fg, fb, 0.62, 7.5, true);
    fill_rect(cr, cx - 3.0, 28.0, 6.0, 6.0, ar, ag, ab, (0.45 + 0.5 * cpu_frac(st)).min(1.0));
    let t = temp_val(st);
    text(cr, cx - 46.0, h - 10.0, &format!("T {:02.0}°C  WS{:02}", t, st.active_ws), fr, fg, fb, 0.66, 7.5, false);
}

/// Solaris Frame — heliocentric instrument: sun disc, three live orbits, tick ring.
pub fn draw_solaris_orbit(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.14);

    let cx = w * 0.34;
    let cy = h * 0.5;
    let sun_r = (h * 0.17).clamp(12.0, 22.0);
    let glow = cairo::RadialGradient::new(cx, cy, sun_r * 0.5, cx, cy, sun_r * 3.2);
    glow.add_color_stop_rgba(0.0, ar, ag, ab, 0.55);
    glow.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&glow);
    cr.arc(cx, cy, sun_r * 3.2, 0.0, TAU);
    let _ = cr.fill();
    fill_circle(cr, cx, cy, sun_r, ar, ag, ab, 0.92);
    stroke_circle(cr, cx, cy, sun_r + 4.0, ar, ag, ab, 0.55, 1.0);

    // Concentric solar rings.
    for k in 0..3 {
        let rx = (w * 0.14 + k as f64 * w * 0.15).min(w * 0.55);
        let ry = rx * 0.42;
        let _ = cr.save();
        cr.translate(cx, cy);
        cr.scale(1.0, ry / rx);
        let (color_r, color_g, color_b) = if k == 0 { (ar, ag, ab) } else { (fr, fg, fb) };
        stroke_circle(cr, 0.0, 0.0, rx, color_r, color_g, color_b, 0.35 - k as f64 * 0.06, 1.0);
        let _ = cr.restore();

        let phase = (cpu_frac(st) * 5.2 + ram_frac(st) * 2.1 + k as f64 * 1.9) % TAU;
        let px = cx + phase.cos() * rx;
        let py = cy + phase.sin() * ry;
        fill_circle(cr, px, py, 3.4 - k as f64 * 0.5, ar, ag, ab, 0.95);
        stroke_circle(cr, px, py, 7.0 - k as f64, ar, ag, ab, 0.28, 1.0);
    }

    // Tick arc along the bottom right, temperature marks the lit sector.
    let tx = w * 0.66;
    let ty = h * 0.5;
    let arc_r = (h * 0.32).max(18.0);
    let t = temp_val(st);
    for i in 0..17 {
        let a = PI * 0.72 + i as f64 * (PI * 1.10 / 16.0);
        let inner = arc_r - if i % 4 == 0 { 8.0 } else { 4.0 };
        let lit = i as f64 / 16.0 <= ((t - 25.0) / 70.0).clamp(0.0, 1.0);
        let (cr_, cg_, cb_, ca_) = if lit { (ar, ag, ab, 0.88) } else { (fr, fg, fb, 0.28) };
        line(cr, tx + a.cos() * inner, ty + a.sin() * inner, tx + a.cos() * arc_r, ty + a.sin() * arc_r, cr_, cg_, cb_, ca_, 1.4);
    }
    stroke_circle(cr, tx, ty, arc_r * 0.55, fr, fg, fb, 0.22, 1.0);
    fill_circle(cr, tx, ty, 4.0, ar, ag, ab, 0.88);

    text(cr, 12.0, 17.0, "SOLARIS // FRAME", ar, ag, ab, 0.90, 8.2, true);
    text(cr, w - 92.0, 17.0, &format!("{:.1}G / {:.0}%", st.ram_used_g, st.cpu_pct), fr, fg, fb, 0.72, 8.0, true);
    text(cr, tx - 22.0, h - 10.0, &format!("{t:.0}°C  WS{:02}", st.active_ws), fr, fg, fb, 0.62, 7.5, false);
    hist_line(cr, &st.cpu_hist, 12.0, h - 20.0, w * 0.24, 10.0, ar, ag, ab, 0.55, 1.1, 100.0);
}

/// Alpine Sunlit — Swiss compass rose over a ridgeline, elevation ticks, sun rays.
pub fn draw_alpine_compass(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    // Ridge silhouette with snow caps.
    let base = h - 10.0;
    let peaks = [0.0, 0.12, 0.24, 0.36, 0.48, 0.62, 0.76, 0.90, 1.0];
    cr.set_source_rgba(fr, fg, fb, 0.15);
    cr.move_to(0.0, base);
    for (i, t) in peaks.iter().enumerate() {
        let px = t * w;
        let py = base - (if i % 2 == 0 { h * 0.10 } else { h * 0.30 + (i as f64 * 7.0) % 12.0 });
        cr.line_to(px, py);
    }
    cr.line_to(w, base);
    cr.close_path();
    let _ = cr.fill();
    for (i, t) in peaks.iter().enumerate().filter(|(i, _)| i % 2 == 1) {
        let px = t * w;
        let py = base - (h * 0.30 + (i as f64 * 7.0) % 12.0);
        fill_circle(cr, px, py + 4.0, 2.6, ar, ag, ab, 0.85);
    }

    // Compass rose.
    let cx = w * 0.24;
    let cy = h * 0.5 - 4.0;
    let rad = (h * 0.27).max(16.0);
    stroke_circle(cr, cx, cy, rad, fr, fg, fb, 0.35, 1.2);
    stroke_circle(cr, cx, cy, rad * 0.72, ar, ag, ab, 0.45, 1.0);
    for (i, lbl) in ["N", "E", "S", "W"].iter().enumerate() {
        let a = -FRAC_PI_2 + i as f64 * FRAC_PI_2;
        line(cr, cx + a.cos() * (rad - 5.0), cy + a.sin() * (rad - 5.0), cx + a.cos() * (rad + 4.0), cy + a.sin() * (rad + 4.0), fr, fg, fb, 0.60, 1.2);
        text(cr, cx + a.cos() * (rad + 8.0) - 2.5, cy + a.sin() * (rad + 8.0) + 3.0, lbl, ar, ag, ab, 0.86, 7.5, true);
    }
    let needle = -FRAC_PI_2 + cpu_frac(st) * TAU;
    let nx = cx + needle.cos() * (rad - 3.0);
    let ny = cy + needle.sin() * (rad - 3.0);
    line(cr, cx, cy, nx, ny, ar, ag, ab, 0.95, 2.2);
    line(cr, cx, cy, cx - needle.cos() * (rad * 0.45), cy - needle.sin() * (rad * 0.45), fr, fg, fb, 0.42, 1.4);
    fill_circle(cr, cx, cy, 2.6, ar, ag, ab, 0.95);

    // Sun disc with rays at top-right.
    let sx = w - 44.0;
    let sy = 30.0;
    fill_circle(cr, sx, sy, 10.0, ar, ag, ab, 0.90);
    for i in 0..12 {
        let a = i as f64 * TAU / 12.0;
        line(cr, sx + a.cos() * 14.0, sy + a.sin() * 14.0, sx + a.cos() * 20.0, sy + a.sin() * 20.0, ar, ag, ab, if i % 2 == 0 { 0.8 } else { 0.4 }, 1.2);
    }

    // Elevation table.
    let tx = w * 0.56;
    text(cr, tx, 24.0, "ALPINE // 2 084 M", ar, ag, ab, 0.90, 8.2, true);
    text(cr, tx, 40.0, &format!("CPU {:5.1}%", st.cpu_pct), fr, fg, fb, 0.78, 8.0, true);
    text(cr, tx, 54.0, &format!("MEM {:.1}/{:.0}G", st.ram_used_g, st.ram_total_g), fr, fg, fb, 0.78, 8.0, true);
    text(cr, tx, 68.0, &format!("TMP {:02.0}°C  WS{:02}", temp_val(st), st.active_ws), fr, fg, fb, 0.70, 8.0, false);
    segments(cr, tx, h - 20.0, w - tx - 14.0, 5.0, ram_frac(st), 14, ar, ag, ab, fr, fg, fb);
}

/// City 17 Citadel — brutalist spire, scanner eye, hazard band.
pub fn draw_combine_citadel(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    // Spire silhouette.
    let cx = w * 0.5;
    let base = h * 0.86;
    let top = h * 0.10;
    cr.set_source_rgba(fr, fg, fb, 0.17);
    cr.move_to(cx - 26.0, base);
    cr.line_to(cx - 18.0, h * 0.42);
    cr.line_to(cx - 9.0, h * 0.42);
    cr.line_to(cx - 5.0, top);
    cr.line_to(cx + 5.0, top);
    cr.line_to(cx + 9.0, h * 0.42);
    cr.line_to(cx + 18.0, h * 0.42);
    cr.line_to(cx + 26.0, base);
    cr.close_path();
    let _ = cr.fill();

    for side in [-1.0f64, 1.0] {
        let px = cx + side * w * 0.26;
        cr.set_source_rgba(fr, fg, fb, 0.10);
        cr.rectangle(px - 9.0, h * 0.30, 18.0, base - h * 0.30);
        let _ = cr.fill();
        line(cr, px, h * 0.30, px, h * 0.18, ar, ag, ab, 0.45, 1.2);
        fill_circle(cr, px, h * 0.17, 2.2, ar, ag, ab, 0.85);
    }

    // Scanner eye lit by CPU load.
    let ey = h * 0.36;
    let eye_r = 9.0 + cpu_frac(st) * 3.0;
    stroke_circle(cr, cx, ey, eye_r, ar, ag, ab, 0.90, 1.6);
    fill_circle(cr, cx, ey, eye_r * 0.42, ar, ag, ab, 0.55 + 0.4 * cpu_frac(st));
    line(cr, cx - 34.0, ey, cx - eye_r, ey, ar, ag, ab, 0.55, 1.0);
    line(cr, cx + eye_r, ey, cx + 34.0, ey, ar, ag, ab, 0.55, 1.0);

    // Hazard band along the bottom.
    let band_y = h - 18.0;
    let band_h = 7.0;
    let stripes = ((w - 24.0) / 12.0) as i32;
    for i in 0..stripes {
        let sx = 12.0 + i as f64 * 12.0;
        if i % 2 == 0 {
            cr.set_source_rgba(ar, ag, ab, 0.72);
            cr.move_to(sx, band_y + band_h);
            cr.line_to(sx + 6.0, band_y);
            cr.line_to(sx + 12.0, band_y);
            cr.line_to(sx + 6.0, band_y + band_h);
            cr.close_path();
            let _ = cr.fill();
        }
    }
    text(cr, 12.0, 17.0, "CITY 17 // CIVIL PROTECTION", ar, ag, ab, 0.90, 8.0, true);
    text(cr, w - 78.0, 17.0, &format!("LOAD {:03.0}%", st.cpu_pct), fr, fg, fb, 0.74, 8.0, true);
    text(cr, 12.0, h - 24.0, &format!("MEM {:.1}G  TMP {:02.0}°C", st.ram_used_g, temp_val(st)), fr, fg, fb, 0.62, 7.5, false);
    text(cr, w - 74.0, h - 24.0, &format!("WS {:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.62, 7.5, false);
}

/// Aperture Overgrown — camera iris closed by RAM load, vines creeping inward.
pub fn draw_aperture_iris(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    let cx = w * 0.5;
    let cy = h * 0.5;
    let r_out = (h * 0.37).max(18.0);
    let open = (1.0 - ram_frac(st) * 0.55).clamp(0.35, 1.0);
    let blades = 8;
    for i in 0..blades {
        let a0 = i as f64 * TAU / blades as f64 + cpu_frac(st) * 0.6;
        let a1 = a0 + TAU / blades as f64 * 0.86;
        cr.set_source_rgba(ar, ag, ab, 0.12 + 0.05 * (i % 2) as f64);
        cr.move_to(cx + a0.cos() * r_out, cy + a0.sin() * r_out);
        cr.line_to(cx + a1.cos() * r_out, cy + a1.sin() * r_out);
        cr.line_to(cx + (a1 - 0.22).cos() * (r_out * open), cy + (a1 - 0.22).sin() * (r_out * open));
        cr.close_path();
        let _ = cr.fill();
        line(cr, cx + a0.cos() * r_out, cy + a0.sin() * r_out, cx + a1.cos() * r_out, cy + a1.sin() * r_out, fr, fg, fb, 0.32, 1.0);
    }
    stroke_circle(cr, cx, cy, r_out, fr, fg, fb, 0.40, 1.4);
    stroke_circle(cr, cx, cy, r_out * open, ar, ag, ab, 0.72, 1.2);
    fill_circle(cr, cx, cy, 3.0, ar, ag, ab, 0.92);

    // Creeping vines and leaves from the left and right edges.
    for side in [-1.0f64, 1.0] {
        let x0 = if side < 0.0 { 14.0 } else { w - 14.0 };
        let dir = -side;
        cr.set_source_rgba(ar, ag, ab, 0.75);
        cr.set_line_width(1.5);
        cr.move_to(x0, h * 0.86);
        cr.curve_to(x0 + dir * w * 0.16, h * 0.72, x0 + dir * w * 0.10, h * 0.42, x0 + dir * w * 0.24, h * 0.24);
        let _ = cr.stroke();
        for k in 0..4 {
            let t = 0.2 + k as f64 * 0.18;
            let lx = x0 + dir * w * 0.17 * t + dir * 6.0 * (k % 2) as f64;
            let ly = h * (0.80 - 0.52 * t);
            let _ = cr.save();
            cr.translate(lx, ly);
            cr.rotate(dir * (0.5 + k as f64 * 0.25));
            cr.scale(1.0, 0.42);
            fill_circle(cr, 0.0, 0.0, 6.0, ar, ag, ab, 0.62);
            let _ = cr.restore();
        }
    }
    text(cr, 12.0, 17.0, &format!("F/{:.1}  ISO 400", 1.8 + ram_frac(st) * 6.0), ar, ag, ab, 0.90, 8.2, true);
    text(cr, w - 88.0, 17.0, &format!("APERTURE {:02.0}%", 100.0 * open), fr, fg, fb, 0.72, 8.0, true);
    text(cr, 12.0, h - 9.0, &format!("SHUTTER 1/{:.0}  T {:02.0}°C", 60.0 + st.cpu_pct * 8.0, temp_val(st)), fr, fg, fb, 0.62, 7.5, false);
}

/// Arctic Sonar — hydrophone sweep over drifting ice floes with depth ticks.
pub fn draw_arctic_sonar(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.16);

    // Ice floes along the bottom edge.
    let base = h - 6.0;
    for i in 0..6 {
        let fx = 12.0 + i as f64 * (w - 24.0) / 6.0;
        let fw = 26.0 + (i as f64 * 13.0) % 22.0;
        let fh = 5.0 + (i as f64 * 5.0) % 7.0;
        cr.set_source_rgba(fr, fg, fb, 0.24);
        cr.move_to(fx, base);
        cr.line_to(fx + fw * 0.18, base - fh);
        cr.line_to(fx + fw * 0.62, base - fh - 2.0);
        cr.line_to(fx + fw, base);
        cr.close_path();
        let _ = cr.fill();
    }

    // Sonar origin at right-center; rings expand with CPU load.
    let sx = w * 0.72;
    let sy = h * 0.46;
    for k in 1..=4 {
        let rr = (k as f64 * 11.0 + cpu_frac(st) * 10.0).min(h * 0.5);
        let alpha = (0.44 - k as f64 * 0.07).max(0.10);
        cr.set_source_rgba(ar, ag, ab, alpha);
        cr.set_line_width(1.2);
        cr.arc(sx, sy, rr, PI * 0.55, PI * 1.45);
        let _ = cr.stroke();
    }
    let sweep = PI * 0.95 + (cpu_frac(st) * 1.8);
    line(cr, sx, sy, sx + sweep.cos() * (h * 0.44), sy + sweep.sin() * (h * 0.44), ar, ag, ab, 0.88, 1.8);
    fill_circle(cr, sx, sy, 3.2, ar, ag, ab, 0.95);
    for (dx, dy) in [(-34.0, 8.0), (-52.0, -7.0), (-24.0, 16.0)] {
        let ping = (cpu_frac(st) * 3.0).fract();
        stroke_circle(cr, sx + dx, sy + dy, 3.0 + ping * 6.0, ar, ag, ab, 0.20 + 0.25 * (1.0 - ping), 1.0);
    }

    // Depth scale on the left.
    for i in 0..8 {
        let y = 16.0 + i as f64 * (h - 32.0) / 7.0;
        let long = i % 2 == 0;
        line(cr, 10.0, y, 10.0 + if long { 9.0 } else { 5.0 }, y, fr, fg, fb, 0.42, 1.0);
    }
    text(cr, 24.0, 19.0, "ARCTIC // HYDROPHONE", ar, ag, ab, 0.90, 8.2, true);
    text(cr, 24.0, 34.0, &format!("DEPTH {:.0} M", 120.0 + st.cpu_pct * 3.0), fr, fg, fb, 0.76, 8.0, true);
    text(cr, 24.0, 48.0, &format!("T {:02.0}°C  MEM {:.1}G", temp_val(st), st.ram_used_g), fr, fg, fb, 0.68, 8.0, false);
    text(cr, w - 96.0, h - 16.0, &format!("UPTIME {}", st.uptime), fr, fg, fb, 0.58, 7.5, false);
}
