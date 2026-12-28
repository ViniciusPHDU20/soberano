use super::*;

/// Kyoto Mirror — koi pond ripple rings, torii silhouette and a pale moon.
pub fn draw_kyoto_mirror(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.11);

    // Moon.
    let mx = w - 46.0;
    let my = h * 0.30;
    fill_circle(cr, mx, my, 15.0, fr, fg, fb, 0.14);
    stroke_circle(cr, mx, my, 15.0, ar, ag, ab, 0.55, 1.2);

    // Torii silhouette on the left.
    let tx = w * 0.19;
    let top = h * 0.24;
    let base = h * 0.84;
    for side in [-1.0f64, 1.0] {
        line(cr, tx + side * 16.0, top + 7.0, tx + side * 18.0, base, fr, fg, fb, 0.42, 3.0);
    }
    line(cr, tx - 27.0, top + 2.0, tx + 27.0, top + 2.0, ar, ag, ab, 0.88, 3.0);
    line(cr, tx - 22.0, top + 12.0, tx + 22.0, top + 12.0, ar, ag, ab, 0.72, 2.0);
    line(cr, tx - 3.0, top + 2.0, tx - 3.0, top + 12.0, ar, ag, ab, 0.60, 2.0);
    line(cr, tx + 3.0, top + 2.0, tx + 3.0, top + 12.0, ar, ag, ab, 0.60, 2.0);

    // Waterline + reflection.
    let wy = h * 0.74;
    line(cr, 12.0, wy, w - 12.0, wy, ar, ag, ab, 0.32, 1.0);
    line(cr, tx - 26.0, wy + 8.0, tx + 26.0, wy + 8.0, fr, fg, fb, 0.16, 1.6);

    // Concentric ripple rings driven by RAM / workspace.
    let rx = w * 0.56;
    let ry = h * 0.62;
    for k in 1..=5 {
        let rr = k as f64 * 9.0 + ram_frac(st) * 8.0;
        let a = (0.42 - k as f64 * 0.06).max(0.10);
        cr.set_source_rgba(ar, ag, ab, a);
        cr.set_line_width(1.2);
        let _ = cr.save();
        cr.translate(rx, ry);
        cr.scale(1.0, 0.42);
        cr.arc(0.0, 0.0, rr, 0.0, TAU);
        let _ = cr.stroke();
        let _ = cr.restore();
    }
    fill_circle(cr, rx, ry, 2.2, ar, ag, ab, 0.90);

    // Drifting petals.
    for i in 0..5 {
        let px = w * 0.40 + i as f64 * w * 0.09;
        let py = h * 0.22 + ((i * 7 + st.active_ws as usize) % 5) as f64 * 6.0;
        fill_circle(cr, px, py, 2.2, ar, ag, ab, 0.50);
    }

    text(cr, 12.0, 16.0, "KYOTO // MIRROR", ar, ag, ab, 0.90, 8.0, true);
    text(cr, 12.0, h - 8.0, &format!("CPU {:03.0}%  RAM {:.1}G  T{:02.0}°C", st.cpu_pct, st.ram_used_g, temp_val(st)), fr, fg, fb, 0.66, 7.2, true);
    text(cr, w - 76.0, h - 8.0, &format!("WS{:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.56, 7.0, false);
}

/// Ruled Looseleaf — lined planner page with margin rule, punch holes and to-dos.
pub fn draw_looseleaf_margin(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.10);

    // Binder holes on the left margin.
    for i in 0..3 {
        let hy = h * 0.22 + i as f64 * h * 0.28;
        stroke_circle(cr, 9.0, hy, 3.4, fr, fg, fb, 0.34, 1.2);
        fill_circle(cr, 9.0, hy, 1.4, fr, fg, fb, 0.18);
    }
    // Ruled lines and margin rule.
    let margin_x = 46.0;
    let mut y = 20.0;
    while y < h - 6.0 {
        line(cr, margin_x, y, w - 10.0, y, fr, fg, fb, 0.14, 1.0);
        y += 12.0;
    }
    line(cr, margin_x, 8.0, margin_x, h - 6.0, ar, ag, ab, 0.62, 1.2);

    // Header scribble.
    text_family(cr, margin_x + 6.0, 17.0, "Planner — loose leaf", ar, ag, ab, 0.90, 9.0, true, "Noto Sans");
    // Checklist with live values.
    let rows = [
        ("CPU load", format!("{:5.1}%", st.cpu_pct), cpu_frac(st)),
        ("Memory", format!("{:.1}/{:.0}G", st.ram_used_g, st.ram_total_g), ram_frac(st)),
        ("Thermals", format!("{:.0}°C", temp_val(st)), ((temp_val(st) - 25.0) / 70.0).clamp(0.0, 1.0)),
        ("Session", format!("WS {:02}", st.active_ws), (st.active_ws as f64 / 10.0).clamp(0.0, 1.0)),
    ];
    for (i, (label, val, frac)) in rows.iter().enumerate() {
        let ry = 33.0 + i as f64 * 24.0;
        if ry > h - 20.0 {
            break;
        }
        let bx = margin_x + 8.0;
        stroke_rect(cr, bx, ry - 9.0, 9.0, 9.0, ar, ag, ab, 0.72, 1.2);
        if *frac > 0.15 {
            line(cr, bx + 2.0, ry - 5.0, bx + 4.0, ry - 2.0, ar, ag, ab, 0.90, 1.4);
            line(cr, bx + 4.0, ry - 2.0, bx + 8.0, ry - 8.0, ar, ag, ab, 0.90, 1.4);
        }
        text_family(cr, bx + 14.0, ry, label, fr, fg, fb, 0.82, 8.2, false, "Noto Sans");
        let vx = bx + 14.0 + text_width(cr, label, 8.2) + 10.0;
        text(cr, vx, ry, val, ar, ag, ab, 0.92, 8.0, true);
        segments(cr, w - 72.0, ry - 7.0, 58.0, 4.0, *frac, 10, ar, ag, ab, fr, fg, fb);
    }
    // Pencil underline + page mark.
    let up_w = (w - margin_x - 20.0) * cpu_frac(st).max(0.08);
    line(cr, margin_x + 8.0, h - 8.0, margin_x + 8.0 + up_w, h - 8.0, ar, ag, ab, 0.72, 2.0);
    text(cr, w - 44.0, h - 6.0, &format!("P. {:02}", st.active_ws), fr, fg, fb, 0.56, 6.8, true);
}

