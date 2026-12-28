//! Dedicated Cairo canvases for the 24 external Store dashboard profiles.
//! Every canvas adapts to the live Matugen accent (`st.accent_rgb`), foreground
//! (`st.fg_rgb`) and real telemetry (CPU/RAM/TEMP/uptime/audio bands/workspace).

use gtk4::cairo;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::metrics::{LiveTelemetry, HIST_LEN};

mod air;
mod machines;
mod organic;
mod retro;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasArt {
    AeroViewfinder,
    SolarisOrbit,
    AlpineCompass,
    CombineCitadel,
    ApertureIris,
    ArcticSonar,
    NeonGrid,
    YamanoteRail,
    Op1Scope,
    CassetteTape,
    VfdRack,
    PhosphorMatrix,
    ObsidianPillars,
    HevWings,
    CsReticle,
    AncientsOrb,
    ManncoGauge,
    CadBlueprint,
    CeladonSeal,
    KyotoMirror,
    LooseleafMargin,
    BroadsheetFolio,
    CopperAstrolabe,
    TerracottaSundial,
    OphanimChoir,
}

pub fn paint(art: CanvasArt, cr: &cairo::Context, w: i32, h: i32, st: &LiveTelemetry) {
    match art {
        CanvasArt::AeroViewfinder => air::draw_aero_viewfinder(cr, w, h, st),
        CanvasArt::SolarisOrbit => air::draw_solaris_orbit(cr, w, h, st),
        CanvasArt::AlpineCompass => air::draw_alpine_compass(cr, w, h, st),
        CanvasArt::CombineCitadel => air::draw_combine_citadel(cr, w, h, st),
        CanvasArt::ApertureIris => air::draw_aperture_iris(cr, w, h, st),
        CanvasArt::ArcticSonar => air::draw_arctic_sonar(cr, w, h, st),
        CanvasArt::NeonGrid => retro::draw_neon_grid(cr, w, h, st),
        CanvasArt::YamanoteRail => retro::draw_yamanote_rail(cr, w, h, st),
        CanvasArt::Op1Scope => retro::draw_op1_scope(cr, w, h, st),
        CanvasArt::CassetteTape => retro::draw_cassette_tape(cr, w, h, st),
        CanvasArt::VfdRack => retro::draw_vfd_rack(cr, w, h, st),
        CanvasArt::PhosphorMatrix => retro::draw_phosphor_matrix(cr, w, h, st),
        CanvasArt::ObsidianPillars => machines::draw_obsidian_pillars(cr, w, h, st),
        CanvasArt::HevWings => machines::draw_hev_wings(cr, w, h, st),
        CanvasArt::CsReticle => machines::draw_cs_reticle(cr, w, h, st),
        CanvasArt::AncientsOrb => machines::draw_ancients_orb(cr, w, h, st),
        CanvasArt::ManncoGauge => machines::draw_mannco_gauge(cr, w, h, st),
        CanvasArt::CadBlueprint => machines::draw_cad_blueprint(cr, w, h, st),
        CanvasArt::CeladonSeal => machines::draw_celadon_seal(cr, w, h, st),
        CanvasArt::KyotoMirror => organic::draw_kyoto_mirror(cr, w, h, st),
        CanvasArt::LooseleafMargin => organic::draw_looseleaf_margin(cr, w, h, st),
        CanvasArt::BroadsheetFolio => organic::draw_broadsheet_folio(cr, w, h, st),
        CanvasArt::CopperAstrolabe => organic::draw_copper_astrolabe(cr, w, h, st),
        CanvasArt::TerracottaSundial => organic::draw_terracotta_sundial(cr, w, h, st),
        CanvasArt::OphanimChoir => organic::draw_ophanim_choir(cr, w, h, st),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn text(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    s: &str,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    size: f64,
    bold: bool,
) {
    text_family(
        cr,
        x,
        y,
        s,
        r,
        g,
        b,
        a,
        size,
        bold,
        "JetBrainsMono Nerd Font",
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn text_family(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    s: &str,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    size: f64,
    bold: bool,
    family: &str,
) {
    cr.select_font_face(
        family,
        cairo::FontSlant::Normal,
        if bold {
            cairo::FontWeight::Bold
        } else {
            cairo::FontWeight::Normal
        },
    );
    cr.set_font_size(size);
    cr.set_source_rgba(r, g, b, a);
    cr.move_to(x, y);
    let _ = cr.show_text(s);
    cr.new_path();
}

pub(crate) fn text_width(cr: &cairo::Context, s: &str, size: f64) -> f64 {
    cr.set_font_size(size);
    cr.text_extents(s).map(|e| e.width()).unwrap_or(0.0)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn line(
    cr: &cairo::Context,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    lw: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.set_line_width(lw);
    cr.move_to(x1, y1);
    cr.line_to(x2, y2);
    let _ = cr.stroke();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_rect(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stroke_rect(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    lw: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.set_line_width(lw);
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();
}

pub(crate) fn rrect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, rad: f64) {
    let r = rad.min(w * 0.5).min(h * 0.5).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
    cr.close_path();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_circle(
    cr: &cairo::Context,
    cx: f64,
    cy: f64,
    rad: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.arc(cx, cy, rad.max(0.1), 0.0, TAU);
    let _ = cr.fill();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stroke_circle(
    cr: &cairo::Context,
    cx: f64,
    cy: f64,
    rad: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    lw: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.set_line_width(lw);
    cr.arc(cx, cy, rad.max(0.1), 0.0, TAU);
    let _ = cr.stroke();
}

/// Translucent plate under every canvas: works over light and dark card surfaces.
pub(crate) fn plate(cr: &cairo::Context, w: f64, h: f64, st: &LiveTelemetry, alpha: f64) {
    let (ar, ag, ab) = st.accent_rgb;
    let (fr, fg, fb) = st.fg_rgb;
    let grad = cairo::LinearGradient::new(0.0, 0.0, w, h);
    grad.add_color_stop_rgba(0.0, ar, ag, ab, alpha);
    grad.add_color_stop_rgba(0.55, fr, fg, fb, alpha * 0.28);
    grad.add_color_stop_rgba(1.0, ar, ag, ab, alpha * 0.65);
    let _ = cr.set_source(&grad);
    cr.rectangle(0.5, 0.5, w - 1.0, h - 1.0);
    let _ = cr.fill();
    stroke_rect(cr, 0.5, 0.5, w - 1.0, h - 1.0, ar, ag, ab, 0.34, 1.0);
}

pub(crate) fn ram_frac(st: &LiveTelemetry) -> f64 {
    (st.ram_used_g / st.ram_total_g.max(1.0)).clamp(0.0, 1.0)
}

pub(crate) fn temp_val(st: &LiveTelemetry) -> f64 {
    st.temp_c.unwrap_or(45.0)
}

pub(crate) fn cpu_frac(st: &LiveTelemetry) -> f64 {
    (st.cpu_pct / 100.0).clamp(0.0, 1.0)
}

/// Draws the CPU history polyline inside a rectangle. Keeps the caller free of
/// array plumbing while staying live on every 1.5 s refresh tick.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hist_line(
    cr: &cairo::Context,
    hist: &[f64; HIST_LEN],
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    lw: f64,
    max_val: f64,
) {
    cr.set_source_rgba(r, g, b, a);
    cr.set_line_width(lw);
    let n = hist.len();
    for (i, v) in hist.iter().enumerate() {
        let t = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
        let px = x + t * w;
        let py = y + h - ((*v / max_val).clamp(0.0, 1.0)) * h;
        if i == 0 {
            cr.move_to(px, py);
        } else {
            cr.line_to(px, py);
        }
    }
    let _ = cr.stroke();
}

/// Segmented LED/level meter; returns nothing, draws `segs` cells across `w`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn segments(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    frac: f64,
    segs: usize,
    ar: f64,
    ag: f64,
    ab: f64,
    fr: f64,
    fg: f64,
    fb: f64,
) {
    let gap = 2.0;
    let sw = (w - gap * (segs as f64 - 1.0)) / segs as f64;
    let lit = (frac.clamp(0.0, 1.0) * segs as f64).round() as usize;
    for i in 0..segs {
        let sx = x + i as f64 * (sw + gap);
        if i < lit {
            cr.set_source_rgba(ar, ag, ab, 0.92);
        } else {
            cr.set_source_rgba(fr, fg, fb, 0.14);
        }
        cr.rectangle(sx, y, sw, h);
        let _ = cr.fill();
    }
}
