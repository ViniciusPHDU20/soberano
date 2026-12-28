//! Dedicated Cairo HUD instruments for the 14 bespoke material, daylight & hardware Store themes.
//! Strict layer hygiene:
//!   - 6 continuous thin edge strips (`Layer::Top`, `auto_exclusive_zone_enable`) live strictly
//!     inside reserved compositor margins (`YamanoteStation`, `EinkFolio`, `CassetteDeck`,
//!     `CadSchematic`, `VfdSpectrum`, `HydrophoneStrip`).
//!   - 8 desktop corner stamps/scopes/wireframes (`Layer::Bottom`, `exclusive_zone = 0`) float
//!     under opened windows so apps are NEVER obscured (`RuledMarginalia`, `Op1Scope`,
//!     `CeladonSeal`, `AlpineCompass`, `CopperAstrolabe`, `AcrylicRings`, `PhosphorMatrix`,
//!     `TerracottaSundial`).

use gtk4::cairo;
use gtk4::glib;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::creative_fx;
use crate::store_huds::{draw_sparkline, draw_text_centered, draw_text_right, rounded_rect};
use crate::{adaptive_hud_bg, draw_text, is_light_bg, HudState};

fn hi_col(st: &HudState) -> (f64, f64, f64) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg, fb) = st.fg;
    (ar * 0.55 + fr * 0.45, ag * 0.55 + fg * 0.45, ab * 0.55 + fb * 0.45)
}

fn paper_or_dark_bg(st: &HudState, light_alpha: f64, dark_alpha: f64) -> (f64, f64, f64, f64) {
    if is_light_bg(st.bg) {
        (
            (st.bg.0 * 0.96 + 0.04).clamp(0.0, 1.0),
            (st.bg.1 * 0.96 + 0.04).clamp(0.0, 1.0),
            (st.bg.2 * 0.96 + 0.04).clamp(0.0, 1.0),
            light_alpha,
        )
    } else {
        adaptive_hud_bg(st, dark_alpha)
    }
}

// ============================================================================
// 1. Yamanote Shinjuku Station Enamel Strip (`file (5).enc` — Top 42px Exclusive)
//    Clean bright railway station plate with hard 2px border, multi-color line
//    bars, route stops (1)-(9), station kanji 新宿 and live telemetry.
// ============================================================================
pub fn draw_yamanote_station(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let light = is_light_bg(st.bg);

    // Full enamel plate
    if light {
        cr.set_source_rgba(0.985, 0.985, 0.980, 0.98);
    } else {
        let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.94);
        cr.set_source_rgba(hr, hg, hb, ha);
    }
    cr.rectangle(0.0, 0.0, w, h - 2.0);
    let _ = cr.fill();

    // Bottom crisp hard 2px architectural black ink border rule
    let ink = if light { (0.06, 0.06, 0.07) } else { (fr, fg_c, fb) };
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.92);
    cr.set_line_width(2.0);
    cr.move_to(0.0, h - 1.0);
    cr.line_to(w, h - 1.0);
    let _ = cr.stroke();

    // Left JR Yamanote Railway Tri-Color Vertical/Horizontal Identification Blocks
    cr.set_source_rgba(ar, ag, ab, 0.96);
    cr.rectangle(0.0, 0.0, 8.0, h - 2.0);
    let _ = cr.fill();
    cr.set_source_rgba(er, eg, eb, 0.92);
    cr.rectangle(8.0, 0.0, 4.0, h - 2.0);
    let _ = cr.fill();

    // Left Station Badge: JY17 · 新宿 · SHINJUKU
    draw_text(
        cr,
        22.0,
        17.5,
        "JY-17  新宿  SHINJUKU",
        ink.0,
        ink.1,
        ink.2,
        0.96,
        10.2,
        true,
        false,
    );
    let focus = if st.has_win {
        st.win_class.to_uppercase()
    } else {
        "YAMANOTE DESK".into()
    };
    let sf: String = focus.chars().take(20).collect();
    draw_text(cr, 22.0, 32.5, &sf, ar, ag, ab, 0.94, 8.2, true, true);

    // Center Railway Line Route Track (1)──(2)──...──(9)
    let cx = w * 0.5;
    let span = (w - 580.0).clamp(220.0, 460.0);
    let x0 = cx - span * 0.5;
    let x1 = cx + span * 0.5;
    let track_y = h * 0.5 - 1.0;

    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.28);
    cr.set_line_width(2.2);
    cr.move_to(x0, track_y);
    cr.line_to(x1, track_y);
    let _ = cr.stroke();

    // Highlight active route segment up to active_ws
    let active = st.active_ws.clamp(1, 9) as usize;
    let act_x = x0 + ((active - 1) as f64 / 8.0) * span;
    cr.set_source_rgba(ar, ag, ab, 0.92);
    cr.set_line_width(3.0);
    cr.move_to(x0, track_y);
    cr.line_to(act_x, track_y);
    let _ = cr.stroke();

    for i in 1..=9 {
        let sx = x0 + ((i - 1) as f64 / 8.0) * span;
        let is_act = i == active;
        let r = if is_act { 8.5 } else { 6.0 };
        cr.set_source_rgba(
            if light { 1.0 } else { 0.10 },
            if light { 1.0 } else { 0.11 },
            if light { 1.0 } else { 0.13 },
            1.0,
        );
        cr.arc(sx, track_y, r, 0.0, TAU);
        let _ = cr.fill();

        cr.set_source_rgba(
            if is_act { ar } else { ink.0 },
            if is_act { ag } else { ink.1 },
            if is_act { ab } else { ink.2 },
            if is_act { 1.0 } else { 0.68 },
        );
        cr.set_line_width(if is_act { 2.0 } else { 1.2 });
        cr.arc(sx, track_y, r, 0.0, TAU);
        let _ = cr.stroke();

        draw_text_centered(
            cr,
            sx,
            track_y + 3.2,
            &format!("{i}"),
            if is_act { ar } else { ink.0 },
            if is_act { ag } else { ink.1 },
            if is_act { ab } else { ink.2 },
            if is_act { 1.0 } else { 0.85 },
            if is_act { 8.4 } else { 7.0 },
            true,
            true,
        );
    }

    // Right Platform Telemetry Signboard
    let (hh, mm, _ss) = glib::DateTime::now_local()
        .map(|dt| (dt.hour(), dt.minute(), dt.second()))
        .unwrap_or((0, 0, 0));
    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "OK".into());
    draw_text_right(
        cr,
        w - 18.0,
        17.5,
        &format!("PLATFORM {:02}  ·  {:02}:{:02}", st.active_ws.max(1), hh, mm),
        ink.0,
        ink.1,
        ink.2,
        0.96,
        9.4,
        true,
        true,
    );
    draw_text_right(
        cr,
        w - 18.0,
        32.5,
        &format!("CPU {:02.0}%  ·  MEM {:.1}G  ·  TEMP {t_s}", st.cpu_pct, st.ram_used_g),
        ink.0,
        ink.1,
        ink.2,
        0.74,
        8.0,
        false,
        true,
    );
}