/// E-Ink Broadsheet — newspaper masthead, column rules, halftone photo block.
pub fn draw_broadsheet_folio(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.08);

    // Masthead.
    line(cr, 10.0, 20.0, w - 10.0, 20.0, fr, fg, fb, 0.55, 2.0);
    line(cr, 10.0, 23.0, w - 10.0, 23.0, fr, fg, fb, 0.35, 1.0);
    let mast = "THE DAILY SOBERANO";
    let mw = text_width(cr, mast, 13.0);
    text_family(cr, (w - mw) * 0.5, 16.0, mast, fr, fg, fb, 0.92, 13.0, true, "Noto Serif");
    line(cr, 10.0, 26.0, w - 10.0, 26.0, fr, fg, fb, 0.45, 1.0);

    // Dateline row.
    text(cr, 12.0, 35.0, &format!("VOL. XXIV — No. 23   {:.0}°C", temp_val(st)), fr, fg, fb, 0.62, 6.4, true);
    let live_lbl = format!("LIVE / WS {:02}", st.active_ws);
    let lw = text_width(cr, &live_lbl, 6.4);
    text(cr, w - 12.0 - lw, 35.0, &live_lbl, ar, ag, ab, 0.85, 6.4, true);
    line(cr, 10.0, 38.0, w - 10.0, 38.0, fr, fg, fb, 0.30, 1.0);

    // Headline bars (left).
    let hx = 12.0;
    let headline = format!("CPU {:03.0}% — LOAD HOLDS", st.cpu_pct);
    text_family(cr, hx, 52.0, &headline, fr, fg, fb, 0.90, 9.5, true, "Noto Serif");
    fill_rect(cr, hx, 57.0, (w * 0.40) * (0.45 + cpu_frac(st) * 0.5), 3.0, ar, ag, ab, 0.68);
    let cols = [
        format!("Memory at {:.1}G of {:.0}G — {:.0}% pressure", st.ram_used_g, st.ram_total_g, 100.0 * ram_frac(st)),
        format!("Uptime clock reads {} in workspace {:02}", st.uptime, st.active_ws),
    ];
    for (i, line_txt) in cols.iter().enumerate() {
        text_family(cr, hx, 70.0 + i as f64 * 11.0, line_txt, fr, fg, fb, 0.68, 7.2, false, "Noto Serif");
    }

    // Column rules.
    let col_x = w * 0.50;
    line(cr, col_x, 42.0, col_x, h - 8.0, fr, fg, fb, 0.24, 1.0);

    // Halftone photo block (right column).
    let px0 = col_x + 10.0;
    let py0 = 46.0;
    let pw = w - px0 - 12.0;
    let ph = (h - 58.0).max(16.0);
    stroke_rect(cr, px0, py0, pw, ph, fr, fg, fb, 0.32, 1.0);
    let cols_n = ((pw / 6.0) as i32).max(2);
    let rows_n = ((ph / 6.0) as i32).max(2);
    for r in 0..rows_n {
        for c in 0..cols_n {
            let dx = px0 + 3.0 + c as f64 * 6.0;
            let dy = py0 + 3.0 + r as f64 * 6.0;
            let wave = ((c as f64 * 0.55 + r as f64 * 0.35 + cpu_frac(st) * 4.0).sin() * 0.5 + 0.5) * (0.25 + ram_frac(st) * 0.75);
            let dot = if wave > 0.45 { 1.9 } else { 1.2 };
            fill_circle(cr, dx, dy, dot, fr, fg, fb, 0.24 + wave * 0.46);
        }
    }
    text(cr, 12.0, h - 4.0, "PRINTED ON E-INK — NO REFRESH FLICKER", fr, fg, fb, 0.48, 5.8, true);
}

