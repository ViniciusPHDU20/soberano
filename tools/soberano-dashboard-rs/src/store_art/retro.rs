use super::*;

/// Neon Gridline — perspective synth grid, striped sun and live spectral trace.
pub fn draw_neon_grid(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.15);

    let horizon = h * 0.60;
    let vp_x = w * 0.5;
    // Sun disc with horizontal cut stripes above the horizon.
    let sun_r = (h * 0.28).min(w * 0.16);
    let sun_cx = w * 0.5;
    let sun_cy = horizon - sun_r * 0.30;
    let glow = cairo::RadialGradient::new(sun_cx, sun_cy, sun_r * 0.4, sun_cx, sun_cy, sun_r * 2.4);
    glow.add_color_stop_rgba(0.0, ar, ag, ab, 0.50);
    glow.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&glow);
    cr.arc(sun_cx, sun_cy, sun_r * 2.4, 0.0, TAU);
    let _ = cr.fill();
    let _ = cr.save();
    cr.rectangle(0.0, 0.0, w, horizon);
    cr.clip();
    for slice in 0..5 {
        let sy = sun_cy - sun_r + slice as f64 * (sun_r * 2.0 / 5.0) + 1.0;
        let gap = slice as f64 * 1.2;
        fill_rect(cr, sun_cx - sun_r, sy + gap * 0.5, sun_r * 2.0, (sun_r * 2.0 / 5.0) - gap, ar, ag, ab, 0.86 - slice as f64 * 0.09);
    }
    let _ = cr.restore();
    stroke_circle(cr, sun_cx, sun_cy, sun_r + 2.0, ar, ag, ab, 0.45, 1.2);

    // Perspective floor grid.
    line(cr, 0.0, horizon, w, horizon, ar, ag, ab, 0.85, 1.6);
    let floor_h = h - horizon;
    for i in -7..=7 {
        let bx = vp_x + i as f64 * (w * 0.17);
        line(cr, vp_x + i as f64 * 3.0, horizon, bx, h, ar, ag, ab, 0.42, 1.0);
    }
    for i in 1..=5 {
        let t = i as f64 / 5.0;
        let y = horizon + floor_h * t * t;
        line(cr, 0.0, y, w, y, ar, ag, ab, 0.38, 1.0);
    }

    // Live CPU trace across the sky.
    let n = st.cpu_hist.len();
    cr.set_source_rgba(fr, fg, fb, 0.80);
    cr.set_line_width(1.5);
    for (i, v) in st.cpu_hist.iter().enumerate() {
        let x = 12.0 + i as f64 / (n - 1) as f64 * (w - 24.0);
        let y = horizon - 12.0 - (*v / 100.0).clamp(0.0, 1.0) * (h * 0.36);
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    let _ = cr.stroke();

    text(cr, 12.0, 17.0, "NEON // GRIDLINE 1986", ar, ag, ab, 0.92, 8.2, true);
    text(cr, w - 84.0, 17.0, &format!("CPU {:03.0}%", st.cpu_pct), fr, fg, fb, 0.78, 8.0, true);
    text(cr, 12.0, h - 8.0, &format!("MEM {:.1}G  WS{:02}  {}", st.ram_used_g, st.active_ws, st.uptime), fr, fg, fb, 0.62, 7.5, false);
}