// ============================================================================
// 2. Ruled Looseleaf Marginalia Stamp (`file.enc` — Layer::Bottom 270x74)
//    Crisp notebook paper block with red margin rule, blue ruling & ink shadow.
// ============================================================================
pub fn draw_ruled_marginalia(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let light = is_light_bg(st.bg);

    let bw = (w - 10.0).max(120.0);
    let bh = (h - 10.0).max(46.0);

    // Offset ink drop shadow
    cr.set_source_rgba(ar, ag, ab, 0.82);
    rounded_rect(cr, 6.0, 6.0, bw, bh, 4.0);
    let _ = cr.fill();

    // Cream / dark paper body
    let (pr, pg, pb, pa) = paper_or_dark_bg(st, 0.98, 0.90);
    cr.set_source_rgba(pr, pg, pb, pa);
    rounded_rect(cr, 3.0, 3.0, bw, bh, 4.0);
    let _ = cr.fill();

    // Horizontal ruled blue ink lines
    cr.set_source_rgba(ar, ag, ab, if light { 0.16 } else { 0.14 });
    cr.set_line_width(0.8);
    for row in 1..=3 {
        let ry = 3.0 + row as f64 * (bh / 4.0);
        cr.move_to(3.0, ry);
        cr.line_to(3.0 + bw, ry);
    }
    let _ = cr.stroke();

    // Classic vertical red looseleaf margin line
    cr.set_source_rgba(er, eg, eb, 0.72);
    cr.set_line_width(1.3);
    cr.move_to(26.0, 3.0);
    cr.line_to(26.0, 3.0 + bh);
    let _ = cr.stroke();

    // Outer 1.6px black-ink contour
    let ink = if light { (0.08, 0.09, 0.12) } else { (fr, fg_c, fb) };
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.92);
    cr.set_line_width(1.6);
    rounded_rect(cr, 3.0, 3.0, bw, bh, 4.0);
    let _ = cr.stroke();

    draw_text(
        cr,
        34.0,
        21.0,
        &format!("PAGE {:02} // FIELD NOTES", st.active_ws.max(1)),
        ink.0,
        ink.1,
        ink.2,
        0.96,
        9.6,
        true,
        false,
    );
    draw_text_right(
        cr,
        bw - 8.0,
        21.0,
        &format!("CPU {:02.0}% · {:.1}G", st.cpu_pct, st.ram_used_g),
        ar,
        ag,
        ab,
        0.95,
        8.0,
        true,
        true,
    );
    draw_sparkline(
        cr,
        34.0,
        27.0,
        bw - 44.0,
        bh - 32.0,
        &st.cpu_hist,
        st.accent,
        ink,
    );
}

// ============================================================================
// 3. Teenage Engineering OP-1 Anodized OLED Scope (Layer::Bottom 286x86)
//    Crisp high-contrast recessed dark OLED screen inset inside machined silver bezel.
// ============================================================================
pub fn draw_op1_scope(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (er, eg, eb) = st.err;

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(52.0);

    // Anodized silver outer shell frame
    rounded_rect(cr, bx, by, bw, bh, 7.0);
    cr.set_source_rgba(0.86, 0.87, 0.89, 0.95);
    let _ = cr.fill();
    cr.set_source_rgba(0.18, 0.20, 0.24, 0.90);
    cr.set_line_width(1.4);
    let _ = cr.stroke();

    // Gloss dark OLED screen recess
    rounded_rect(cr, bx + 8.0, by + 8.0, bw - 16.0, bh - 16.0, 4.0);
    cr.set_source_rgba(0.05, 0.055, 0.068, 0.98);
    let _ = cr.fill();

    // Four color-coded Teenage Engineering encoder dots at top right of OLED
    let dots = [
        (0.95, 0.32, 0.22),
        (0.28, 0.78, 0.56),
        (0.96, 0.96, 0.96),
        (ar, ag, ab),
    ];
    for (i, d) in dots.iter().enumerate() {
        cr.set_source_rgba(d.0, d.1, d.2, 0.94);
        cr.arc(bx + bw - 56.0 + i as f64 * 11.0, by + 20.0, 3.0, 0.0, TAU);
        let _ = cr.fill();
    }

    draw_text(
        cr,
        bx + 16.0,
        by + 23.0,
        &format!("OP-SYN // CH.{:02}", st.active_ws.max(1)),
        0.95,
        0.96,
        0.98,
        0.96,
        8.2,
        true,
        true,
    );

    // Live PipeWire 14-band vector synthesizer wave
    let wx0 = bx + 16.0;
    let ww = bw - 32.0;
    let mid_y = by + 49.0;
    cr.set_source_rgba(er, eg, eb, 0.88);
    cr.set_line_width(1.4);
    cr.new_path();
    let has_sig = st.audio_peak > 0.02;
    for i in 0..14 {
        let px = wx0 + (i as f64 / 13.0) * ww;
        let v = if has_sig {
            st.audio_bands[i]
        } else {
            0.12 + 0.10 * ((st.tick_seq as f64 * 0.4 + i as f64 * 0.7).sin().abs())
        };
        let py = mid_y + (if i % 2 == 0 { -1.0 } else { 1.0 }) * v.clamp(0.05, 1.0) * 14.0;
        if i == 0 {
            cr.move_to(px, py);
        } else {
            cr.line_to(px, py);
        }
    }
    let _ = cr.stroke();
    draw_text(
        cr,
        bx + 16.0,
        by + bh - 12.0,
        &format!("CPU {:02.0}% · MEM {:.1}G · UP {}", st.cpu_pct, st.ram_used_g, st.uptime),
        ar,
        ag,
        ab,
        0.85,
        7.2,
        true,
        true,
    );
}