/// Copper Astrolabe — graduated brass rings, rete pointers and rotating rule.
pub fn draw_copper_astrolabe(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.12);

    let cx = w * 0.30;
    let cy = h * 0.56;
    let r_out = (h * 0.36).max(16.0);
    let r_in = r_out * 0.82;

    // Suspension ring at top.
    stroke_circle(cr, cx, cy - r_out - 6.0, 6.0, ar, ag, ab, 0.75, 2.0);
    line(cr, cx, cy - r_out - 1.0, cx, cy - r_out + 2.0, ar, ag, ab, 0.75, 2.0);

    // Outer graduated ring.
    stroke_circle(cr, cx, cy, r_out, ar, ag, ab, 0.86, 2.4);
    stroke_circle(cr, cx, cy, r_in, ar, ag, ab, 0.48, 1.2);
    for i in 0..24 {
        let a = i as f64 * TAU / 24.0;
        let inner = if i % 6 == 0 { r_in } else { r_in + 3.0 };
        line(cr, cx + a.cos() * inner, cy + a.sin() * inner, cx + a.cos() * r_out, cy + a.sin() * r_out, fr, fg, fb, 0.52, 1.2);
    }

    // Ecliptic off-centre circle and rete star pointers.
    let ex = cx + r_in * 0.16;
    let ey = cy - r_in * 0.12;
    stroke_circle(cr, ex, ey, r_in * 0.55, fr, fg, fb, 0.36, 1.2);
    let spin = cpu_frac(st) * TAU * 0.8;
    for k in 0..7 {
        let a = spin + k as f64 * TAU / 7.0;
        let tri_r = r_in * 0.72;
        let px = cx + a.cos() * tri_r;
        let py = cy + a.sin() * tri_r;
        cr.set_source_rgba(ar, ag, ab, 0.78);
        cr.move_to(px, py);
        cr.line_to(px + (a + 0.38).cos() * 7.0, py + (a + 0.38).sin() * 7.0);
        cr.line_to(px + (a - 0.20).cos() * 6.5, py + (a - 0.20).sin() * 6.5);
        cr.close_path();
        let _ = cr.fill();
        fill_circle(cr, px, py, 1.4, fr, fg, fb, 0.80);
    }

    // Rotating rule driven by CPU + centre pin.
    let rule = spin * 0.5 + ram_frac(st) * 1.4;
    line(cr, cx - rule.cos() * r_out * 0.94, cy - rule.sin() * r_out * 0.94, cx + rule.cos() * r_out * 0.94, cy + rule.sin() * r_out * 0.94, ar, ag, ab, 0.88, 1.6);
    fill_circle(cr, cx, cy, 3.0, ar, ag, ab, 0.95);

    // Side readings.
    let tx = w * 0.58;
    text(cr, tx, 20.0, "ASTROLABE // 1423", ar, ag, ab, 0.90, 8.2, true);
    text(cr, tx, 38.0, &format!("CPU  {:5.1}%", st.cpu_pct), fr, fg, fb, 0.80, 8.0, true);
    text(cr, tx, 52.0, &format!("RAM  {:.1}/{:.0}G", st.ram_used_g, st.ram_total_g), fr, fg, fb, 0.80, 8.0, true);
    text(cr, tx, 66.0, &format!("TEMP {:02.0}°C", temp_val(st)), fr, fg, fb, 0.72, 8.0, true);
    segments(cr, tx, h - 20.0, w - tx - 12.0, 5.0, cpu_frac(st), 12, ar, ag, ab, fr, fg, fb);
    text(cr, tx, h - 4.0, &format!("WS{:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.56, 6.8, false);
}

/// Terracotta Sundial — clay strata bands, gnomon triangle and drifting sun.
pub fn draw_terracotta_sundial(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.14);

    // Clay strata bands.
    for i in 0..4 {
        let y = h - 8.0 - i as f64 * 6.0;
        line(cr, 10.0, y, w - 10.0, y + ((i as f64 * 1.7).sin() * 1.5), fr, fg, fb, 0.10 + i as f64 * 0.03, 1.6);
    }

    // Dial semi-circle with hour ticks.
    let cx = w * 0.36;
    let base_y = h - 14.0;
    let r = (h * 0.68).max(22.0);
    cr.set_source_rgba(ar, ag, ab, 0.16);
    cr.arc(cx, base_y, r, PI, TAU);
    cr.close_path();
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.78);
    cr.set_line_width(1.6);
    cr.arc(cx, base_y, r, PI, TAU);
    let _ = cr.stroke();
    for i in 0..9 {
        let a = PI + i as f64 / 8.0 * PI;
        let inner = if i % 2 == 0 { r - 7.0 } else { r - 4.0 };
        line(cr, cx + a.cos() * inner, base_y + a.sin() * inner, cx + a.cos() * r, base_y + a.sin() * r, fr, fg, fb, 0.55, 1.2);
    }

    // Gnomon triangle + shadow line.
    let gh = r * 0.82;
    cr.set_source_rgba(ar, ag, ab, 0.88);
    cr.move_to(cx, base_y);
    cr.line_to(cx - 7.0, base_y);
    cr.line_to(cx, base_y - gh);
    cr.close_path();
    let _ = cr.fill();
    let shadow_len = r * (0.35 + ram_frac(st) * 0.45);
    line(cr, cx, base_y, cx + shadow_len, base_y, fr, fg, fb, 0.42, 2.0);

    // Sun on the arc driven by CPU load.
    let sun_a = PI + (0.15 + cpu_frac(st) * 0.70) * PI;
    let sx = cx + sun_a.cos() * (r + 9.0);
    let sy = base_y + sun_a.sin() * (r + 9.0);
    let glow = cairo::RadialGradient::new(sx, sy, 1.0, sx, sy, 14.0);
    glow.add_color_stop_rgba(0.0, ar, ag, ab, 0.60);
    glow.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&glow);
    cr.arc(sx, sy, 14.0, 0.0, TAU);
    let _ = cr.fill();
    fill_circle(cr, sx, sy, 5.0, ar, ag, ab, 0.95);
    for k in 0..8 {
        let a = k as f64 * TAU / 8.0;
        line(cr, sx + a.cos() * 8.0, sy + a.sin() * 8.0, sx + a.cos() * 11.5, sy + a.sin() * 11.5, ar, ag, ab, 0.62, 1.2);
    }

    // Right column: engravings and live values.
    let tx = w * 0.64;
    text(cr, tx, 18.0, "TERRACOTTA // SUNDIAL", ar, ag, ab, 0.90, 8.0, true);
    text(cr, tx, 36.0, &format!("HORA  {:02}:{:02}", 6 + (st.cpu_pct as u32 % 12), 30 + (st.cpu_pct as u32 % 29)), fr, fg, fb, 0.82, 8.0, true);
    text(cr, tx, 50.0, &format!("SOL   {:.0}°  T {:02.0}°C", 20.0 + cpu_frac(st) * 55.0, temp_val(st)), fr, fg, fb, 0.74, 8.0, true);
    text(cr, tx, 64.0, &format!("BARRO {:.1}/{:.0}G  WS{:02}", st.ram_used_g, st.ram_total_g, st.active_ws), fr, fg, fb, 0.68, 7.6, false);
    segments(cr, tx, h - 22.0, w - tx - 12.0, 5.0, ram_frac(st), 10, ar, ag, ab, fr, fg, fb);
    text(cr, w - 76.0, h - 8.0, &st.uptime, fr, fg, fb, 0.52, 6.6, false);
}