/// Yamanote Shinjuku — station departure board with loop line and moving train.
pub fn draw_yamanote_rail(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    // Header strip.
    fill_rect(cr, 1.0, 1.0, w - 2.0, 20.0, ar, ag, ab, 0.22);
    text(cr, 10.0, 14.5, "JR YAMANOTE LINE // SHINJUKU", ar, ag, ab, 0.95, 8.0, true);
    text(cr, w - 62.0, 14.5, &format!("WS {:02}", st.active_ws), fr, fg, fb, 0.78, 8.0, true);

    // Loop line ring on the left.
    let lx = 28.0;
    let ly = h * 0.60;
    let lr = (h * 0.24).max(10.0);
    stroke_circle(cr, lx, ly, lr, ar, ag, ab, 0.75, 2.0);
    fill_circle(cr, lx, ly, 4.0, ar, ag, ab, 0.90);
    for i in 0..4 {
        let a = i as f64 * FRAC_PI_2 + 0.4;
        fill_circle(cr, lx + a.cos() * lr, ly + a.sin() * lr, 1.8, fr, fg, fb, 0.72);
    }

    // Linear station diagram with moving train marker.
    let x0 = 54.0;
    let x1 = w - 96.0;
    let track_y = h * 0.52;
    line(cr, x0, track_y, x1, track_y, ar, ag, ab, 0.72, 2.0);
    let stations = ["TOKYO", "YUURA", "SHINBASHI", "HAMAMATSU", "SHINJUKU", "YOYOGI", "HARAJUKU", "SHIBUYA"];
    let count = stations.len();
    for i in 0..count {
        let sx = x0 + i as f64 * (x1 - x0) / (count - 1) as f64;
        stroke_circle(cr, sx, track_y, 3.0, fr, fg, fb, 0.72, 1.2);
        if i == 4 {
            fill_circle(cr, sx, track_y, 3.4, ar, ag, ab, 0.95);
            text(cr, sx - 20.0, track_y + 15.0, "SHINJUKU", ar, ag, ab, 0.92, 7.2, true);
        }
    }
    let train_x = x0 + cpu_frac(st) * (x1 - x0);
    rrect(cr, train_x - 6.0, track_y - 6.0, 12.0, 6.0, 2.0);
    cr.set_source_rgba(ar, ag, ab, 0.95);
    let _ = cr.fill();

    // Departure board rows.
    let bx = w - 88.0;
    let rows = [
        ("NEXT", "YOYOGI", format!("{:02}:{:02}", 8 + st.active_ws, (st.cpu_pct as u32) % 60)),
        ("CPU ", "LOAD", format!("{:5.1}%", st.cpu_pct)),
        ("MEM ", "RAM", format!("{:.1}/{:.0}G", st.ram_used_g, st.ram_total_g)),
        ("TEMP", "DECK", format!("{:.0}°C", temp_val(st))),
    ];
    for (i, (a, b, c)) in rows.iter().enumerate() {
        let ry = 38.0 + i as f64 * 15.0;
        if ry < h - 10.0 {
            text(cr, bx, ry, a, fr, fg, fb, 0.58, 7.5, true);
            text(cr, bx + 26.0, ry, b, ar, ag, ab, 0.80, 7.5, false);
            text(cr, bx + 48.0, ry, c, fr, fg, fb, 0.88, 7.8, true);
        }
    }
    text(cr, 56.0, h - 8.0, &format!("UPTIME {}  /  {}", st.uptime, st.win_class), fr, fg, fb, 0.56, 7.2, false);
}

/// Teenage Field — OP-1 style scope, step sequencer and knob arcs.
pub fn draw_op1_scope(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.12);

    // Oscilloscope band.
    let top = 16.0;
    let band_h = h * 0.46;
    let left = 44.0;
    let right = w - 44.0;
    stroke_rect(cr, left, top, right - left, band_h, fr, fg, fb, 0.20, 1.0);
    cr.set_source_rgba(ar, ag, ab, 0.92);
    cr.set_line_width(1.6);
    let steps = 72;
    let audio_peak = st.audio_peak.max(cpu_frac(st) * 0.45);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = left + t * (right - left);
        let base = (t * 18.0 + cpu_frac(st) * 9.0).sin();
        let wobble = (t * 47.0 + ram_frac(st) * 5.0).sin() * 0.28;
        let band = st.audio_bands[(i as usize) % st.audio_bands.len()] * 0.8;
        let y = top + band_h * 0.5 + (base * (0.28 + audio_peak) + wobble + band) * band_h * 0.34;
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    let _ = cr.stroke();

    // Knob arcs left and right of the scope.
    for (kx, frac, lbl) in [
        (22.0, cpu_frac(st), "CPU"),
        (w - 22.0, ram_frac(st), "MEM"),
    ] {
        let ky = top + band_h * 0.5;
        let kr = 11.0;
        cr.set_source_rgba(fr, fg, fb, 0.20);
        cr.set_line_width(3.0);
        cr.arc(kx, ky, kr, PI * 0.75, PI * 2.25);
        let _ = cr.stroke();
        cr.set_source_rgba(ar, ag, ab, 0.95);
        cr.arc(kx, ky, kr, PI * 0.75, PI * 0.75 + frac.clamp(0.03, 1.0) * 1.5 * PI);
        let _ = cr.stroke();
        let ang = PI * 0.75 + frac.clamp(0.0, 1.0) * 1.5 * PI;
        line(cr, kx, ky, kx + ang.cos() * (kr - 3.0), ky + ang.sin() * (kr - 3.0), fr, fg, fb, 0.90, 1.4);
        text(cr, kx - 9.0, ky + kr + 11.0, lbl, fr, fg, fb, 0.62, 6.6, true);
    }

    // Step sequencer: 16 pads, active step driven by CPU.
    let pads = 16usize;
    let py = h - 22.0;
    let pad_w = ((w - 40.0) / pads as f64 - 3.0).max(3.0);
    let active = ((cpu_frac(st) * 15.0).round() as usize).min(pads - 1);
    let gate = if ram_frac(st) > 0.55 { 2 } else { 1 };
    for i in 0..pads {
        let px = 20.0 + i as f64 * ((w - 40.0) / pads as f64);
        let on = i == active || (i % gate == 0 && i <= active);
        let (r, g, b, a) = if on { (ar, ag, ab, 0.92) } else { (fr, fg, fb, 0.20) };
        fill_rect(cr, px, py, pad_w, 5.0, r, g, b, a);
    }
    fill_rect(cr, 20.0, h - 11.0, w - 40.0, 2.0, fr, fg, fb, 0.22);
    fill_rect(cr, 20.0 + cpu_frac(st) * (w - 40.0) - 2.0, h - 12.5, 4.0, 5.0, ar, ag, ab, 0.92);

    text(cr, 12.0, 12.0, "OP-1 // FIELD", ar, ag, ab, 0.92, 7.8, true);
    text(cr, w - 88.0, 12.0, &format!("BPM {:03.0}  T{:02.0}", 72.0 + st.cpu_pct * 0.9, temp_val(st)), fr, fg, fb, 0.72, 7.2, true);
    text(cr, 50.0, h - 6.0, &format!("WS{:02}  {}", st.active_ws, st.uptime), fr, fg, fb, 0.52, 6.8, false);
}