// ============================================================================
// 4. E-Ink Broadsheet Colophon Rule (Bottom 26px Exclusive Edge Strip)
//    Pure typographic broadsheet footer with 1px ink rule, ZERO neon/glow.
// ============================================================================
pub fn draw_eink_folio(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (fr, fg_c, fb) = st.fg;
    let light = is_light_bg(st.bg);

    if light {
        cr.set_source_rgba(0.955, 0.949, 0.935, 0.98);
    } else {
        let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.96);
        cr.set_source_rgba(hr, hg, hb, ha);
    }
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    let ink = if light { (0.08, 0.08, 0.08) } else { (fr, fg_c, fb) };
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.78);
    cr.set_line_width(1.0);
    cr.move_to(14.0, 1.0);
    cr.line_to(w - 14.0, 1.0);
    let _ = cr.stroke();

    draw_text(
        cr,
        16.0,
        17.0,
        &format!("FOLIO SEC.{:02}  —  EDITION ARCH", st.active_ws.max(1)),
        ink.0,
        ink.1,
        ink.2,
        0.92,
        8.6,
        true,
        false,
    );

    let center = if st.has_win {
        format!("SUBJECT: {}", st.win_class.to_uppercase())
    } else {
        "SOBERANO TYPOGRAPHIC BROADSHEET".into()
    };
    draw_text_centered(cr, w * 0.5, 17.0, &center, ink.0, ink.1, ink.2, 0.76, 8.2, false, false);

    draw_text_right(
        cr,
        w - 16.0,
        17.0,
        &format!("PROC {:02.0}%  ·  MEM {:.1}/{:.0}G  ·  UP {}", st.cpu_pct, st.ram_used_g, st.ram_total_g, st.uptime),
        ink.0,
        ink.1,
        ink.2,
        0.86,
        8.2,
        false,
        true,
    );
}

// ============================================================================
// 5. Celadon Porcelain Vermilion Chop Seal (Top-Right 212x84 Layer::Bottom)
//    Glazed jade-white porcelain tablet with square vermilion chop seal & kanji.
// ============================================================================
pub fn draw_celadon_seal(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let light = is_light_bg(st.bg);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(52.0);

    rounded_rect(cr, bx, by, bw, bh, 8.0);
    if light {
        cr.set_source_rgba(0.925, 0.955, 0.940, 0.94);
    } else {
        let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.88);
        cr.set_source_rgba(hr, hg, hb, ha);
    }
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.54);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Vermilion artist's chop seal box on right
    let sx = bx + bw - 48.0;
    let sy = by + 16.0;
    rounded_rect(cr, sx, sy, 34.0, 34.0, 3.0);
    cr.set_source_rgba(er, eg, eb, 0.90);
    let _ = cr.fill();
    let kanji = crate::kanji_ws(st.active_ws);
    cr.select_font_face("IPAexGothic", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(18.0);
    let tx = cr
        .text_extents(kanji)
        .map(|e| (sx + 17.0) - (e.width() * 0.5 + e.x_bearing()))
        .unwrap_or(sx + 8.0);
    cr.set_source_rgba(0.98, 0.96, 0.93, 0.98);
    cr.move_to(tx, sy + 24.0);
    let _ = cr.show_text(kanji);
    cr.new_path();

    let ink = if light { (0.09, 0.16, 0.14) } else { (fr, fg_c, fb) };
    draw_text(cr, bx + 14.0, by + 24.0, "CELADON GLAZE", ar, ag, ab, 0.95, 8.4, true, false);
    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "CALM".into());
    draw_text(
        cr,
        bx + 14.0,
        by + 42.0,
        &format!("TEMP {t_s} · {:02.0}%", st.cpu_pct),
        ink.0,
        ink.1,
        ink.2,
        0.88,
        8.0,
        false,
        true,
    );
    draw_text(
        cr,
        bx + 14.0,
        by + 58.0,
        &format!("MEM {:.1}G · UP {}", st.ram_used_g, st.uptime),
        ink.0,
        ink.1,
        ink.2,
        0.70,
        7.4,
        false,
        true,
    );
}

