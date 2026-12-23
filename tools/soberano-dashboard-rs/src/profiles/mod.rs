//! Declarative dashboard profile engine for external Store themes.
//!
//! Each Store theme declares `[dashboard] profile = "<slug>"` in its own
//! `theme.toml`. The engine resolves that slug to a `ProfileSpec`: its own
//! silhouette (`Band` tree), CSS palette/radii/typography and Cairo canvas.
//! Unknown or absent profiles fall back to the historical base-theme archetype,
//! keeping old packages and old clients untouched.

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, DrawingArea, Grid, Label, Orientation, Widget};
use std::cell::RefCell;
use std::rc::Rc;

use crate::layouts::{self, CssParams, DashPlacement, ThemeMeta};
use crate::metrics::LiveTelemetry;
use crate::store_art::{self, CanvasArt};
use crate::widgets::{build_av_card, build_header_row, make_stat_box, DashControls};

pub mod set_a;
pub mod set_b;
pub mod set_c;
pub mod set_d;

#[derive(Clone, Copy)]
pub struct ProfileStyle {
    pub shell_bg: &'static str,
    pub shell_border: &'static str,
    pub shell_bw: i32,
    pub shell_radius: i32,
    pub card_bg: &'static str,
    pub card_border: &'static str,
    pub card_radius: i32,
    pub btn_radius: i32,
    pub font_family: &'static str,
    pub title_transform: &'static str,
}

/// Declarative dashboard composition tree. Every profile owns one tree; the
/// generic builder below turns it into GTK4 widgets using the shared widget
/// kit (`DashControls`, header row, AV card, stat boxes, grids).
#[allow(dead_code)]
pub enum Band {
    Header,
    Canvas {
        art: CanvasArt,
        w: i32,
        h: i32,
    },
    Row {
        body: &'static [Band],
        gap: i32,
    },
    Col {
        body: &'static [Band],
        gap: i32,
    },
    ColFixed {
        w: i32,
        body: &'static [Band],
        gap: i32,
    },
    Panel {
        tag: &'static str,
        body: &'static [Band],
        gap: i32,
    },
    Stats {
        cols: i32,
    },
    StatsRow,
    Launchers {
        cols: i32,
        title: Option<&'static str>,
    },
    Toggles {
        cols: i32,
        title: Option<&'static str>,
    },
    Av,
    AvWide,
    PowerRow,
    PowerGrid {
        cols: i32,
    },
    PowerCol,
    Rule,
    /// `w > 0` fixed width, `w == 0` hexpand; `h > 0` fixed height, `h == 0` vexpand.
    Spacer {
        w: i32,
        h: i32,
    },
    Label {
        text: &'static str,
        tag: &'static str,
    },
}

pub struct ProfileSpec {
    pub slug: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub icon_file: &'static str,
    pub placement: DashPlacement,
    pub min_width: i32,
    pub spacing: i32,
    /// Removes the outer shell plate so panels float freely (quad-corner / towers).
    pub bare: bool,
    /// Feeds live PipeWire audio spectrum to the first canvas (deck/scope themes).
    pub audio_reactive: bool,
    pub style: ProfileStyle,
    pub extra_css: &'static str,
    pub root: &'static [Band],
}

#[allow(clippy::too_many_arguments)]
pub const fn st(
    shell_bg: &'static str,
    shell_border: &'static str,
    shell_bw: i32,
    shell_radius: i32,
    card_bg: &'static str,
    card_border: &'static str,
    card_radius: i32,
    btn_radius: i32,
    font_family: &'static str,
    title_transform: &'static str,
) -> ProfileStyle {
    ProfileStyle {
        shell_bg,
        shell_border,
        shell_bw,
        shell_radius,
        card_bg,
        card_border,
        card_radius,
        btn_radius,
        font_family,
        title_transform,
    }
}

pub const fn row(body: &'static [Band], gap: i32) -> Band {
    Band::Row { body, gap }
}

pub const fn col(body: &'static [Band], gap: i32) -> Band {
    Band::Col { body, gap }
}

pub const fn colw(w: i32, body: &'static [Band], gap: i32) -> Band {
    Band::ColFixed { w, body, gap }
}