/// Cassette Deck 80s — reels driven by CPU, tape window, twin VU meters.
pub fn draw_cassette_tape(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.13);

    // Cassette shell.
    let pad = 10.0;
    let cw = w - pad * 2.0;
    let ch = h - pad * 2.0;
    rrect(cr, pad, pad, cw, ch, 8.0);
    cr.set_source_rgba(fr, fg, fb, 0.08);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(ar, ag, ab, 0.62);
    cr.set_line_width(1.4);
    let _ = cr.stroke();

    // Tape window strip and label band.
    fill_rect(cr, pad + 18.0, pad + ch * 0.28, cw - 36.0, ch * 0.34, ar, ag, ab, 0.16);
    fill_rect(cr, pad + 18.0, pad + 7.0, cw - 36.0, ch * 0.16, ar, ag, ab, 0.24);
    text(cr, pad + 24.0, pad + 18.0, "SIDE A // SOBERANO MIXTAPE", fr, fg, fb, 0.84, 7.6, true);
    text(cr, pad + cw - 54.0, pad + 18.0, &format!("WS{:02}", st.active_ws), ar, ag, ab, 0.90, 7.6, true);

    // Reels with spokes rotating by CPU load.
    let ry = pad + ch * 0.47;
    for (rx, dir) in [
        (pad + cw * 0.28, 1.0f64),
        (pad + cw * 0.72, -0.8f64),
    ] {
        let rr = (ch * 0.18).max(11.0);
        stroke_circle(cr, rx, ry, rr, ar, ag, ab, 0.88, 1.8);
        stroke_circle(cr, rx, ry, rr * 0.34, fr, fg, fb, 0.60, 1.2);
        let spin = dir * (cpu_frac(st) * TAU * 1.5);
        for s in 0..6 {
            let a = spin + s as f64 * TAU / 6.0;
            line(cr, rx + a.cos() * rr * 0.36, ry + a.sin() * rr * 0.36, rx + a.cos() * rr * 0.86, ry + a.sin() * rr * 0.86, ar, ag, ab, 0.60, 1.4);
        }
        fill_circle(cr, rx, ry, 2.0, fr, fg, fb, 0.85);
    }

    // Twin VU meters (CPU left, RAM right) along the bottom.
    let vu_y = h - 13.0;
    segments(cr, pad + 18.0, vu_y, cw * 0.32, 5.0, cpu_frac(st), 10, ar, ag, ab, fr, fg, fb);
    segments(cr, pad + cw - 18.0 - cw * 0.32, vu_y, cw * 0.32, 5.0, ram_frac(st), 10, ar, ag, ab, fr, fg, fb);
    text(cr, pad + 18.0, vu_y - 4.0, "VU-C", fr, fg, fb, 0.56, 6.6, true);
    text(cr, pad + cw - 44.0, vu_y - 4.0, "VU-M", fr, fg, fb, 0.56, 6.6, true);
    text(cr, w * 0.5 - 22.0, vu_y - 4.0, &format!("{:02.0}:{:02.0}", 0.0, 30.0 + cpu_frac(st) * 29.0), ar, ag, ab, 0.86, 6.8, true);
}