// ============================================================================
// 6. Alpine Sunlit Compass Card (Bottom-Right 250x74 Layer::Bottom)
//    Crisp high-altitude Swiss signage compass + network vector card.
// ============================================================================
pub fn draw_alpine_compass(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let light = is_light_bg(st.bg);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(46.0);

    rounded_rect(cr, bx, by, bw, bh, 4.0);
    let (sr, sg, sb, sa) = paper_or_dark_bg(st, 0.96, 0.88);
    cr.set_source_rgba(sr, sg, sb, sa);
    let _ = cr.fill();
    let ink = if light { (0.07, 0.10, 0.14) } else { (fr, fg_c, fb) };
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.34);
    cr.set_line_width(1.1);
    let _ = cr.stroke();

    // Left compass rose
    let cx = bx + 34.0;
    let cy = by + bh * 0.5;
    let r = 20.0;
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.36);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.stroke();

    let bear = ((st.active_ws as f64) * 38.0 + st.cpu_pct * 1.4).to_radians() - FRAC_PI_2;
    cr.set_source_rgba(er, eg, eb, 0.92);
    cr.set_line_width(2.0);
    cr.move_to(cx, cy);
    cr.line_to(cx + (r - 2.0) * bear.cos(), cy + (r - 2.0) * bear.sin());
    let _ = cr.stroke();

    draw_text(
        cr,
        bx + 66.0,
        by + 25.0,
        &format!("ALPINE ROUTE // S{:02}", st.active_ws.max(1)),
        ink.0,
        ink.1,
        ink.2,
        0.96,
        9.6,
        true,
        false,
    );
    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    draw_text(
        cr,
        bx + 66.0,
        by + 44.0,
        &format!("CPU {:02.0}% · MEM {:.1}G · ↓{rx_s}", st.cpu_pct, st.ram_used_g),
        ar,
        ag,
        ab,
        0.92,
        7.8,
        true,
        true,
    );
}

// ============================================================================
// 7. 80s Analog Cassette Transport Strip (`file (1).enc` — Bottom 28px Exclusive)
//    Slim bottom transport bar with twin spinning mini reels + live VU meter.
// ============================================================================
pub fn draw_cassette_deck(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;
    let hi = hi_col(st);

    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.94);
    cr.set_source_rgba(hr, hg, hb, ha);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(ar, ag, ab, 0.65);
    cr.set_line_width(1.2);
    cr.move_to(0.0, 1.0);
    cr.line_to(w, 1.0);
    let _ = cr.stroke();

    // Twin spinning mini reels at bottom left
    let ang = (st.tick_seq as f64) * 0.45;
    for rx in [22.0, 52.0] {
        let ry = h * 0.5;
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.90);
        cr.set_line_width(1.2);
        cr.arc(rx, ry, 7.5, 0.0, TAU);
        let _ = cr.stroke();
        for s in 0..3 {
            let a = ang + s as f64 * (TAU / 3.0);
            cr.move_to(rx, ry);
            cr.line_to(rx + 6.5 * a.cos(), ry + 6.5 * a.sin());
        }
        let _ = cr.stroke();
    }

    let label = if st.has_win {
        format!("TAPE A-90  ·  SIDE {}  ·  {}", st.active_ws.max(1), st.win_class.to_uppercase())
    } else {
        format!("TAPE A-90  ·  SIDE {}  ·  DOLBY-B NOISE REDUCTION", st.active_ws.max(1))
    };
    draw_text(cr, 72.0, 18.0, &label, hi.0, hi.1, hi.2, 0.94, 8.2, true, true);

    // Compact LED VU meter right of center
    let vx0 = (w - 390.0).max(w * 0.52);
    for i in 0..12 {
        let level = if st.audio_peak > 0.02 {
            (st.audio_peak * 12.0) as usize
        } else {
            ((st.cpu_pct / 100.0) * 12.0).round() as usize
        };
        let lx = vx0 + i as f64 * 9.0;
        let lit = i < level.max(1);
        let col = if i >= 9 {
            (er, eg, eb)
        } else if i >= 6 {
            (0.98, 0.78, 0.25)
        } else {
            (ar, ag, ab)
        };
        cr.set_source_rgba(col.0, col.1, col.2, if lit { 0.92 } else { 0.16 });
        cr.rectangle(lx, 9.0, 6.0, 10.0);
        let _ = cr.fill();
    }

    draw_text_right(
        cr,
        w - 14.0,
        18.0,
        &format!("CPU {:02.0}%  ·  MEM {:.1}G  ·  CNT {}", st.cpu_pct, st.ram_used_g, st.uptime),
        fr,
        fg_c,
        fb,
        0.88,
        8.0,
        true,
        true,
    );
}

// ============================================================================
// 8. Cyanotype CAD Title Block Strip (`file (2).enc` — Top 26px Exclusive)
//    1px hairline architectural blueprint header with scale ruler ticks.
// ============================================================================
pub fn draw_cad_schematic(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.94);
    cr.set_source_rgba(hr, hg, hb, ha);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // Cyanotype hairline border + subtle ruler ticks every 40px
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.72);
    cr.set_line_width(1.0);
    cr.move_to(0.0, h - 1.0);
    cr.line_to(w, h - 1.0);
    let mut rx = 20.0;
    while rx < w - 20.0 {
        cr.move_to(rx, h - 4.0);
        cr.line_to(rx, h - 1.0);
        rx += 40.0;
    }
    let _ = cr.stroke();

    draw_text(
        cr,
        14.0,
        17.0,
        &format!("DWG NO. S{:02}  //  ARCH CYANOTYPE", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        8.4,
        true,
        true,
    );

    let dim_s = if st.has_win {
        format!("VIEWPORT {}×{} PX  ·  {}", st.win_w, st.win_h, st.win_class.to_uppercase())
    } else {
        format!("CANVAS {:.0}×{:.0} PX  ·  SCALE 1:100", st.mon_w, st.mon_h)
    };
    draw_text_centered(cr, w * 0.5, 17.0, &dim_s, ar, ag, ab, 0.90, 8.2, true, true);

    draw_text_right(
        cr,
        w - 14.0,
        17.0,
        &format!("LOAD {}  ·  MEM {:.1}G  ·  UP {}", st.load_1m, st.ram_used_g, st.uptime),
        fr,
        fg_c,
        fb,
        0.88,
        8.0,
        true,
        true,
    );
}

