//! Console Boot Intro & Vector Beastie Emblem (60 FPS Cairo + 100% Matugen).
//!
//! Embeds the official Soberano minimalist FreeBSD Beastie vector
//! (`config/wayle/icons/cm-beastie-symbolic.svg`) and renders it directly onto
//! Cairo paths at arbitrary resolution with concentric console rings, an
//! ignition shockwave, a clipped diagonal specular light beam, and wide-tracked
//! Soberano typography.

use crate::system::{current_user_display, play_boot_sound};
use crate::widgets::resolve_palette_rgb;
use gtk4::cairo;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{DrawingArea, GestureClick};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const BEASTIE_SVG: &str = include_str!("../../../config/wayle/icons/cm-beastie-symbolic.svg");

const INTRO_DURATION_S: f64 = 3.95;
const INTRO_FADE_START_S: f64 = 3.25;
const SKIP_FADE_S: f64 = 0.18;

#[derive(Clone, Copy, Debug)]
enum PathOp {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
    Close,
}

static BEASTIE_PATHS: OnceLock<Vec<Vec<PathOp>>> = OnceLock::new();

fn beastie_paths() -> &'static [Vec<PathOp>] {
    BEASTIE_PATHS.get_or_init(|| parse_svg_paths(BEASTIE_SVG))
}

fn parse_svg_paths(svg: &str) -> Vec<Vec<PathOp>> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(idx) = rest.find(" d='") {
        let after = &rest[idx + 4..];
        let Some(end) = after.find('\'') else {
            break;
        };
        let d = &after[..end];
        let ops = parse_path_d(d);
        if !ops.is_empty() {
            out.push(ops);
        }
        rest = &after[end + 1..];
    }
    out
}

/// Parses SVG `d` path strings supporting absolute `M`, `L`, `C`, `Q`, `Z`.
fn parse_path_d(d: &str) -> Vec<PathOp> {
    let bytes = d.as_bytes();
    let mut i = 0usize;
    let mut ops = Vec::new();
    let mut cmd = b' ';
    let mut cx = 0.0f64;
    let mut cy = 0.0f64;
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;

    let skip_sep = |idx: &mut usize| {
        while *idx < bytes.len()
            && matches!(bytes[*idx], b' ' | b'\t' | b'\n' | b'\r' | b',')
        {
            *idx += 1;
        }
    };

    let read_num = |idx: &mut usize| -> Option<f64> {
        skip_sep(idx);
        let start = *idx;
        if *idx < bytes.len() && matches!(bytes[*idx], b'+' | b'-') {
            *idx += 1;
        }
        let mut seen_digit = false;
        while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
            *idx += 1;
            seen_digit = true;
        }
        if *idx < bytes.len() && bytes[*idx] == b'.' {
            *idx += 1;
            while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
                *idx += 1;
                seen_digit = true;
            }
        }
        if !seen_digit {
            *idx = start;
            return None;
        }
        std::str::from_utf8(&bytes[start..*idx]).ok()?.parse().ok()
    };

    while i < bytes.len() {
        skip_sep(&mut i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i];
            i += 1;
        }
        match cmd {
            b'M' => {
                if let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) {
                    cx = x;
                    cy = y;
                    sx = x;
                    sy = y;
                    ops.push(PathOp::Move(x, y));
                    cmd = b'L';
                } else {
                    break;
                }
            }
            b'L' => {
                if let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) {
                    cx = x;
                    cy = y;
                    ops.push(PathOp::Line(x, y));
                } else {
                    break;
                }
            }
            b'C' => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) {
                    cx = x;
                    cy = y;
                    ops.push(PathOp::Curve(x1, y1, x2, y2, x, y));
                } else {
                    break;
                }
            }
            b'Q' => {
                if let (Some(qx), Some(qy), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) {
                    // Exact quadratic -> cubic Bezier elevation
                    let c1x = cx + (2.0 / 3.0) * (qx - cx);
                    let c1y = cy + (2.0 / 3.0) * (qy - cy);
                    let c2x = x + (2.0 / 3.0) * (qx - x);
                    let c2y = y + (2.0 / 3.0) * (qy - y);
                    cx = x;
                    cy = y;
                    ops.push(PathOp::Curve(c1x, c1y, c2x, c2y, x, y));
                } else {
                    break;
                }
            }
            b'Z' | b'z' => {
                cx = sx;
                cy = sy;
                ops.push(PathOp::Close);
                cmd = b' ';
            }
            _ => break,
        }
    }
    ops
}