/// Amber VFD Rack — vacuum fluorescent spectrum bars and peak hold.
pub fn draw_vfd_rack(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.12);

    // Rack ears with screws.
    for ex in [4.0, w - 10.0] {
        fill_rect(cr, ex, 6.0, 6.0, h - 12.0, fr, fg, fb, 0.10);
        for sy in [12.0, h * 0.5, h - 12.0] {
            stroke_circle(cr, ex + 3.0, sy, 1.8, fr, fg, fb, 0.55, 1.0);
        }
    }

    // VFD spectrum: live audio bands when available, else CPU history.
    let x0 = 26.0;
    let x1 = w - 26.0;
    let base_y = h - 22.0;
    let max_h = h - 46.0;
    let bars = 16usize;
    let gap = 3.0;
    let bw = ((x1 - x0) - gap * (bars - 1) as f64) / bars as f64;
    let has_audio = st.audio_bands.iter().any(|v| *v > 0.01);
    for i in 0..bars {
        let frac = if has_audio {
            st.audio_bands[i].clamp(0.0, 1.0)
        } else {
            st.cpu_hist[(i * (st.cpu_hist.len() / bars)).min(st.cpu_hist.len() - 1)] / 100.0
        };
        let bh = (frac * max_h).max(3.0);
        let bx = x0 + i as f64 * (bw + gap);
        // Segmented VFD cells.
        let cell = 5.0;
        let cells = (bh / cell).max(1.0) as usize;
        for c in 0..cells {
            let cy = base_y - c as f64 * cell - 3.0;
            let a = if has_audio { 0.88 } else { 0.62 };
            fill_rect(cr, bx, cy, bw, 3.0, ar, ag, ab, a);
        }
    }
    line(cr, x0, base_y + 1.0, x1, base_y + 1.0, ar, ag, ab, 0.55, 1.2);

    // Peak line and readouts.
    let peak = st.audio_peak.max(cpu_frac(st) * 0.6);
    let peak_y = base_y - peak * max_h - 4.0;
    line(cr, x0, peak_y, x1, peak_y, fr, fg, fb, 0.42, 1.0);
    text(cr, 26.0, 17.0, "VFD-80 // RACK 04", ar, ag, ab, 0.92, 8.2, true);
    text(cr, w - 118.0, 17.0, &format!("CPU {:03.0}%  T {:02.0}°C", st.cpu_pct, temp_val(st)), fr, fg, fb, 0.76, 7.8, true);
    text(cr, 26.0, h - 7.0, &format!("CH {:02}  MEM {:.1}G  {}", (st.active_ws.clamp(1, 16)) as u32, st.ram_used_g, st.uptime), fr, fg, fb, 0.60, 7.2, false);
}

/// Phosphor P39 Matrix — CRT scanlines, glyph columns and a phosphor glow.
pub fn draw_phosphor_matrix(cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    let (w, h) = (w as f64, h as f64);
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    plate(cr, w, h, st, 0.14);

    // Scanlines.
    let mut sy = 0.0;
    while sy < h {
        line(cr, 1.0, sy, w - 1.0, sy, fr, fg, fb, 0.06, 1.0);
        sy += 3.0;
    }

    // Glyph rain columns; deterministic per column and tick so it moves with load.
    let glyphs = ['0', '1', 'x', '7', 'a', 'f', '9', 'e', 'c', '3', 'd', '5'];
    let cols = ((w - 20.0) / 11.0) as i32;
    let tick = (st.cpu_pct * 0.35) as i32;
    for col in 0..cols {
        let gx = 12.0 + col as f64 * 11.0;
        let speed = 1 + (col * 7 + tick) % 3;
        let head = ((col * 13 + tick * speed) % ((h as i32 / 11).max(1))) as f64;
        for row in 0..((h - 22.0) / 11.0) as i32 {
            let gy = 16.0 + row as f64 * 11.0;
            let dist = (head - row as f64).abs();
            if dist < 6.0 {
                let ch = glyphs[(col as usize * 5 + row as usize * 3 + tick as usize) % glyphs.len()];
                let a = (1.0 - dist / 6.0).clamp(0.08, 1.0) * 0.72;
                text(cr, gx, gy, &ch.to_string(), ar, ag, ab, a, 8.5, dist < 1.0);
            }
        }
    }

    // CRT vignette frame and center readout.
    stroke_rect(cr, 1.0, 1.0, w - 2.0, h - 2.0, ar, ag, ab, 0.38, 1.4);
    fill_rect(cr, 14.0, h * 0.5 - 9.0, 132.0, 15.0, fr, fg, fb, 0.72);
    text(cr, 18.0, h * 0.5 + 2.0, &format!("P39 MATRIX {:03.0}%", st.cpu_pct), ar, ag, ab, 0.95, 7.8, true);
    text(cr, 12.0, 12.0, "TERMINAL // 0x00A3", ar, ag, ab, 0.72, 7.0, true);
    text(cr, w - 88.0, h - 8.0, &format!("MEM {:.1}G  WS{:02}", st.ram_used_g, st.active_ws), fr, fg, fb, 0.62, 7.2, false);
}