// ============================================================================
// 9. Amber VFD Vacuum Fluorescent Spectrum Deck (Bottom 28px Exclusive)
//    Teal+Amber phosphor rack analyzer driven live by PipeWire spectrum.
// ============================================================================
pub fn draw_vfd_spectrum(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let (er, eg, eb) = st.err;

    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.96);
    cr.set_source_rgba(hr, hg, hb, ha);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(ar, ag, ab, 0.58);
    cr.set_line_width(1.1);
    cr.move_to(0.0, 1.0);
    cr.line_to(w, 1.0);
    let _ = cr.stroke();

    draw_text(
        cr,
        14.0,
        18.0,
        &format!("VFD-14  //  CH.{:02}  ·  +0.0 dB", st.active_ws.max(1)),
        ar,
        ag,
        ab,
        0.96,
        8.4,
        true,
        true,
    );

    // Centered 14 phosphor bar stacks (segmented vacuum grid)
    let bx0 = w * 0.5 - 126.0;
    let has_sig = st.audio_peak > 0.02;
    for b in 0..14 {
        let bx = bx0 + b as f64 * 18.0;
        let val = if has_sig {
            st.audio_bands[b]
        } else {
            0.20 + 0.55 * (st.cpu_pct / 100.0) * (0.5 + 0.5 * ((b as f64 * 0.6 + st.tick_seq as f64 * 0.5).sin().abs()))
        };
        let bars = (val.clamp(0.05, 1.0) * 5.0).round() as usize;
        for row in 0..5 {
            let ry = h - 5.0 - row as f64 * 4.0;
            let lit = row < bars;
            let col = if row == 4 { (er, eg, eb) } else { (ar, ag, ab) };
            cr.set_source_rgba(col.0, col.1, col.2, if lit { 0.92 } else { 0.14 });
            cr.rectangle(bx, ry - 2.5, 13.0, 2.6);
            let _ = cr.fill();
        }
    }

    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "VAC".into());
    draw_text_right(
        cr,
        w - 14.0,
        18.0,
        &format!("TEMP {t_s}  ·  CPU {:02.0}%  ·  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.90,
        8.2,
        true,
        true,
    );
}

// ============================================================================
// 10. Copper Astrolabe Rotary Horizon Dial (Bottom-Right 264x90 Layer::Bottom)
//     Engraved brass/verdigris horology dial + Swatch .beats & GMST meridian.
// ============================================================================
pub fn draw_copper_astrolabe(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(58.0);

    rounded_rect(cr, bx, by, bw, bh, 5.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.88);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.56);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    let ch = creative_fx::chronos_now(st.cpu_pct);
    let cx = bx + 42.0;
    let cy = by + bh * 0.5;
    let r = 28.0;

    cr.set_source_rgba(ar, ag, ab, 0.65);
    cr.set_line_width(1.1);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.stroke();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.42);
    cr.arc(cx, cy, r * 0.65, 0.0, TAU);
    let _ = cr.stroke();

    // Sidereal brass hand
    let g_ang = ch.gmst_deg.to_radians() - FRAC_PI_2;
    cr.set_source_rgba(ar, ag, ab, 0.96);
    cr.set_line_width(1.6);
    cr.move_to(cx, cy);
    cr.line_to(cx + (r - 4.0) * g_ang.cos(), cy + (r - 4.0) * g_ang.sin());
    let _ = cr.stroke();

    draw_text(
        cr,
        bx + 82.0,
        by + 25.0,
        &format!("SWATCH @{:05.1}", ch.beats),
        ar,
        ag,
        ab,
        0.96,
        9.4,
        true,
        true,
    );
    draw_text(
        cr,
        bx + 82.0,
        by + 44.0,
        &format!("GMST {:05.1}° · UTC {}", ch.gmst_deg, ch.utc_hm),
        hi.0,
        hi.1,
        hi.2,
        0.90,
        8.0,
        false,
        true,
    );
    draw_text(
        cr,
        bx + 82.0,
        by + 62.0,
        &format!("CPU {:02.0}% · MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.74,
        7.4,
        false,
        true,
    );
}

// ============================================================================
// 11. Acrylic Studio Hairline Rings (Bottom-Right 232x80 Layer::Bottom)
//     Ultra-clean light translucent concentric vector rings, zero heavy borders.
// ============================================================================
pub fn draw_acrylic_rings(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let light = is_light_bg(st.bg);
    let ink = if light { (0.12, 0.16, 0.24) } else { (fr, fg_c, fb) };

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(52.0);

    rounded_rect(cr, bx, by, bw, bh, 12.0);
    if light {
        cr.set_source_rgba(0.97, 0.98, 1.0, 0.68);
    } else {
        let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.70);
        cr.set_source_rgba(hr, hg, hb, ha);
    }
    let _ = cr.fill();
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.18);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Two light hairline telemetry rings
    let draw_thin_ring = |cx: f64, cy: f64, frac: f64, lbl: &str, val: &str| {
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.14);
        cr.set_line_width(2.0);
        cr.arc(cx, cy, 19.0, 0.0, TAU);
        let _ = cr.stroke();
        cr.set_source_rgba(ar, ag, ab, 0.92);
        cr.set_line_width(2.2);
        cr.arc(cx, cy, 19.0, -FRAC_PI_2, -FRAC_PI_2 + frac.clamp(0.03, 1.0) * TAU);
        let _ = cr.stroke();
        draw_text_centered(cr, cx, cy + 2.5, val, ink.0, ink.1, ink.2, 0.94, 7.8, true, true);
        draw_text_centered(cr, cx, cy + 12.0, lbl, ink.0, ink.1, ink.2, 0.62, 6.0, false, true);
    };

    let ram_frac = if st.ram_total_g > 0.1 {
        st.ram_used_g / st.ram_total_g
    } else {
        0.0
    };
    draw_thin_ring(bx + 38.0, by + bh * 0.5, st.cpu_pct / 100.0, "CPU", &format!("{:02.0}%", st.cpu_pct));
    draw_thin_ring(bx + 94.0, by + bh * 0.5, ram_frac, "MEM", &format!("{:.1}G", st.ram_used_g));

    draw_text(
        cr,
        bx + 128.0,
        by + 28.0,
        &format!("SPACE {:02}", st.active_ws.max(1)),
        ar,
        ag,
        ab,
        0.95,
        8.2,
        true,
        false,
    );
    draw_text(
        cr,
        bx + 128.0,
        by + 46.0,
        &format!("{}HZ", st.mon_hz),
        ink.0,
        ink.1,
        ink.2,
        0.78,
        7.6,
        false,
        true,
    );
}