fn trace_beastie_paths(cr: &cairo::Context, cx: f64, cy: f64, size: f64) {
    let s = size / 16.0;
    let ox = cx - size * 0.5;
    let oy = cy - size * 0.5;
    cr.new_path();
    for subpath in beastie_paths() {
        for op in subpath {
            match *op {
                PathOp::Move(x, y) => cr.move_to(ox + x * s, oy + y * s),
                PathOp::Line(x, y) => cr.line_to(ox + x * s, oy + y * s),
                PathOp::Curve(x1, y1, x2, y2, x, y) => cr.curve_to(
                    ox + x1 * s,
                    oy + y1 * s,
                    ox + x2 * s,
                    oy + y2 * s,
                    ox + x * s,
                    oy + y * s,
                ),
                PathOp::Close => cr.close_path(),
            }
        }
    }
}

/// Renders a crisp minimalist vector Beastie emblem for the topbar (100% Matugen accent).
pub fn make_beastie_emblem(size: i32) -> DrawingArea {
    let da = DrawingArea::new();
    da.set_content_width(size);
    da.set_content_height(size);
    da.set_draw_func(move |_, cr, w, h| {
        let w = w as f64;
        let h = h as f64;
        let ((ar, ag, ab), _, _) = resolve_palette_rgb();
        let cx = w * 0.5;
        let cy = h * 0.5;
        let draw_size = w.min(h) * 0.90;

        // Subtle soft accent halo behind the mini emblem
        let aura = cairo::RadialGradient::new(cx, cy, 1.0, cx, cy, w * 0.52);
        aura.add_color_stop_rgba(0.0, ar, ag, ab, 0.32);
        aura.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
        cr.new_path();
        cr.arc(cx, cy, w * 0.52, 0.0, 2.0 * PI);
        let _ = cr.set_source(&aura);
        let _ = cr.fill();

        trace_beastie_paths(cr, cx, cy, draw_size);
        cr.set_source_rgba(ar, ag, ab, 0.96);
        let _ = cr.fill();
    });
    da
}