pub const fn panel(tag: &'static str, body: &'static [Band], gap: i32) -> Band {
    Band::Panel { tag, body, gap }
}

pub const fn canvas(art: CanvasArt, w: i32, h: i32) -> Band {
    Band::Canvas { art, w, h }
}

pub const fn launchers(cols: i32, title: &'static str) -> Band {
    Band::Launchers {
        cols,
        title: Some(title),
    }
}

pub const fn toggles(cols: i32, title: &'static str) -> Band {
    Band::Toggles {
        cols,
        title: Some(title),
    }
}

pub const fn stats(cols: i32) -> Band {
    Band::Stats { cols }
}

pub const fn spacer(w: i32, h: i32) -> Band {
    Band::Spacer { w, h }
}

pub const fn label(text: &'static str, tag: &'static str) -> Band {
    Band::Label { text, tag }
}

const BARE_CSS: &str = "
        .dash-shell.dash-bare {
            background-color: transparent;
            border: none;
            box-shadow: none;
            padding: 0px;
        }
";

pub fn lookup(slug: &str) -> Option<&'static ProfileSpec> {
    for set in [set_a::PROFILES, set_b::PROFILES, set_c::PROFILES, set_d::PROFILES] {
        for spec in set {
            if spec.slug == slug {
                return Some(*spec);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub fn all_profiles() -> Vec<&'static ProfileSpec> {
    let mut out = Vec::new();
    for set in [set_a::PROFILES, set_b::PROFILES, set_c::PROFILES, set_d::PROFILES] {
        for spec in set {
            out.push(*spec);
        }
    }
    out
}

pub fn build_css_for(spec: &'static ProfileSpec, colors_css: &str) -> String {
    let s = &spec.style;
    let mut extra = String::new();
    if spec.bare {
        extra.push_str(BARE_CSS);
    }
    extra.push_str(spec.extra_css);
    layouts::build_css_core(
        CssParams {
            shell_bg: s.shell_bg,
            shell_border: s.shell_border,
            shell_bw: s.shell_bw,
            shell_radius: s.shell_radius,
            card_bg: s.card_bg,
            card_border: s.card_border,
            card_radius: s.card_radius,
            btn_radius: s.btn_radius,
            font_family: s.font_family,
            title_transform: s.title_transform,
            extra_css: extra,
        },
        colors_css,
    )
}

pub fn compose(
    meta: ThemeMeta,
    spec: &'static ProfileSpec,
    ctrl: &DashControls,
    telemetry: &Rc<RefCell<LiveTelemetry>>,
) -> (GtkBox, Vec<Widget>, Vec<DrawingArea>) {
    let mut canvases = Vec::new();
    let shell = GtkBox::new(Orientation::Vertical, spec.spacing);
    shell.add_css_class("dash-shell");
    if spec.bare {
        shell.add_css_class("dash-bare");
    }
    if spec.min_width > 0 {
        shell.set_size_request(spec.min_width, -1);
    }
    for band in spec.root {
        shell.append(&build_band(band, meta, ctrl, telemetry, &mut canvases));
    }
    let hit_regions: Vec<Widget> = vec![shell.clone().upcast()];
    (shell, hit_regions, canvases)
}

fn build_band(
    band: &Band,
    meta: ThemeMeta,
    ctrl: &DashControls,
    telemetry: &Rc<RefCell<LiveTelemetry>>,
    canvases: &mut Vec<DrawingArea>,
) -> Widget {
    match band {
        Band::Header => build_header_row(meta.name, meta.subtitle, ctrl).upcast(),
        Band::Canvas { art, w, h } => {
            let da = DrawingArea::new();
            da.set_content_width(*w);
            da.set_content_height(*h);
            da.set_hexpand(true);
            let art = *art;
            let tel = Rc::clone(telemetry);
            da.set_draw_func(move |_, cr, cw, ch| {
                store_art::paint(art, cr, cw, ch, &tel.borrow());
            });
            canvases.push(da.clone());
            da.upcast()
        }
        Band::Row { body, gap } => {
            let row = GtkBox::new(Orientation::Horizontal, *gap);
            row.set_hexpand(true);
            for child in *body {
                let w = build_band(child, meta, ctrl, telemetry, canvases);
                if !matches!(child, Band::Spacer { .. } | Band::ColFixed { .. }) {
                    w.set_hexpand(true);
                }
                row.append(&w);
            }
            row.upcast()
        }
        Band::Col { body, gap } => {
            let col = GtkBox::new(Orientation::Vertical, *gap);
            col.set_hexpand(true);
            for child in *body {
                col.append(&build_band(child, meta, ctrl, telemetry, canvases));
            }
            col.upcast()
        }
        Band::ColFixed { w, body, gap } => {
            let col = GtkBox::new(Orientation::Vertical, *gap);
            col.set_size_request(*w, -1);
            col.set_hexpand(false);
            for child in *body {
                col.append(&build_band(child, meta, ctrl, telemetry, canvases));
            }
            col.upcast()
        }
        Band::Panel { tag, body, gap } => {
            let panel = GtkBox::new(Orientation::Vertical, *gap);
            panel.add_css_class("dash-card");
            for cls in tag.split_whitespace() {
                panel.add_css_class(cls);
            }
            for child in *body {
                panel.append(&build_band(child, meta, ctrl, telemetry, canvases));
            }
            panel.upcast()
        }
        Band::Stats { cols } => {
            let grid = Grid::new();
            grid.set_column_spacing(6);
            grid.set_row_spacing(6);
            grid.set_column_homogeneous(true);
            let boxes = [
                make_stat_box(&ctrl.stat_cpu, "CPU"),
                make_stat_box(&ctrl.stat_ram, "MEM"),
                make_stat_box(&ctrl.stat_tmp, "TEMP"),
                make_stat_box(&ctrl.stat_up, "UP"),
            ];
            let cols = (*cols).clamp(1, 4);
            for (i, b) in boxes.iter().enumerate() {
                grid.attach(b, (i as i32) % cols, (i as i32) / cols, 1, 1);
            }
            grid.upcast()
        }
        Band::StatsRow => {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.set_homogeneous(true);
            for b in [
                make_stat_box(&ctrl.stat_cpu, "CPU"),
                make_stat_box(&ctrl.stat_ram, "MEM"),
                make_stat_box(&ctrl.stat_tmp, "TEMP"),
                make_stat_box(&ctrl.stat_up, "UP"),
            ] {
                b.add_css_class("dash-mini-stat");
                row.append(&b);
            }
            row.upcast()
        }
        Band::Launchers { cols, title } => {
            let grid = layouts::attach_grid(&ctrl.launchers, *cols);
            match title {
                Some(t) => layouts::make_section(t, &grid).upcast(),
                None => grid.upcast(),
            }
        }
        Band::Toggles { cols, title } => {
            let grid = layouts::attach_grid(&ctrl.toggles, *cols);
            match title {
                Some(t) => layouts::make_section(t, &grid).upcast(),
                None => grid.upcast(),
            }
        }
        Band::Av => build_av_card(ctrl, true).upcast(),
        Band::AvWide => build_av_card(ctrl, false).upcast(),
        Band::PowerRow => layouts::attach_power_row(&ctrl.power_btns),
        Band::PowerGrid { cols } => layouts::attach_grid(&ctrl.power_btns, *cols).upcast(),
        Band::PowerCol => {
            let col = GtkBox::new(Orientation::Vertical, 4);
            for b in &ctrl.power_btns {
                col.append(b);
            }
            col.upcast()
        }
        Band::Rule => gtk4::Separator::new(Orientation::Horizontal).upcast(),
        Band::Spacer { w, h } => {
            let spacer = GtkBox::new(Orientation::Vertical, 0);
            if *w > 0 && *h > 0 {
                spacer.set_size_request(*w, *h);
            } else if *w > 0 {
                spacer.set_size_request(*w, -1);
            } else if *h > 0 {
                spacer.set_size_request(-1, *h);
            }
            if *w == 0 {
                spacer.set_hexpand(true);
            }
            if *h == 0 {
                spacer.set_vexpand(true);
            }
            spacer.upcast()
        }
        Band::Label { text, tag } => {
            let lbl = Label::new(Some(text));
            lbl.add_css_class("dash-ornament");
            for cls in tag.split_whitespace() {
                lbl.add_css_class(cls);
            }
            lbl.set_halign(gtk4::Align::Start);
            lbl.upcast()
        }
    }
}