// ============================================================================
// 12. P39 CRT Phosphor Wireframe Trace (Top-Right 274x88 Layer::Bottom)
//     100% BOXLESS raw glowing green vector waveform directly over desktop.
// ============================================================================
pub fn draw_phosphor_matrix(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;

    // Crosshair calibration axis (no rectangular box!)
    cr.set_source_rgba(ar, ag, ab, 0.24);
    cr.set_line_width(0.8);
    cr.move_to(6.0, h * 0.52);
    cr.line_to(w - 6.0, h * 0.52);
    cr.move_to(w * 0.5, 16.0);
    cr.line_to(w * 0.5, h - 18.0);
    let _ = cr.stroke();

    // Phosphor bloom trace + sharp beam
    let trace_path = || {
        cr.new_path();
        let steps = 42;
        let t = (st.tick_seq as f64) * 0.38;
        let amp = (st.audio_peak * 22.0).max(5.0 + st.cpu_pct * 0.14).min(24.0);
        for i in 0..=steps {
            let p = i as f64 / steps as f64;
            let px = 8.0 + p * (w - 16.0);
            let env = (p * PI).sin();
            let band_idx = ((p * 13.0) as usize).min(13);
            let mod_b = st.audio_bands[band_idx] * 8.0;
            let py = h * 0.52 + ((p * 11.0 + t).sin() * (amp + mod_b) * env);
            if i == 0 {
                cr.move_to(px, py);
            } else {
                cr.line_to(px, py);
            }
        }
    };

    trace_path();
    cr.set_source_rgba(ar, ag, ab, 0.28);
    cr.set_line_width(4.2);
    let _ = cr.stroke();

    trace_path();
    cr.set_source_rgba(fr, fg_c, fb, 0.96);
    cr.set_line_width(1.3);
    let _ = cr.stroke();

    draw_text(
        cr,
        8.0,
        14.0,
        &format!("[CRT-P39 // WS.{:02}]", st.active_ws.max(1)),
        ar,
        ag,
        ab,
        0.92,
        8.0,
        true,
        true,
    );
    draw_text_right(
        cr,
        w - 8.0,
        h - 4.0,
        &format!("[CPU {:02.0}%  MEM {:.1}G]", st.cpu_pct, st.ram_used_g),
        ar,
        ag,
        ab,
        0.86,
        7.6,
        true,
        true,
    );
}

// ============================================================================
// 13. Terracotta Fired Clay Solar Dial (Bottom-Right 252x86 Layer::Bottom)
//     Warm matte architectural sundial arc + thermal clay horizon readout.
// ============================================================================
pub fn draw_terracotta_sundial(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);
    let light = is_light_bg(st.bg);

    let bx = 4.0;
    let by = 4.0;
    let bw = (w - 8.0).max(120.0);
    let bh = (h - 8.0).max(52.0);

    rounded_rect(cr, bx, by, bw, bh, 6.0);
    if light {
        cr.set_source_rgba(0.95, 0.90, 0.84, 0.94);
    } else {
        cr.set_source_rgba(0.145, 0.085, 0.062, 0.88);
    }
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.44);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    // Solar gnomon semi-circular horizon arc on left
    let sx = bx + 42.0;
    let sy = by + bh - 18.0;
    let r = 28.0;
    cr.set_source_rgba(fr, fg_c, fb, 0.24);
    cr.set_line_width(1.6);
    cr.arc(sx, sy, r, PI, TAU);
    let _ = cr.stroke();

    let hour_f = glib::DateTime::now_local()
        .map(|dt| (dt.hour() as f64 + dt.minute() as f64 / 60.0) / 24.0)
        .unwrap_or(0.5);
    let sun_ang = PI + hour_f.clamp(0.05, 0.95) * PI;
    cr.set_source_rgba(ar, ag, ab, 0.96);
    cr.arc(sx + r * sun_ang.cos(), sy + r * sun_ang.sin(), 4.2, 0.0, TAU);
    let _ = cr.fill();

    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "KILN".into());
    draw_text(
        cr,
        bx + 84.0,
        by + 28.0,
        &format!("SOLAR KILN // S{:02}", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        9.6,
        true,
        false,
    );
    draw_text(
        cr,
        bx + 84.0,
        by + 46.0,
        &format!("THERM {t_s} · CPU {:02.0}%", st.cpu_pct),
        ar,
        ag,
        ab,
        0.90,
        8.0,
        true,
        true,
    );
    draw_text(
        cr,
        bx + 84.0,
        by + 62.0,
        &format!("MEM {:.1}G · UP {}", st.ram_used_g, st.uptime),
        fr,
        fg_c,
        fb,
        0.74,
        7.2,
        false,
        true,
    );
}