/// Seraphim Ophanim Choir — triple interlocking eye-studded rings flanked by six feathered wing arcs.
pub fn draw_ophanim_choir(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    let hi = (ar * 0.55 + fr * 0.45, ag * 0.55 + fg * 0.45, ab * 0.55 + fb * 0.45);
    plate(cr, w, h, st, 0.14);

    // Inner double-hairline cathedral border
    stroke_rect(cr, 5.0, 5.0, w - 10.0, h - 10.0, ar, ag, ab, 0.24, 0.8);

    let cx = w * 0.50;
    let cy = h * 0.52;
    let r = (h * 0.40).min(46.0);
    let phase = st.cpu_pct * 0.04 + st.ram_used_g * 0.35;

    // Six sweeping feathered Seraphim wing arcs (3 tiers left, 3 tiers right)
    for side in [-1.0_f64, 1.0_f64] {
        for tier in 0..3 {
            let t = tier as f64;
            let reach = r + 32.0 + t * 38.0;
            let y_off = -18.0 + t * 18.0;
            cr.new_path();
            cr.move_to(cx + side * (r * 0.85), cy + (t - 1.0) * 8.0);
            cr.curve_to(
                cx + side * (r + reach * 0.42),
                cy + y_off - 16.0,
                cx + side * (reach - 16.0),
                cy + y_off - 6.0,
                cx + side * reach,
                cy + y_off + 6.0,
            );
            cr.set_source_rgba(ar, ag, ab, 0.46 - t * 0.11);
            cr.set_line_width(1.6 - t * 0.25);
            let _ = cr.stroke();

            // Feather barb ticks along each wing arc
            for b in 1..=3 {
                let f = b as f64 / 4.0;
                let bx = cx + side * (r * 0.95 + (reach - r * 0.95) * f);
                let by = cy + y_off * f - 4.0 * (1.0 - f);
                line(
                    cr,
                    bx,
                    by,
                    bx + side * 8.0,
                    by + 5.0,
                    hi.0,
                    hi.1,
                    hi.2,
                    0.26 - t * 0.05,
                    0.8,
                );
            }
        }
    }

    // Central radiant aureole glow
    let glow = cairo::RadialGradient::new(cx, cy, 2.0, cx, cy, r * 1.45);
    glow.add_color_stop_rgba(0.0, hi.0, hi.1, hi.2, 0.46);
    glow.add_color_stop_rgba(0.55, ar, ag, ab, 0.18);
    glow.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&glow);
    cr.new_path();
    cr.arc(cx, cy, r * 1.45, 0.0, TAU);
    let _ = cr.fill();

    // Outer circular wheel + live CPU orbital arc
    cr.new_path();
    stroke_circle(cr, cx, cy, r, ar, ag, ab, 0.84, 1.8);
    cr.new_path();
    stroke_circle(cr, cx, cy, r * 0.72, hi.0, hi.1, hi.2, 0.48, 1.0);

    cr.new_path();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.94);
    cr.set_line_width(2.6);
    cr.arc(cx, cy, r + 5.0, -FRAC_PI_2, -FRAC_PI_2 + cpu_frac(st) * TAU);
    let _ = cr.stroke();

    // Twin interlocking tilted Ophanim rings
    for &(tilt, dir) in &[(0.48_f64, 1.0_f64), (-0.48_f64, -1.0_f64)] {
        let _ = cr.save();
        cr.translate(cx, cy);
        cr.rotate(tilt + phase * 0.08 * dir);
        cr.scale(1.0, 0.40);
        cr.new_path();
        cr.arc(0.0, 0.0, r * 0.96, 0.0, TAU);
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.74);
        cr.set_line_width(1.4);
        let _ = cr.stroke();
        let _ = cr.restore();
    }

    // 8 watchful vesica-piscis eyes around the outer wheel
    for i in 0..8 {
        let ang = (i as f64 / 8.0) * TAU + phase * 0.05;
        let ex = cx + ang.cos() * (r * 0.86);
        let ey = cy + ang.sin() * (r * 0.86);
        let _ = cr.save();
        cr.translate(ex, ey);
        cr.rotate(ang + FRAC_PI_2);
        cr.new_path();
        cr.move_to(-4.2, 0.0);
        cr.curve_to(-1.8, -2.4, 1.8, -2.4, 4.2, 0.0);
        cr.curve_to(1.8, 2.4, -1.8, 2.4, -4.2, 0.0);
        cr.close_path();
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.94);
        let _ = cr.fill();
        cr.new_path();
        fill_circle(cr, 0.0, 0.0, 1.3, 0.06, 0.05, 0.04, 0.92);
        let _ = cr.restore();
    }

    // Radiant 8-ray Seraph core
    for k in 0..8 {
        let a = k as f64 * (PI * 0.25);
        let len = if k % 2 == 0 { 14.0 } else { 8.0 };
        line(cr, cx, cy, cx + a.cos() * len, cy + a.sin() * len, hi.0, hi.1, hi.2, 0.94, 1.25);
    }
    cr.new_path();
    fill_circle(cr, cx, cy, 4.5, ar, ag, ab, 0.96);
    cr.new_path();
    fill_circle(cr, cx, cy, 2.0, hi.0, hi.1, hi.2, 1.0);

    // Left & right sanctuary inscriptions
    text_family(cr, 14.0, 22.0, "SERAPHIM // OPHANIM", ar, ag, ab, 0.92, 8.8, true, "Libertinus Serif");
    text(cr, 14.0, h - 26.0, &format!("CPU {:02.0}%  ORDO {:02}", st.cpu_pct, st.active_ws.max(1)), fr, fg, fb, 0.82, 7.6, true);
    segments(cr, 14.0, h - 18.0, 124.0, 4.5, cpu_frac(st), 10, ar, ag, ab, fr, fg, fb);

    let r_lbl = format!("IGNIS {:02.0}°C  MEM {:.1}G", temp_val(st), st.ram_used_g);
    let rw = text_width(cr, &r_lbl, 7.6);
    text(cr, w - rw - 14.0, 22.0, &r_lbl, fr, fg, fb, 0.84, 7.6, true);
    segments(cr, w - 138.0, h - 18.0, 124.0, 4.5, ram_frac(st), 10, ar, ag, ab, fr, fg, fb);
    let up_w = text_width(cr, &st.uptime, 7.2);
    text(cr, w - up_w - 14.0, h - 26.0, &st.uptime, fr, fg, fb, 0.64, 7.2, false);
}