fn ease_out_cubic(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn ease_out_back(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    let c1 = 1.35;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn ease_in_out_sine(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    0.5 - 0.5 * (PI * t).cos()
}

/// Full-viewport 60 FPS Cairo console boot splash overlay.
///
/// The animation clock (`t = 0.0`) starts on the first actual drawn frame so
/// fast startup or compositor mapping latency never eats into the emblem reveal,
/// while background initialization updates `status_text` live beneath the title.
pub struct ConsoleIntro {
    pub widget: DrawingArea,
    active: Rc<Cell<bool>>,
    dedicated: Rc<Cell<bool>>,
    start_instant: Rc<RefCell<Option<Instant>>>,
    armed_instant: Rc<RefCell<Instant>>,
    skip_instant: Rc<RefCell<Option<Instant>>>,
    status_text: Rc<RefCell<String>>,
    ready_flag: Rc<Cell<bool>>,
    timer_running: Rc<Cell<bool>>,
}

impl ConsoleIntro {
    pub fn new() -> Self {
        let widget = DrawingArea::new();
        widget.set_hexpand(true);
        widget.set_vexpand(true);
        widget.set_visible(false);

        let active = Rc::new(Cell::new(false));
        let dedicated = Rc::new(Cell::new(false));
        let start_instant: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));
        let armed_instant = Rc::new(RefCell::new(Instant::now()));
        let skip_instant: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));
        let status_text = Rc::new(RefCell::new("INICIALIZANDO MODO CONSOLE...".to_string()));
        let ready_flag = Rc::new(Cell::new(false));
        let user_upper = Rc::new(current_user_display().to_uppercase());
        let timer_running = Rc::new(Cell::new(false));

        // Draw callback — starts the intro timeline strictly on frame 0
        {
            let start_c = Rc::clone(&start_instant);
            let skip_c = Rc::clone(&skip_instant);
            let ded_c = Rc::clone(&dedicated);
            let user_c = Rc::clone(&user_upper);
            let status_c = Rc::clone(&status_text);
            let ready_c = Rc::clone(&ready_flag);
            widget.set_draw_func(move |_, cr, w, h| {
                let elapsed = {
                    let mut guard = start_c.borrow_mut();
                    let t0 = guard.get_or_insert_with(Instant::now);
                    t0.elapsed().as_secs_f64()
                };
                let skip_elapsed = skip_c.borrow().map(|s| s.elapsed().as_secs_f64());
                let status = status_c.borrow().clone();
                draw_intro_frame(
                    cr,
                    w as f64,
                    h as f64,
                    elapsed,
                    skip_elapsed,
                    ded_c.get(),
                    &user_c,
                    &status,
                    ready_c.get(),
                );
            });
        }

        // Click anywhere skips immediately
        let intro = Self {
            widget,
            active,
            dedicated,
            start_instant,
            armed_instant,
            skip_instant,
            status_text,
            ready_flag,
            timer_running,
        };
        {
            let active_c = Rc::clone(&intro.active);
            let skip_c = Rc::clone(&intro.skip_instant);
            let click = GestureClick::new();
            click.connect_pressed(move |_, _, _, _| {
                if active_c.get() && skip_c.borrow().is_none() {
                    *skip_c.borrow_mut() = Some(Instant::now());
                }
            });
            intro.widget.add_controller(click);
        }
        intro
    }

    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    pub fn set_status(&self, text: &str, ready: bool) {
        *self.status_text.borrow_mut() = text.to_uppercase();
        self.ready_flag.set(ready);
        if self.active.get() {
            self.widget.queue_draw();
        }
    }

    pub fn skip(&self) -> bool {
        if !self.active.get() {
            return false;
        }
        if self.skip_instant.borrow().is_none() {
            *self.skip_instant.borrow_mut() = Some(Instant::now());
        }
        true
    }

    /// Starts (or replays) the 60 FPS console boot splash and triggers the theme's DSP boot chime.
    pub fn start(&self, dedicated_session: bool, sounds_enabled: bool, initial_status: &str) {
        self.dedicated.set(dedicated_session);
        *self.start_instant.borrow_mut() = None;
        *self.armed_instant.borrow_mut() = Instant::now();
        *self.skip_instant.borrow_mut() = None;
        *self.status_text.borrow_mut() = initial_status.to_uppercase();
        self.ready_flag.set(false);
        self.active.set(true);
        self.widget.set_visible(true);
        self.widget.queue_draw();

        play_boot_sound(sounds_enabled);

        if self.timer_running.get() {
            return;
        }
        self.timer_running.set(true);

        let w = self.widget.clone();
        let active_c = Rc::clone(&self.active);
        let start_c = Rc::clone(&self.start_instant);
        let armed_c = Rc::clone(&self.armed_instant);
        let skip_c = Rc::clone(&self.skip_instant);
        let running_c = Rc::clone(&self.timer_running);

        glib::timeout_add_local(Duration::from_millis(16), move || {
            let elapsed_opt = start_c.borrow().map(|t0| t0.elapsed().as_secs_f64());
            let done_skip = skip_c
                .borrow()
                .is_some_and(|s| s.elapsed().as_secs_f64() >= SKIP_FADE_S);
            // Failsafe if surface is never mapped (e.g. minimized/headless): close after 6s
            let armed_timeout =
                elapsed_opt.is_none() && armed_c.borrow().elapsed().as_secs_f64() >= 6.0;
            let done_time = elapsed_opt.is_some_and(|e| e >= INTRO_DURATION_S);
            if done_time || done_skip || armed_timeout || !active_c.get() {
                active_c.set(false);
                running_c.set(false);
                w.set_visible(false);
                return glib::ControlFlow::Break;
            }
            w.queue_draw();
            glib::ControlFlow::Continue
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_intro_frame(
    cr: &cairo::Context,
    w: f64,
    h: f64,
    t: f64,
    skip_t: Option<f64>,
    dedicated: bool,
    user_upper: &str,
    status_text: &str,
    system_ready: bool,
) {
    let ((ar, ag, ab), (br, bg, bb), (fr, fg, fb)) = resolve_palette_rgb();
    let cx = w * 0.5;
    let cy = h * 0.41;
    let u = (h / 1080.0).clamp(0.72, 1.85);

    // Master reveal fade-out at end of intro or on skip
    let end_fade = if t > INTRO_FADE_START_S {
        1.0 - ease_in_out_sine((t - INTRO_FADE_START_S) / (INTRO_DURATION_S - INTRO_FADE_START_S))
    } else {
        1.0
    };
    let skip_fade = match skip_t {
        Some(st) => 1.0 - ease_out_cubic(st / SKIP_FADE_S),
        None => 1.0,
    };
    let master_alpha = (end_fade * skip_fade).clamp(0.0, 1.0);
    if master_alpha <= 0.002 {
        return;
    }

    // Subtle zoom-out reveal drift during final fade
    let exit_zoom = 1.0 + (1.0 - master_alpha) * 0.045;

    // 1. Deep obsidian stage tinted by active Matugen background (100% opaque until reveal fade)
    let bg_r = (br * 0.24).clamp(0.012, 0.07);
    let bg_g = (bg * 0.24).clamp(0.015, 0.08);
    let bg_b = (bb * 0.26).clamp(0.020, 0.10);
    cr.set_source_rgba(bg_r, bg_g, bg_b, master_alpha);
    cr.new_path();
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    // 2. Ambient radial Matugen glow behind console emblem
    let glow_in = ease_out_cubic(t / 0.85);
    let breathe = 1.0 + 0.055 * (t * 2.1).sin();
    let glow_r = 430.0 * u * breathe * exit_zoom;
    let amb = cairo::RadialGradient::new(cx, cy, 4.0, cx, cy, glow_r);
    amb.add_color_stop_rgba(0.0, ar, ag, ab, 0.28 * glow_in * master_alpha);
    amb.add_color_stop_rgba(0.42, ar, ag, ab, 0.09 * glow_in * master_alpha);
    amb.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    cr.new_path();
    cr.arc(cx, cy, glow_r, 0.0, 2.0 * PI);
    let _ = cr.set_source(&amb);
    let _ = cr.fill();

    // 3. Expanding ignition shockwave pulse ring (0.06s .. 1.35s)
    if t > 0.06 && t < 1.35 {
        let p = ease_out_cubic((t - 0.06) / 1.25);
        let r = (36.0 + 270.0 * p) * u;
        let a = (1.0 - p).powi(2) * 0.56 * master_alpha;
        cr.new_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * PI);
        cr.set_source_rgba(ar, ag, ab, a);
        cr.set_line_width((2.6 - 1.8 * p).max(0.6) * u);
        let _ = cr.stroke();
    }

    // 4. Concentric precision console rings
    let ring_in = ease_out_cubic((t - 0.14) / 0.80);
    let rot_outer = t * 0.36;
    let rot_mid = -t * 0.58;

    // 4a. Outer hairline ring + 2 luminous orbital arcs + 4 cardinal ticks
    let r_outer = 116.0 * u * (0.86 + 0.14 * ring_in) * exit_zoom;
    cr.new_path();
    cr.arc(cx, cy, r_outer, 0.0, 2.0 * PI);
    cr.set_source_rgba(ar, ag, ab, 0.18 * ring_in * master_alpha);
    cr.set_line_width(1.1 * u);
    let _ = cr.stroke();

    for k in 0..2 {
        let a0 = rot_outer + (k as f64) * PI;
        let a1 = a0 + 0.90 * ring_in;
        cr.new_path();
        cr.arc(cx, cy, r_outer, a0, a1);
        cr.set_source_rgba(ar, ag, ab, 0.80 * ring_in * master_alpha);
        cr.set_line_width(2.2 * u);
        let _ = cr.stroke();
    }

    for k in 0..4 {
        let ang = (k as f64) * (PI * 0.5);
        let r0 = r_outer + 6.0 * u;
        let r1 = r_outer + 15.0 * u;
        cr.new_path();
        cr.move_to(cx + ang.cos() * r0, cy + ang.sin() * r0);
        cr.line_to(cx + ang.cos() * r1, cy + ang.sin() * r1);
        cr.set_source_rgba(ar, ag, ab, 0.44 * ring_in * master_alpha);
        cr.set_line_width(1.3 * u);
        let _ = cr.stroke();
    }

    // 4b. Middle counter-rotating 3-segment console ring
    let r_mid = 89.0 * u * (0.82 + 0.18 * ring_in) * exit_zoom;
    for k in 0..3 {
        let a0 = rot_mid + (k as f64) * (2.0 * PI / 3.0);
        let a1 = a0 + 1.18 * ring_in;
        cr.new_path();
        cr.arc(cx, cy, r_mid, a0, a1);
        cr.set_source_rgba(fr, fg, fb, 0.25 * ring_in * master_alpha);
        cr.set_line_width(1.4 * u);
        let _ = cr.stroke();
    }

    // 4c. Inner core disc subtle fill + ring
    let r_core = 67.0 * u * (0.85 + 0.15 * ring_in) * exit_zoom;
    let core_grad = cairo::RadialGradient::new(cx, cy, 4.0, cx, cy, r_core);
    core_grad.add_color_stop_rgba(0.0, ar, ag, ab, 0.15 * ring_in * master_alpha);
    core_grad.add_color_stop_rgba(1.0, ar, ag, ab, 0.02 * ring_in * master_alpha);
    cr.new_path();
    cr.arc(cx, cy, r_core, 0.0, 2.0 * PI);
    let _ = cr.set_source(&core_grad);
    let _ = cr.fill();

    cr.new_path();
    cr.arc(cx, cy, r_core, 0.0, 2.0 * PI);
    cr.set_source_rgba(ar, ag, ab, 0.36 * ring_in * master_alpha);
    cr.set_line_width(1.0 * u);
    let _ = cr.stroke();

    // 5. Minimalist Vector Beastie Emblem + Clipped Console Specular Light Beam
    let emb_in = ease_out_back((t - 0.24) / 0.72);
    let emb_alpha = ease_out_cubic((t - 0.24) / 0.54) * master_alpha;
    if emb_alpha > 0.005 {
        let emb_size = 88.0 * u * (0.76 + 0.24 * emb_in) * exit_zoom;

        // Soft glowing drop-aura behind Beastie
        let b_aura = cairo::RadialGradient::new(cx, cy, 2.0, cx, cy, emb_size * 0.74);
        b_aura.add_color_stop_rgba(0.0, ar, ag, ab, 0.36 * emb_alpha);
        b_aura.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
        cr.new_path();
        cr.arc(cx, cy, emb_size * 0.74, 0.0, 2.0 * PI);
        let _ = cr.set_source(&b_aura);
        let _ = cr.fill();

        // Base vector fill (luminous Matugen accent blended slightly toward fg for crisp legibility)
        let lr = (ar * 0.78 + fr * 0.22).clamp(0.0, 1.0);
        let lg = (ag * 0.78 + fg * 0.22).clamp(0.0, 1.0);
        let lb = (ab * 0.78 + fb * 0.22).clamp(0.0, 1.0);
        trace_beastie_paths(cr, cx, cy, emb_size);
        cr.set_source_rgba(lr, lg, lb, 0.96 * emb_alpha);
        let _ = cr.fill();

        // Two elegant diagonal specular light-beam sweeps clipped strictly to Beastie
        for (start_s, dur_s, peak) in [(0.92, 1.05, 0.88), (2.22, 0.82, 0.42)] {
            if t > start_s && t < start_s + dur_s {
                let sp = ease_in_out_sine((t - start_s) / dur_s);
                let sweep_x = cx - emb_size * 0.95 + sp * emb_size * 1.90;
                let _ = cr.save();
                trace_beastie_paths(cr, cx, cy, emb_size);
                cr.clip();

                let beam = cairo::LinearGradient::new(
                    sweep_x - 32.0 * u,
                    cy - emb_size * 0.5,
                    sweep_x + 32.0 * u,
                    cy + emb_size * 0.5,
                );
                beam.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.0);
                beam.add_color_stop_rgba(0.5, 1.0, 1.0, 1.0, peak * emb_alpha);
                beam.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
                cr.new_path();
                cr.rectangle(cx - emb_size, cy - emb_size, emb_size * 2.0, emb_size * 2.0);
                let _ = cr.set_source(&beam);
                let _ = cr.fill();
                let _ = cr.restore();
            }
        }
    }

    // 6. Wide-tracked SOBERANO title + expanding center-out horizon beam + subtitle
    let txt_in = ease_out_cubic((t - 0.62) / 0.68);
    let txt_alpha = txt_in * master_alpha;
    if txt_alpha > 0.005 {
        let title_y = cy + 170.0 * u + (1.0 - txt_in) * 14.0 * u;
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(35.0 * u);
        draw_tracked_centered_text(
            cr,
            "SOBERANO",
            cx,
            title_y,
            13.5 * u,
            (fr, fg, fb, 0.96 * txt_alpha),
        );

        // Center-out luminous horizon beam beneath title
        let beam_p = ease_out_cubic((t - 0.78) / 0.72);
        let half_w = 156.0 * u * beam_p;
        if half_w > 1.0 {
            let line_y = title_y + 18.0 * u;
            let hgrad = cairo::LinearGradient::new(cx - half_w, line_y, cx + half_w, line_y);
            hgrad.add_color_stop_rgba(0.0, ar, ag, ab, 0.0);
            hgrad.add_color_stop_rgba(0.25, ar, ag, ab, 0.74 * txt_alpha);
            hgrad.add_color_stop_rgba(0.50, 1.0, 1.0, 1.0, 0.96 * txt_alpha);
            hgrad.add_color_stop_rgba(0.75, ar, ag, ab, 0.74 * txt_alpha);
            hgrad.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
            cr.new_path();
            cr.move_to(cx - half_w, line_y);
            cr.line_to(cx + half_w, line_y);
            let _ = cr.set_source(&hgrad);
            cr.set_line_width(2.0 * u);
            let _ = cr.stroke();
        }

        // Subtitle: welcome + mode
        let sub_in = ease_out_cubic((t - 0.96) / 0.58);
        if sub_in > 0.005 {
            let sub_y = title_y + 46.0 * u + (1.0 - sub_in) * 8.0 * u;
            let subtitle = if dedicated {
                format!("BEM-VINDO, {user_upper}  ·  BIG PICTURE  ·  0% DESKTOP")
            } else {
                format!("BEM-VINDO, {user_upper}  ·  BIG PICTURE  ·  MODO CONSOLE")
            };
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
            cr.set_font_size(13.5 * u);
            draw_tracked_centered_text(
                cr,
                &subtitle,
                cx,
                sub_y,
                2.6 * u,
                (
                    ar * 0.45 + fr * 0.55,
                    ag * 0.45 + fg * 0.55,
                    ab * 0.45 + fb * 0.55,
                    0.88 * sub_in * master_alpha,
                ),
            );
        }

        // Live async system-preparation progress bar & status readout
        let prep_in = ease_out_cubic((t - 1.15) / 0.50);
        if prep_in > 0.005 && !status_text.is_empty() {
            let bar_w = 240.0 * u;
            let bar_h = 2.6 * u;
            let bar_x = cx - bar_w * 0.5;
            let bar_y = title_y + 72.0 * u;

            // Track
            cr.new_path();
            cr.rectangle(bar_x, bar_y, bar_w, bar_h);
            cr.set_source_rgba(fr, fg, fb, 0.14 * prep_in * master_alpha);
            let _ = cr.fill();

            // Progress fill: smoothly advances with real initialization + splash pacing
            let time_frac = ((t - 0.85) / (INTRO_FADE_START_S - 0.95)).clamp(0.08, 1.0);
            let fill_frac = if system_ready {
                time_frac.max(0.82)
            } else {
                time_frac.min(0.76)
            };
            cr.new_path();
            cr.rectangle(bar_x, bar_y, bar_w * fill_frac, bar_h);
            cr.set_source_rgba(ar, ag, ab, 0.92 * prep_in * master_alpha);
            let _ = cr.fill();

            // Live status caption
            let cap_y = bar_y + 22.0 * u;
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
            cr.set_font_size(11.0 * u);
            let cap_alpha = if system_ready { 0.78 } else { 0.58 };
            draw_tracked_centered_text(
                cr,
                status_text,
                cx,
                cap_y,
                1.8 * u,
                (fr, fg, fb, cap_alpha * prep_in * master_alpha),
            );
        }
    }

    // 7. Whisper skip hint at bottom
    let hint_in = ease_out_cubic((t - 0.75) / 0.45);
    if hint_in > 0.01 {
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(11.5 * u);
        draw_tracked_centered_text(
            cr,
            "PRESSIONE QUALQUER TECLA OU BOTÃO PARA PULAR",
            cx,
            h - 42.0 * u,
            1.6 * u,
            (fr, fg, fb, 0.36 * hint_in * master_alpha),
        );
    }
}

fn draw_tracked_centered_text(
    cr: &cairo::Context,
    text: &str,
    cx: f64,
    baseline_y: f64,
    tracking: f64,
    rgba: (f64, f64, f64, f64),
) {
    let chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
    if chars.is_empty() {
        return;
    }
    let mut advances = Vec::with_capacity(chars.len());
    let mut total_w = 0.0;
    for (idx, ch) in chars.iter().enumerate() {
        let adv = cr.text_extents(ch).map(|e| e.x_advance()).unwrap_or(8.0);
        advances.push(adv);
        total_w += adv;
        if idx + 1 < chars.len() {
            total_w += tracking;
        }
    }
    let mut x = cx - total_w * 0.5;
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    for (ch, adv) in chars.iter().zip(advances.iter()) {
        cr.new_path();
        cr.move_to(x, baseline_y);
        let _ = cr.show_text(ch);
        cr.new_path();
        x += *adv + tracking;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_and_parses_all_49_beastie_vector_paths() {
        let paths = beastie_paths();
        assert_eq!(paths.len(), 49);
        for p in paths {
            assert!(!p.is_empty());
        }
    }
}