// ============================================================================
// 14. Arctic Sub-Glacial Hydrophone Strip (Bottom 26px Exclusive Edge Strip)
//     Full-span thin cyan hydrophone acoustic telemetry footer strip.
// ============================================================================
pub fn draw_hydrophone_strip(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);

    let (hr, hg, hb, ha) = adaptive_hud_bg(st, 0.92);
    cr.set_source_rgba(hr, hg, hb, ha);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(ar, ag, ab, 0.56);
    cr.set_line_width(1.0);
    cr.move_to(0.0, 1.0);
    cr.line_to(w, 1.0);
    let _ = cr.stroke();

    draw_text(
        cr,
        14.0,
        17.0,
        &format!("HYDROPHONE CH-{:02}  //  ARCTIC SONAR", st.active_ws.max(1)),
        hi.0,
        hi.1,
        hi.2,
        0.95,
        8.2,
        true,
        true,
    );

    // Center live sub-glacial acoustic waveform
    let wx0 = w * 0.5 - 120.0;
    let has_sig = st.audio_peak > 0.02;
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.set_line_width(1.2);
    cr.new_path();
    for i in 0..14 {
        let px = wx0 + (i as f64 / 13.0) * 240.0;
        let v = if has_sig {
            st.audio_bands[i]
        } else {
            0.12 + 0.16 * ((st.tick_seq as f64 * 0.35 + i as f64 * 0.65).sin().abs())
        };
        let py = h * 0.5 + (if i % 2 == 0 { -1.0 } else { 1.0 }) * v.clamp(0.05, 1.0) * 8.0;
        if i == 0 {
            cr.move_to(px, py);
        } else {
            cr.line_to(px, py);
        }
    }
    let _ = cr.stroke();

    let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
    draw_text_right(
        cr,
        w - 14.0,
        17.0,
        &format!("NET {rx_s}  ·  CPU {:02.0}%  ·  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        fr,
        fg_c,
        fb,
        0.88,
        8.0,
        true,
        true,
    );
}

// ============================================================================
// 15. Seraphim Ophanim Celestial Halo Altar (Bottom-Center 376x92 Layer::Bottom)
//     Interlocking eye-studded sacred rings + six feathered wing arcs + live
//     telemetry flanks. 100% Matugen-adaptive, zero hardcoded hex colors.
// ============================================================================
pub fn draw_ophanim_halo(cr: &cairo::Context, w: f64, h: f64, st: &HudState) {
    let (ar, ag, ab) = st.accent;
    let (fr, fg_c, fb) = st.fg;
    let hi = hi_col(st);
    let light = is_light_bg(st.bg);

    let cx = w * 0.5;
    let cy = h * 0.5;
    let phase = st.tick_seq as f64 * 0.22;
    let ram_frac = (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.0, 1.0);
    let cpu_frac = (st.cpu_pct / 100.0).clamp(0.0, 1.0);

    // Outer chamfered cathedral sanctuary wing plate
    let bx = 4.0;
    let by = 8.0;
    let bw = (w - 8.0).max(200.0);
    let bh = (h - 16.0).max(60.0);
    let (hr, hg, hb, ha) = adaptive_hud_bg(st, if light { 0.93 } else { 0.88 });
    rounded_rect(cr, bx, by, bw, bh, 14.0);
    cr.set_source_rgba(hr, hg, hb, ha);
    let _ = cr.fill();

    // Double gilded hairline sanctuary frame
    rounded_rect(cr, bx, by, bw, bh, 14.0);
    cr.set_source_rgba(ar, ag, ab, 0.72);
    cr.set_line_width(1.3);
    let _ = cr.stroke();
    rounded_rect(cr, bx + 3.5, by + 3.5, bw - 7.0, bh - 7.0, 11.0);
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.26);
    cr.set_line_width(0.7);
    let _ = cr.stroke();

    // Subtle 6-wing layered feathered arcs sweeping left & right from central wheel
    for side in [-1.0_f64, 1.0_f64] {
        for tier in 0..3 {
            let t = tier as f64;
            let spread = 34.0 + t * 24.0;
            let lift = -12.0 + t * 11.0 + (phase * 0.6 + t).sin() * 1.4;
            let x0 = cx + side * 34.0;
            let y0 = cy + (t - 1.0) * 6.5;
            let x1 = cx + side * (34.0 + spread * 0.55);
            let y1 = cy + lift - 10.0;
            let x2 = cx + side * (34.0 + spread);
            let y2 = cy + lift + 4.0;
            cr.new_path();
            cr.move_to(x0, y0);
            cr.curve_to(x1, y1, x2 - side * 12.0, y2 - 5.0, x2, y2);
            cr.set_source_rgba(ar, ag, ab, 0.34 - t * 0.08);
            cr.set_line_width(1.4 - t * 0.25);
            let _ = cr.stroke();
        }
    }

    // Central luminous aureole backing behind Ophanim wheel
    let wheel_r = (h * 0.41).min(38.0);
    let halo_grad = cairo::RadialGradient::new(cx, cy, 2.0, cx, cy, wheel_r + 10.0);
    halo_grad.add_color_stop_rgba(0.0, hi.0, hi.1, hi.2, 0.34);
    halo_grad.add_color_stop_rgba(0.55, ar, ag, ab, 0.16);
    halo_grad.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&halo_grad);
    cr.new_path();
    cr.arc(cx, cy, wheel_r + 10.0, 0.0, TAU);
    let _ = cr.fill();

    // Dark/light medallion disc so the interlocking rings pop crisply
    cr.new_path();
    cr.arc(cx, cy, wheel_r + 2.0, 0.0, TAU);
    cr.set_source_rgba(hr, hg, hb, 0.94);
    let _ = cr.fill();

    // Outer Ophanim ring + inner concentric ring
    cr.new_path();
    cr.arc(cx, cy, wheel_r, 0.0, TAU);
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.set_line_width(1.6);
    let _ = cr.stroke();

    cr.new_path();
    cr.arc(cx, cy, wheel_r * 0.72, 0.0, TAU);
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.56);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Two counter-tilted interlocking gyroscopic rings
    for &(tilt, dir) in &[(0.52_f64, 1.0_f64), (-0.52_f64, -1.0_f64)] {
        let _ = cr.save();
        cr.translate(cx, cy);
        cr.rotate(tilt + phase * 0.12 * dir);
        cr.scale(1.0, 0.42);
        cr.new_path();
        cr.arc(0.0, 0.0, wheel_r * 0.94, 0.0, TAU);
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.72);
        cr.set_line_width(1.4);
        let _ = cr.stroke();
        let _ = cr.restore();
    }

    // 8 watchful vesica-piscis eyes studded around the outer Ophanim wheel
    for i in 0..8 {
        let ang = (i as f64 / 8.0) * TAU + phase * 0.08;
        let ex = cx + ang.cos() * (wheel_r * 0.86);
        let ey = cy + ang.sin() * (wheel_r * 0.86);
        let _ = cr.save();
        cr.translate(ex, ey);
        cr.rotate(ang + PI * 0.5);
        cr.new_path();
        cr.move_to(-3.6, 0.0);
        cr.curve_to(-1.5, -2.1, 1.5, -2.1, 3.6, 0.0);
        cr.curve_to(1.5, 2.1, -1.5, 2.1, -3.6, 0.0);
        cr.close_path();
        cr.set_source_rgba(hi.0, hi.1, hi.2, 0.94);
        let _ = cr.fill();
        cr.new_path();
        cr.arc(0.0, 0.0, 1.15, 0.0, TAU);
        cr.set_source_rgba(st.bg.0, st.bg.1, st.bg.2, 0.95);
        let _ = cr.fill();
        let _ = cr.restore();
    }

    // Radiant 8-point central Seraph core star
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.96);
    for k in 0..8 {
        let a = k as f64 * (PI * 0.25) - phase * 0.06;
        let ray = if k % 2 == 0 { 11.5 + cpu_frac * 3.0 } else { 6.5 };
        cr.new_path();
        cr.move_to(cx, cy);
        cr.line_to(cx + a.cos() * ray, cy + a.sin() * ray);
        cr.set_line_width(if k % 2 == 0 { 1.35 } else { 0.85 });
        let _ = cr.stroke();
    }
    cr.new_path();
    cr.arc(cx, cy, 4.2, 0.0, TAU);
    cr.set_source_rgba(ar, ag, ab, 0.96);
    let _ = cr.fill();
    cr.new_path();
    cr.arc(cx, cy, 1.9, 0.0, TAU);
    cr.set_source_rgba(hi.0, hi.1, hi.2, 1.0);
    let _ = cr.fill();

    // Left Telemetry Flank: Ordo + CPU gauge + RAM
    let roman_ws = match st.active_ws.max(1) {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        _ => "X",
    };
    draw_text(
        cr,
        bx + 14.0,
        by + 23.0,
        &format!("OPHANIM · {roman_ws}"),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        9.4,
        true,
        false,
    );
    draw_text(
        cr,
        bx + 14.0,
        by + 41.0,
        &format!("CPU {:02.0}%  ·  MEM {:.1}G", st.cpu_pct, st.ram_used_g),
        ar,
        ag,
        ab,
        0.92,
        7.8,
        true,
        true,
    );
    // Split dual micro-bars (CPU top, RAM bottom)
    let bar_w = 112.0;
    cr.set_source_rgba(fr, fg_c, fb, 0.16);
    cr.rectangle(bx + 14.0, by + 50.0, bar_w, 3.0);
    cr.rectangle(bx + 14.0, by + 57.0, bar_w, 3.0);
    let _ = cr.fill();
    cr.set_source_rgba(ar, ag, ab, 0.92);
    cr.rectangle(bx + 14.0, by + 50.0, (bar_w * cpu_frac).max(4.0), 3.0);
    let _ = cr.fill();
    cr.set_source_rgba(hi.0, hi.1, hi.2, 0.80);
    cr.rectangle(bx + 14.0, by + 57.0, (bar_w * ram_frac).max(4.0), 3.0);
    let _ = cr.fill();

    // Right Telemetry Flank: Time + Thermal + Focus/Uptime
    let hm = glib::DateTime::now_local()
        .ok()
        .and_then(|dt| dt.format("%H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "00:00".to_string());
    let t_s = st.temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_else(|| "VIGIL".into());
    draw_text_right(
        cr,
        bx + bw - 14.0,
        by + 23.0,
        &format!("HORA {hm}"),
        hi.0,
        hi.1,
        hi.2,
        0.96,
        9.4,
        true,
        false,
    );
    draw_text_right(
        cr,
        bx + bw - 14.0,
        by + 41.0,
        &format!("IGNIS {t_s}  ·  UP {}", st.uptime),
        ar,
        ag,
        ab,
        0.92,
        7.8,
        true,
        true,
    );
    let focus = if st.has_win && !st.win_class.is_empty() {
        let short: String = st.win_class.chars().take(15).collect();
        short.to_uppercase()
    } else {
        let rx_s = creative_fx::format_rate_compact(st.net_rx_kbps);
        format!("SANCTUM · ↓{rx_s}")
    };
    draw_text_right(
        cr,
        bx + bw - 14.0,
        by + 60.0,
        &focus,
        fr,
        fg_c,
        fb,
        0.74,
        7.4,
        false,
        true,
    );
}
