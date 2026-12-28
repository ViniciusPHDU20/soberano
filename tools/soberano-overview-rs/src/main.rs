// ==============================================================================
// Soberano Overview (Rust)
// Overlay de workspaces em GTK4 + layer-shell, paleta vinda do cache Matugen.
//
//   soberano-overview-rs            # daemon residente (socket em $XDG_RUNTIME_DIR)
//   soberano-overview-rs --toggle   # mostra/esconde a instância em execução
//
// Grade 5×2 por monitor, previews capturados via ext-image-copy-capture,
// clique troca de workspace, arrastar move a janela, setas navegam.
// ==============================================================================

mod capture;
mod switcher;

use capture::{Capturer, Preview};
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf, glib, Align, Application, ApplicationWindow, Box as GtkBox, CssProvider,
    EventControllerKey, EventControllerMotion, Fixed, GestureClick, IconLookupFlags,
    IconTheme, Image, Label, Orientation, Overflow, Picture, TextDirection,
    STYLE_PROVIDER_PRIORITY_USER,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.overview";
const COLUMNS: i64 = 5;
const ROWS: i64 = 2;
const SCALE: f64 = 0.16;
const GAP: i32 = 10;
const PADDING: i32 = 14;
const PANEL_TOP: i32 = 110;

#[derive(Clone, Copy)]
struct OverviewLayoutSpec {
    cols: i64,
    rows: i64,
    scale: f64,
    top_margin: i32,
}

fn overview_layout_spec() -> OverviewLayoutSpec {
    match soberano_theme_style::read_tool_layout("overview").as_str() {
        "strip" => OverviewLayoutSpec {
            cols: 5,
            rows: 1,
            scale: 0.17,
            top_margin: 260,
        },
        "focus" => OverviewLayoutSpec {
            cols: 3,
            rows: 2,
            scale: 0.22,
            top_margin: 76,
        },
        "dock-top" => OverviewLayoutSpec {
            cols: 6,
            rows: 1,
            scale: 0.145,
            top_margin: 50,
        },
        "dock-bottom" => OverviewLayoutSpec {
            cols: 6,
            rows: 1,
            scale: 0.145,
            top_margin: 760,
        },
        "cinema" => OverviewLayoutSpec {
            cols: 4,
            rows: 2,
            scale: 0.195,
            top_margin: 86,
        },
        "quad" => OverviewLayoutSpec {
            cols: 2,
            rows: 2,
            scale: 0.28,
            top_margin: 64,
        },
        "tower" => OverviewLayoutSpec {
            cols: 2,
            rows: 5,
            scale: 0.115,
            top_margin: 54,
        },
        "panorama" => OverviewLayoutSpec {
            cols: 8,
            rows: 1,
            scale: 0.11,
            top_margin: 310,
        },
        "compact" => OverviewLayoutSpec {
            cols: 5,
            rows: 2,
            scale: 0.125,
            top_margin: 190,
        },
        _ => OverviewLayoutSpec {
            cols: COLUMNS,
            rows: ROWS,
            scale: SCALE,
            top_margin: PANEL_TOP,
        },
    }
}

fn socket_path() -> PathBuf {
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".to_string());
    PathBuf::from(runtime).join("soberano-overview-rs.sock")
}

fn hypr_request(command: &str) -> Option<String> {
    let signature = env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".to_string());
    let candidates = [
        format!("{runtime}/hypr/{signature}/.socket.sock"),
        format!("/tmp/hypr/{signature}/.socket.sock"),
    ];

    for path in candidates {
        if let Ok(mut stream) = UnixStream::connect(path) {
            if stream.write_all(command.as_bytes()).is_err() {
                continue;
            }
            let mut out = String::new();
            if stream.read_to_string(&mut out).is_ok() {
                return Some(out);
            }
        }
    }
    None
}

fn hypr_json(command: &str) -> Option<Value> {
    hypr_request(command).and_then(|raw| serde_json::from_str(&raw).ok())
}

fn dispatch(command: &str) -> bool {
    match hypr_request(command) {
        Some(response) => !response.trim_start().starts_with("error:"),
        None => false,
    }
}

fn focus_workspace(workspace: i64) {
    if !dispatch(&format!("dispatch hl.dsp.focus({{ workspace = {workspace} }})")) {
        dispatch(&format!("dispatch workspace {workspace}"));
    }
}

fn focus_window(address: &str) {
    if !dispatch(&format!(
        "dispatch hl.dsp.focus({{ window = \"address:{address}\" }})"
    )) {
        dispatch(&format!("dispatch focuswindow address:{address}"));
    }
}

fn close_window(address: &str) {
    if !dispatch(&format!(
        "dispatch hl.dsp.window.close({{ window = \"address:{address}\" }})"
    )) {
        dispatch(&format!("dispatch closewindow address:{address}"));
    }
}

fn move_window(address: &str, workspace: i64) {
    if !dispatch(&format!(
        "dispatch hl.dsp.window.move({{ workspace = {workspace}, follow = false, window = \"address:{address}\" }})"
    )) {
        dispatch(&format!(
            "dispatch movetoworkspacesilent {workspace},address:{address}"
        ));
    }
}

// -----------------------------------------------------------------------------
// Paleta
// -----------------------------------------------------------------------------

struct Palette {
    background: String,
    surface_low: String,
    surface: String,
    on_surface_variant: String,
    outline_variant: String,
    primary: String,
    secondary: String,
    outline: String,
    inverse_surface: String,
    inverse_on_surface: String,
}

fn load_palette() -> Palette {
    let home = env::var("HOME").unwrap_or_default();
    let path = format!("{home}/.cache/wayle/matugen-colors.json");
    let data: Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(Value::Null);

    let pick = |token: &str, fallback: &str| -> String {
        data["colors"][token]["default"]["color"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| fallback.to_string())
    };

    Palette {
        background: pick("background", "#141313"),
        surface_low: pick("surface_container_low", "#1c1c1b"),
        surface: pick("surface_container", "#212020"),
        on_surface_variant: pick("on_surface_variant", "#c4c7c7"),
        outline_variant: pick("outline_variant", "#444748"),
        primary: pick("primary", "#c7c6c6"),
        secondary: pick("secondary", "#c8c6c5"),
        outline: pick("outline", "#8e9192"),
        inverse_surface: pick("inverse_surface", "#e5e2e1"),
        inverse_on_surface: pick("inverse_on_surface", "#303030"),
    }
}

fn rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim_start_matches('#');
    if clean.len() < 6 {
        return (200, 200, 200);
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&clean[range], 16).unwrap_or(200)
    };
    (channel(0..2), channel(2..4), channel(4..6))
}

fn rgba(hex: &str, alpha: f64) -> String {
    let (r, g, b) = rgb(hex);
    format!("rgba({r},{g},{b},{alpha})")
}

/// `p` é o peso da primeira cor, igual ao ColorUtils.mix do Quickshell.
fn mix(first: &str, second: &str, p: f64) -> String {
    let (r1, g1, b1) = rgb(first);
    let (r2, g2, b2) = rgb(second);
    let blend = |a: u8, b: u8| (p * a as f64 + (1.0 - p) * b as f64).round() as u8;
    format!("#{:02x}{:02x}{:02x}", blend(r1, r2), blend(g1, g2), blend(b1, b2))
}

fn stylesheet(palette: &Palette) -> String {
    let (st, texture) = soberano_theme_style::ThemeUiStyle::resolve_for_app_with_tokens(
        "overview",
        ".panel",
        ".tile",
        &palette.primary,
        &palette.on_surface_variant,
    );
    let panel_bg = rgba(&palette.background, st.shell_bg_alpha as f64);
    let panel_border = st.shell_border_css(&palette.primary, &palette.on_surface_variant);
    let tooltip_r = st.pill_radius.min(12);
    let (bg_r, bg_g, bg_b) = rgb(&palette.background);
    let is_light = (0.299 * bg_r as f64 + 0.587 * bg_g as f64 + 0.114 * bg_b as f64) / 255.0 > 0.45;
    // In light mode the same low alpha used on dark glass turns workspace numbers
    // nearly invisible on pale cards; raise contrast while keeping the hierarchy.
    let (ws_dim_alpha, ws_active_alpha) = if is_light { (0.58, 0.86) } else { (0.18, 0.45) };
    format!(
        r#"
window {{ background: transparent; }}
.root {{ background: transparent; }}
.panel {{
    background: {panel_bg};
    border: {shell_bw}px solid {panel_border};
    border-radius: {shell_radius}px;
    padding: {padding}px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
    font-family: {font_family};
}}
.tile {{
    background: {surface_low};
    border: 1px solid {tile_border};
    border-radius: {card_radius}px;
    transition: background 180ms ease, border-color 180ms ease;
}}
.tile:hover {{
    background: {surface_low_hover};
    border-color: {tile_border_hover};
}}
.num {{
    color: {on_surface_dim};
    font-family: {font_family};
    font-size: 40px;
    font-weight: 600;
}}
.num.active {{ color: {on_surface_active}; }}
.outline {{
    background: {primary_soft};
    border: 2px solid {active_border};
    border-radius: {card_radius}px;
}}
.preview {{ border-radius: {thumb_radius}px; }}
.preview-picture {{ border-radius: {thumb_radius}px; }}
.preview-frame {{
    border: 1px solid {preview_border};
    border-radius: {thumb_radius}px;
    background: transparent;
}}
.scrim {{
    background: {scrim};
    border-radius: {thumb_radius}px;
    opacity: 0;
    transition: opacity 150ms ease;
}}
.scrim.hover {{ opacity: 1; }}
.scrim.pressed {{
    background: {scrim_pressed};
    opacity: 1;
}}
tooltip {{
    background: {tooltip_bg};
    color: {tooltip_fg};
    border-radius: {tooltip_r}px;
    padding: 5px 10px;
}}
tooltip label {{ font-size: 12px; }}
{texture}
"#,
        panel_bg = panel_bg,
        shell_bw = st.shell_bw,
        panel_border = panel_border,
        shell_radius = st.shell_radius,
        padding = PADDING,
        font_family = st.font_family,
        card_radius = st.card_radius,
        thumb_radius = st.thumb_radius,
        tooltip_r = tooltip_r,
        texture = texture,
        surface_low = palette.surface_low,
        surface_low_hover = mix(&palette.surface_low, &palette.on_surface_variant, 0.92),
        tile_border = rgba(&palette.outline_variant, 0.28),
        tile_border_hover = mix(&palette.surface, &palette.on_surface_variant, 0.90),
        on_surface_dim = rgba(&palette.on_surface_variant, ws_dim_alpha),
        on_surface_active = rgba(&palette.on_surface_variant, ws_active_alpha),
        primary_soft = rgba(&palette.primary, 0.07),
        active_border = rgba(&palette.secondary, 0.85),
        scrim = rgba(&mix(&palette.surface, &palette.on_surface_variant, 0.90), 0.30),
        scrim_pressed = rgba(&mix(&palette.surface, &palette.on_surface_variant, 0.80), 0.50),
        preview_border = rgba(&palette.outline, 0.30),
        tooltip_bg = palette.inverse_surface,
        tooltip_fg = palette.inverse_on_surface,
    )
}

// -----------------------------------------------------------------------------
// Estado do Hyprland
// -----------------------------------------------------------------------------

#[derive(Clone, Default)]
struct MonitorData {
    name: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
    reserved: [f64; 4],
    active: i64,
    focused: bool,
}

#[derive(Clone, Default)]
struct WindowData {
    address: String,
    stable_id: String,
    class: String,
    title: String,
    xwayland: bool,
    pinned: bool,
    floating: bool,
    focus_history: i64,
    workspace: i64,
    monitor: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Default)]
struct Snapshot {
    monitors: Vec<MonitorData>,
    windows: Vec<WindowData>,
}

fn read_snapshot() -> Snapshot {
    let mut monitors = Vec::new();
    let mut by_id: HashMap<i64, String> = HashMap::new();

    if let Some(list) = hypr_json("j/monitors").and_then(|value| value.as_array().cloned()) {
        for monitor in list {
            let scale = monitor["scale"].as_f64().unwrap_or(1.0).max(0.1);
            let id = monitor["id"].as_i64().unwrap_or(0);
            let name = monitor["name"].as_str().unwrap_or("").to_string();
            by_id.insert(id, name.clone());
            let reserved = monitor["reserved"].as_array();
            let at = |index: usize| {
                reserved
                    .and_then(|values| values.get(index))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
            };
            monitors.push(MonitorData {
                name,
                x: monitor["x"].as_f64().unwrap_or(0.0),
                y: monitor["y"].as_f64().unwrap_or(0.0),
                width: monitor["width"].as_f64().unwrap_or(1920.0) / scale,
                height: monitor["height"].as_f64().unwrap_or(1080.0) / scale,
                scale,
                reserved: [at(0), at(1), at(2), at(3)],
                active: monitor["activeWorkspace"]["id"].as_i64().unwrap_or(1),
                focused: monitor["focused"].as_bool().unwrap_or(false),
            });
        }
    }

    let mut windows = Vec::new();
    if let Some(list) = hypr_json("j/clients").and_then(|value| value.as_array().cloned()) {
        for client in list {
            let workspace = client["workspace"]["id"].as_i64().unwrap_or(0);
            if workspace < 1 {
                continue;
            }
            let monitor_id = client["monitor"].as_i64().unwrap_or(-1);
            windows.push(WindowData {
                address: client["address"].as_str().unwrap_or("").to_string(),
                stable_id: client["stableId"].as_str().unwrap_or("").to_string(),
                class: client["class"].as_str().unwrap_or("").to_string(),
                title: client["title"].as_str().unwrap_or("").to_string(),
                xwayland: client["xwayland"].as_bool().unwrap_or(false),
                pinned: client["pinned"].as_bool().unwrap_or(false),
                floating: client["floating"].as_bool().unwrap_or(false),
                focus_history: client["focusHistoryID"].as_i64().unwrap_or(0),
                workspace,
                monitor: by_id.get(&monitor_id).cloned().unwrap_or_default(),
                x: client["at"][0].as_f64().unwrap_or(0.0),
                y: client["at"][1].as_f64().unwrap_or(0.0),
                width: client["size"][0].as_f64().unwrap_or(100.0),
                height: client["size"][1].as_f64().unwrap_or(100.0),
            });
        }
    }

    Snapshot { monitors, windows }
}

// -----------------------------------------------------------------------------
// UI
// -----------------------------------------------------------------------------

#[derive(Clone)]
struct Universe {
    windows: Rc<Vec<ApplicationWindow>>,
    pictures: Rc<RefCell<HashMap<String, Vec<Picture>>>>,
}

impl Universe {
    fn close(&self) {
        for window in self.windows.iter() {
            window.set_visible(false);
        }
        // Solta as texturas para o PSS voltar ao patamar ocioso.
        let mut pictures = self.pictures.borrow_mut();
        for list in pictures.values() {
            for picture in list {
                picture.set_paintable(None::<&gdk::Texture>);
            }
        }
        pictures.clear();
    }
}

struct Panel {
    window: ApplicationWindow,
    panel_box: GtkBox,
    fixed: Fixed,
    monitor: MonitorData,
    active: i64,
    group: i64,
    tile_w: i32,
    tile_h: i32,
    keys: Option<EventControllerKey>,
    numbers: Vec<Label>,
    outline: Option<GtkBox>,
}

struct OpenState {
    generation: u64,
    pictures: Rc<RefCell<HashMap<String, Vec<Picture>>>>,
}

struct CaptureJob {
    generation: u64,
    targets: Vec<Target>,
}

thread_local! {
    static OVERVIEW_STATE: RefCell<Option<Rc<AppState>>> = const { RefCell::new(None) };
}

struct AppState {
    provider: CssProvider,
    panels: RefCell<Vec<Panel>>,
    universe: Universe,
    open: RefCell<OpenState>,
    generation: Cell<u64>,
    capture_tx: mpsc::Sender<CaptureJob>,
    targets: RefCell<Vec<Target>>,
    idle_ticks: Cell<u32>,
}

impl AppState {
    fn toggle(&self) {
        let visible = self.panels.borrow().iter().any(|panel| panel.window.is_visible());
        if visible {
            self.universe.close();
            self.generation.set(self.generation.get() + 1);
            self.targets.borrow_mut().clear();
            return;
        }
        self.show();
    }

    fn show(&self) {
        let palette = load_palette();
        self.provider.load_from_string(&stylesheet(&palette));

        let snapshot = read_snapshot();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        {
            let mut open = self.open.borrow_mut();
            open.generation = generation;
            open.pictures.borrow_mut().clear();
        }

        let mut targets: Vec<Target> = Vec::new();
        let mut seen: HashMap<String, ()> = HashMap::new();

        {
            let mut panels = self.panels.borrow_mut();
            for panel in panels.iter_mut() {
                let Some(monitor) = snapshot
                    .monitors
                    .iter()
                    .find(|candidate| candidate.name == panel.monitor.name)
                    .cloned()
                else {
                    continue;
                };
                let spec = overview_layout_spec();
                panel.panel_box.set_margin_top(spec.top_margin);
                panel.monitor = monitor.clone();
                panel.group = (monitor.active.max(1) - 1) / (spec.cols * spec.rows);
                panel.active = monitor.active;
                panel.tile_w =
                    (((monitor.width - monitor.reserved[0] - monitor.reserved[2]) * spec.scale)
                        as i32)
                    .max(1);
                panel.tile_h =
                    (((monitor.height - monitor.reserved[1] - monitor.reserved[3]) * spec.scale)
                        as i32)
                    .max(1);

                self.rebuild(panel, &snapshot, spec);

                for window in snapshot.windows.iter() {
                    let index = window.workspace - panel.group * spec.cols * spec.rows - 1;
                    if !(0..spec.cols * spec.rows).contains(&index) {
                        continue;
                    }
                    if seen.insert(window.address.clone(), ()).is_none() {
                        let (width, height) =
                            preview_size(window, panel.tile_w, panel.tile_h, spec.scale);
                        targets.push(Target {
                            address: window.address.clone(),
                            stable_id: window.stable_id.clone(),
                            class: window.class.clone(),
                            title: window.title.clone(),
                            width: (width as f64 * monitor.scale).round() as i32,
                            height: (height as f64 * monitor.scale).round() as i32,
                        });
                    }
                }
            }
        }

        // Painel do monitor focado por último para receber o teclado.
        let focused = snapshot
            .monitors
            .iter()
            .find(|monitor| monitor.focused)
            .map(|monitor| monitor.name.clone());
        {
            let panels = self.panels.borrow();
            for panel in panels.iter() {
                if Some(&panel.monitor.name) != focused.as_ref() {
                    panel.window.present();
                }
            }
            for panel in panels.iter() {
                if Some(&panel.monitor.name) == focused.as_ref() {
                    panel.window.present();
                }
            }
        }

        self.targets.replace(targets);
        self.send_capture();

        // Refresh live previews every 700 ms ONLY while this open generation remains visible
        // (zero timers / zero wakeups while hidden).
        let active_gen = generation;
        glib::timeout_add_local(Duration::from_millis(700), move || {
            OVERVIEW_STATE.with(|slot| {
                let Some(st) = slot.borrow().as_ref().cloned() else {
                    return glib::ControlFlow::Break;
                };
                if st.generation.get() != active_gen {
                    return glib::ControlFlow::Break;
                }
                let visible = st.panels.borrow().iter().any(|p| p.window.is_visible());
                if !visible {
                    return glib::ControlFlow::Break;
                }
                st.send_capture();
                glib::ControlFlow::Continue
            })
        });
    }

    fn apply_preview(&self, generation: u64, address: String, preview: Preview) {
        let open = self.open.borrow();
        if generation != open.generation {
            return;
        }
        let pictures = open.pictures.borrow();
        let Some(list) = pictures.get(&address) else {
            return;
        };
        let bytes = glib::Bytes::from(&preview.bytes[..]);
        let texture = gdk::MemoryTexture::new(
            preview.width,
            preview.height,
            gdk::MemoryFormat::B8g8r8a8,
            &bytes,
            (preview.width * 4) as usize,
        );
        for picture in list {
            picture.set_paintable(Some(&texture));
        }
    }

    fn send_capture(&self) {
        let job = CaptureJob {
            generation: self.generation.get(),
            targets: self.targets.borrow().clone(),
        };
        if job.targets.is_empty() {
            return;
        }
        let _ = self.capture_tx.send(job);
    }

    fn rebuild(&self, panel: &mut Panel, snapshot: &Snapshot, spec: OverviewLayoutSpec) {
        while let Some(child) = panel.fixed.first_child() {
            panel.fixed.remove(&child);
        }
        panel.numbers.clear();
        panel.outline = None;

        let tile_count = spec.cols * spec.rows;
        let grid_width = spec.cols as i32 * panel.tile_w + (spec.cols as i32 - 1) * GAP;
        let grid_height = spec.rows as i32 * panel.tile_h + (spec.rows as i32 - 1) * GAP;
        panel.fixed.set_size_request(grid_width, grid_height);

        for index in 0..tile_count {
            let column = index % spec.cols;
            let row = index / spec.cols;
            let workspace = panel.group * tile_count + index + 1;
            let tile = GtkBox::new(Orientation::Vertical, 0);
            tile.add_css_class("tile");
            tile.set_size_request(panel.tile_w, panel.tile_h);

            let number = Label::new(Some(&workspace.to_string()));
            number.add_css_class("num");
            number.set_hexpand(true);
            number.set_vexpand(true);
            number.set_halign(Align::Center);
            number.set_valign(Align::Center);
            if workspace == panel.active {
                number.add_css_class("active");
            }
            tile.append(&number);
            panel.numbers.push(number);

            panel.fixed.put(
                &tile,
                (column as i32 * (panel.tile_w + GAP)) as f64,
                (row as i32 * (panel.tile_h + GAP)) as f64,
            );

            let click = GestureClick::new();
            let universe = self.universe.clone();
            click.connect_released(move |_, _, _, _| {
                universe.close();
                focus_workspace(workspace);
            });
            tile.add_controller(click);
        }

        // Previews por cima dos tiles, na mesma ordem de empilhamento do QML:
        // pinned no topo, depois floating, e por fim histórico de foco.
        let mut previews: Vec<&WindowData> = snapshot
            .windows
            .iter()
            .filter(|window| {
                (0..tile_count).contains(&(window.workspace - panel.group * tile_count - 1))
            })
            .collect();
        previews.sort_by(|a, b| {
            a.pinned
                .cmp(&b.pinned)
                .then(a.floating.cmp(&b.floating))
                .then(b.focus_history.cmp(&a.focus_history))
        });

        for window in previews {
            let index = window.workspace - panel.group * tile_count - 1;
            if !(0..tile_count).contains(&index) {
                continue;
            }
            let column = index % spec.cols;
            let row = index / spec.cols;
            let tile_x = column as i32 * (panel.tile_w + GAP);
            let tile_y = row as i32 * (panel.tile_h + GAP);

            let (width, height) = preview_size(window, panel.tile_w, panel.tile_h, spec.scale);
            let offset_x = ((window.x - panel.monitor.x - panel.monitor.reserved[0]) * spec.scale)
                .round() as i32;
            let offset_y = ((window.y - panel.monitor.y - panel.monitor.reserved[1]) * spec.scale)
                .round() as i32;
            let x = (tile_x + offset_x).clamp(tile_x, tile_x + panel.tile_w - width);
            let y = (tile_y + offset_y).clamp(tile_y, tile_y + panel.tile_h - height);

            let parts = build_preview(window, width, height);
            let preview = parts.root;
            let opacity = if window.monitor == panel.monitor.name { 1.0 } else { 0.4 };
            preview.set_opacity(opacity);
            panel.fixed.put(&preview, x as f64, y as f64);

            attach_gestures(
                &preview,
                &parts.scrim,
                window,
                panel.group,
                panel.tile_w,
                panel.tile_h,
                tile_x,
                tile_y,
                x,
                y,
                &panel.fixed,
                &self.universe,
            );

            self.open
                .borrow()
                .pictures
                .borrow_mut()
                .entry(window.address.clone())
                .or_default()
                .push(parts.picture);
        }

        // Indicador do workspace ativo, acima dos previews.
        let active_index = panel.active - panel.group * tile_count - 1;
        if (0..tile_count).contains(&active_index) {
            let outline = GtkBox::new(Orientation::Vertical, 0);
            outline.add_css_class("outline");
            outline.set_size_request(panel.tile_w, panel.tile_h);
            outline.set_can_target(false);
            panel.fixed.put(
                &outline,
                ((active_index % spec.cols) as i32 * (panel.tile_w + GAP)) as f64,
                ((active_index / spec.cols) as i32 * (panel.tile_h + GAP)) as f64,
            );
            panel.outline = Some(outline);
        }

        self.install_keys(panel, spec);
    }

    fn install_keys(&self, panel: &mut Panel, spec: OverviewLayoutSpec) {
        if let Some(keys) = panel.keys.take() {
            panel.window.remove_controller(&keys);
        }

        let keys = EventControllerKey::new();
        let universe = self.universe.clone();
        let fixed = panel.fixed.clone();
        let outline = panel.outline.clone();
        let numbers = panel.numbers.clone();
        let group = panel.group;
        let tile_w = panel.tile_w;
        let tile_h = panel.tile_h;
        let tile_count = spec.cols * spec.rows;
        let active = Rc::new(Cell::new(panel.active));

        keys.connect_key_pressed(move |_, key, _, _| {
            use gdk::Key;
            match key {
                Key::Escape | Key::Return | Key::KP_Enter => {
                    universe.close();
                    glib::Propagation::Stop
                }
                Key::Left | Key::Right | Key::Up | Key::Down => {
                    let current = active.get().max(1);
                    let min = group * tile_count + 1;
                    let max = min + tile_count - 1;
                    let target = match key {
                        Key::Left => {
                            let next = current - 1;
                            if next < min { max } else { next }
                        }
                        Key::Right => {
                            let next = current + 1;
                            if next > max { min } else { next }
                        }
                        Key::Up => {
                            let next = current - spec.cols;
                            if next < min { next + tile_count } else { next }
                        }
                        _ => {
                            let next = current + spec.cols;
                            if next > max { next - tile_count } else { next }
                        }
                    };
                    active.set(target);
                    focus_workspace(target);

                    let index = target - group * tile_count - 1;
                    for (position, label) in numbers.iter().enumerate() {
                        if position as i64 == index {
                            label.add_css_class("active");
                        } else {
                            label.remove_css_class("active");
                        }
                    }
                    if let Some(outline) = outline.as_ref() {
                        fixed.move_(
                            outline,
                            ((index % spec.cols) as i32 * (tile_w + GAP)) as f64,
                            ((index / spec.cols) as i32 * (tile_h + GAP)) as f64,
                        );
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });

        panel.window.add_controller(keys.clone());
        panel.keys = Some(keys);
    }
}

#[derive(Clone)]
struct Target {
    address: String,
    stable_id: String,
    class: String,
    title: String,
    width: i32,
    height: i32,
}

fn preview_size(window: &WindowData, tile_w: i32, tile_h: i32, scale: f64) -> (i32, i32) {
    let width = ((window.width * scale).round() as i32).clamp(1, tile_w);
    let height = ((window.height * scale).round() as i32).clamp(1, tile_h);
    (width, height)
}

pub(crate) fn icon_for(class: &str, size: i32) -> Image {
    if let Some(display) = gdk::Display::default() {
        let theme = IconTheme::for_display(&display);
        let name = if class.is_empty() {
            "application-x-executable"
        } else {
            class
        };
        let resolved_name = if theme.has_icon(name) {
            name
        } else {
            "application-x-executable"
        };
        let paintable = theme.lookup_icon(
            resolved_name,
            &[],
            size,
            1,
            TextDirection::None,
            IconLookupFlags::empty(),
        );
        if let Some(path) = paintable.file().and_then(|f| f.path()) {
            let px = (size * 2).max(size);
            if let Ok(pb) = gdk_pixbuf::Pixbuf::from_file_at_scale(&path, px, px, true) {
                let tex = gdk::Texture::for_pixbuf(&pb);
                let img = Image::from_paintable(Some(&tex));
                img.set_pixel_size(size);
                return img;
            }
        }
    }
    let img = Image::new();
    img.set_pixel_size(size);
    img
}

struct PreviewParts {
    root: gtk4::Overlay,
    picture: Picture,
    scrim: GtkBox,
}

fn build_preview(window: &WindowData, width: i32, height: i32) -> PreviewParts {
    let overlay = gtk4::Overlay::new();
    overlay.add_css_class("preview");
    overlay.set_size_request(width, height);
    overlay.set_overflow(Overflow::Hidden);

    let picture = Picture::new();
    picture.add_css_class("preview-picture");
    picture.set_content_fit(gtk4::ContentFit::Fill);
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    overlay.set_child(Some(&picture));

    // Ícone sempre visível por cima da captura, como no Quickshell.
    let min_dim = width.min(height) as f64;
    let ratio = if 48.0 > min_dim { 0.45 } else { 0.25 };
    let icon_size = ((min_dim * ratio).round() as i32).clamp(12, 160);
    let icon = icon_for(&window.class, icon_size);
    icon.set_pixel_size(icon_size);
    icon.set_halign(Align::Center);
    icon.set_valign(Align::Center);
    icon.set_can_target(false);
    overlay.add_overlay(&icon);

    let scrim = GtkBox::new(Orientation::Vertical, 0);
    scrim.add_css_class("scrim");
    scrim.set_can_target(false);
    overlay.add_overlay(&scrim);

    let frame = GtkBox::new(Orientation::Vertical, 0);
    frame.add_css_class("preview-frame");
    frame.set_can_target(false);
    overlay.add_overlay(&frame);

    let motion = EventControllerMotion::new();
    let scrim_enter = scrim.clone();
    motion.connect_enter(move |_, _, _| scrim_enter.add_css_class("hover"));
    let scrim_leave = scrim.clone();
    motion.connect_leave(move |_| scrim_leave.remove_css_class("hover"));
    overlay.add_controller(motion);

    let xwayland = if window.xwayland { "[XWayland] " } else { "" };
    let tooltip = if window.title.is_empty() {
        format!("[{0}] {xwayland}", window.class)
    } else {
        format!("{}\n[{}] {xwayland}", window.title, window.class)
    };
    overlay.set_tooltip_text(Some(&tooltip));

    PreviewParts { root: overlay, picture, scrim }
}

#[allow(clippy::too_many_arguments)]
fn attach_gestures(
    preview: &gtk4::Overlay,
    scrim: &GtkBox,
    window: &WindowData,
    group: i64,
    tile_w: i32,
    tile_h: i32,
    tile_x: i32,
    tile_y: i32,
    origin_x: i32,
    origin_y: i32,
    fixed: &Fixed,
    universe: &Universe,
) {
    let address = window.address.clone();
    let workspace = window.workspace;
    let (width, height) = preview_size(window, tile_w, tile_h, overview_layout_spec().scale);
    let origin = (origin_x as f64, origin_y as f64);

    // Um único gesto manual: press guarda o ponto agarrado, motion desloca,
    // release decide entre foco (clique) e mover de workspace (arrasto).
    let pressed = Rc::new(Cell::new(false));
    let moved = Rc::new(Cell::new(false));
    let grab = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let start = Rc::new(Cell::new(origin));
    let position = Rc::new(Cell::new(origin));

    let scrim_press = scrim.clone();
    let click = GestureClick::new();
    click.set_button(0);

    let pressed_press = pressed.clone();
    let moved_press = moved.clone();
    let grab_press = grab.clone();
    let start_press = start.clone();
    let position_press = position.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        if gesture.current_button() != 1 {
            return;
        }
        pressed_press.set(true);
        moved_press.set(false);
        scrim_press.add_css_class("pressed");
        grab_press.set((x, y));
        let current = position_press.get();
        start_press.set(current);
    });

    let pressed_motion = pressed.clone();
    let moved_motion = moved.clone();
    let grab_motion = grab.clone();
    let start_motion = start.clone();
    let position_motion = position.clone();
    let fixed_motion = fixed.clone();
    let preview_motion = preview.clone();
    let motion = EventControllerMotion::new();
    motion.connect_motion(move |_, x, y| {
        if !pressed_motion.get() {
            return;
        }
        let (current_x, current_y) = position_motion.get();
        let (grab_x, grab_y) = grab_motion.get();
        let next_x = current_x + x - grab_x;
        let next_y = current_y + y - grab_y;
        fixed_motion.move_(&preview_motion, next_x, next_y);
        position_motion.set((next_x, next_y));

        let (start_x, start_y) = start_motion.get();
        if (next_x - start_x).abs() + (next_y - start_y).abs() > 6.0 {
            moved_motion.set(true);
        }
    });

    let pressed_release = pressed.clone();
    let moved_release = moved.clone();
    let start_release = start.clone();
    let position_release = position.clone();
    let fixed_release = fixed.clone();
    let preview_release = preview.clone();
    let universe_release = universe.clone();
    let address_release = address.clone();
    let scrim_release = scrim.clone();
    click.connect_released(move |gesture, _, x, y| {
        match gesture.current_button() {
            2 => close_window(&address_release),
            1 => {
                if !pressed_release.get() {
                    return;
                }
                pressed_release.set(false);
                scrim_release.remove_css_class("pressed");

                let (current_x, current_y) = position_release.get();
                let pointer_x = current_x + x;
                let pointer_y = current_y + y;
                let (start_x, start_y) = start_release.get();

                if !moved_release.get() {
                    fixed_release.move_(&preview_release, start_x, start_y);
                    position_release.set((start_x, start_y));
                    universe_release.close();
                    focus_window(&address_release);
                    return;
                }

                let spec = overview_layout_spec();
                let grid_w = spec.cols as i32 * (tile_w + GAP) - GAP;
                let grid_h = spec.rows as i32 * (tile_h + GAP) - GAP;
                let inside = pointer_x >= 0.0
                    && pointer_y >= 0.0
                    && pointer_x < grid_w as f64
                    && pointer_y < grid_h as f64;
                if !inside {
                    fixed_release.move_(&preview_release, start_x, start_y);
                    position_release.set((start_x, start_y));
                    return;
                }

                let column =
                    (pointer_x as i32 / (tile_w + GAP)).clamp(0, spec.cols as i32 - 1);
                let row = (pointer_y as i32 / (tile_h + GAP)).clamp(0, spec.rows as i32 - 1);
                let target = group * spec.cols * spec.rows + row as i64 * spec.cols + column as i64 + 1;

                if target == workspace {
                    fixed_release.move_(&preview_release, start_x, start_y);
                    position_release.set((start_x, start_y));
                    return;
                }

                move_window(&address_release, target);

                // A janela mantém o deslocamento dentro do tile de origem.
                let relative_x = start_x - tile_x as f64;
                let relative_y = start_y - tile_y as f64;
                let left = column as f64 * (tile_w + GAP) as f64;
                let top = row as f64 * (tile_h + GAP) as f64;
                let next_x = (left + relative_x).clamp(left, left + (tile_w - width) as f64);
                let next_y = (top + relative_y).clamp(top, top + (tile_h - height) as f64);
                fixed_release.move_(&preview_release, next_x, next_y);
                position_release.set((next_x, next_y));
            }
            _ => {}
        }
    });

    preview.add_controller(click);
    preview.add_controller(motion);
}

fn listen_for_toggle() {
    std::thread::spawn(move || {
        let path = socket_path();
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(_) => return,
        };
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut command = String::new();
            if stream.read_to_string(&mut command).is_ok() && command.trim() == "toggle" {
                glib::MainContext::default().invoke(|| {
                    OVERVIEW_STATE.with(|slot| {
                        if let Some(st) = slot.borrow().as_ref().cloned() {
                            st.toggle();
                        }
                    });
                });
            }
        }
    });
}

fn capture_worker(jobs: mpsc::Receiver<CaptureJob>) {
    let mut capturer: Option<Capturer> = None;
    while let Ok(mut job) = jobs.recv() {
        // Descarta pedidos vencidos: só o mais recente interessa.
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        if capturer.is_none() {
            capturer = Capturer::new();
        }
        let Some(capturer) = capturer.as_mut() else { continue };
        let toplevels = capturer.toplevels();
        for target in &job.targets {
            let identifier = toplevels
                .iter()
                .find(|t| !target.stable_id.is_empty() && t.identifier == target.stable_id)
                .or_else(|| {
                    toplevels.iter().find(|t| {
                        !target.class.is_empty()
                            && t.app_id.eq_ignore_ascii_case(&target.class)
                            && (target.title.is_empty() || t.title == target.title)
                    })
                })
                .map(|t| t.identifier.clone());
            let Some(identifier) = identifier else { continue };
            if let Some(preview) = capturer.capture(&identifier, target.width, target.height) {
                let generation = job.generation;
                let address = target.address.clone();
                glib::MainContext::default().invoke(move || {
                    OVERVIEW_STATE.with(|slot| {
                        if let Some(st) = slot.borrow().as_ref().cloned() {
                            st.apply_preview(generation, address, preview);
                        }
                    });
                });
            }
        }
    }
}

fn build_ui(app: &Application, open_immediately: bool) {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
    let palette = load_palette();
    let provider = CssProvider::new();
    provider.load_from_string(&stylesheet(&palette));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    let mut windows = Vec::new();
    let mut panels = Vec::new();

    if let Some(display) = gdk::Display::default() {
        let display_monitors = display.monitors();
        for index in 0..display_monitors.n_items() {
            let Some(monitor) = display_monitors
                .item(index)
                .and_then(|item| item.downcast::<gdk::Monitor>().ok())
            else {
                continue;
            };
            let name = monitor
                .connector()
                .map(|value| value.to_string())
                .unwrap_or_default();

            let window = ApplicationWindow::builder()
                .application(app)
                .title("Soberano Overview")
                .build();
            window.init_layer_shell();
            window.set_namespace(Some("soberano-overview-rs"));
            window.set_layer(Layer::Overlay);
            window.set_monitor(Some(&monitor));
            window.set_anchor(Edge::Top, true);
            window.set_anchor(Edge::Bottom, true);
            window.set_anchor(Edge::Left, true);
            window.set_anchor(Edge::Right, true);
            window.set_exclusive_zone(-1);
            window.set_keyboard_mode(KeyboardMode::Exclusive);

            let root = GtkBox::new(Orientation::Vertical, 0);
            root.add_css_class("root");
            root.set_hexpand(true);
            root.set_vexpand(true);
            window.set_child(Some(&root));

            let panel_box = GtkBox::new(Orientation::Vertical, 0);
            panel_box.add_css_class("panel");
            panel_box.set_halign(Align::Center);
            panel_box.set_valign(Align::Start);
            panel_box.set_margin_top(PANEL_TOP);
            root.append(&panel_box);

            let fixed = Fixed::new();
            panel_box.append(&fixed);

            windows.push(window.clone());
            panels.push(Panel {
                window,
                panel_box,
                fixed,
                monitor: MonitorData {
                    name,
                    scale: 1.0,
                    width: 1920.0,
                    height: 1080.0,
                    ..Default::default()
                },
                active: 1,
                group: 0,
                tile_w: 300,
                tile_h: 170,
                keys: None,
                numbers: Vec::new(),
                outline: None,
            });
        }
    }

    let pictures = Rc::new(RefCell::new(HashMap::new()));
    let universe = Universe {
        windows: Rc::new(windows),
        pictures: pictures.clone(),
    };

    let (jobs_tx, jobs_rx) = mpsc::channel::<CaptureJob>();
    std::thread::spawn(move || capture_worker(jobs_rx));

    let state = Rc::new(AppState {
        provider,
        panels: RefCell::new(panels),
        universe: universe.clone(),
        open: RefCell::new(OpenState {
            generation: 0,
            pictures: pictures.clone(),
        }),
        generation: Cell::new(0),
        capture_tx: jobs_tx,
        targets: RefCell::new(Vec::new()),
        idle_ticks: Cell::new(0),
    });

    OVERVIEW_STATE.with(|slot| {
        *slot.borrow_mut() = Some(state.clone());
    });

    // Clique no fundo fecha, como o HyprlandFocusGrab do Quickshell.
    for panel in state.panels.borrow().iter() {
        let Some(child) = panel.window.child() else { continue };
        let click = GestureClick::new();
        let universe = universe.clone();
        let panel_box = child.first_child();
        let root = child.clone();
        click.connect_released(move |_, _, x, y| {
            let inside = panel_box
                .as_ref()
                .and_then(|panel_box| panel_box.compute_bounds(&root))
                .map(|bounds| {
                    x >= bounds.x() as f64
                        && y >= bounds.y() as f64
                        && x <= (bounds.x() + bounds.width()) as f64
                        && y <= (bounds.y() + bounds.height()) as f64
                })
                .unwrap_or(false);
            if !inside {
                universe.close();
            }
        });
        child.add_controller(click);
    }

    listen_for_toggle();

    if open_immediately {
        let st_open = state.clone();
        glib::idle_add_local_once(move || {
            st_open.toggle();
        });
    }

    // Daemon ocioso custa ~79 MB. Depois de SOBERANO_OVERVIEW_IDLE segundos
    // fechado (padrão 120, 0 desliga), encerra; o launcher sobe de novo no
    // próximo Super + A, com partida fria de poucos milissegundos.
    let idle_state = state.clone();
    let idle_app = app.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        let visible = idle_state
            .panels
            .borrow()
            .iter()
            .any(|panel| panel.window.is_visible());
        if visible {
            idle_state.idle_ticks.set(0);
            return glib::ControlFlow::Continue;
        }
        let timeout = env::var("SOBERANO_OVERVIEW_IDLE")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(120);
        if timeout == 0 {
            return glib::ControlFlow::Continue;
        }
        let ticks = idle_state.idle_ticks.get() + 1;
        idle_state.idle_ticks.set(ticks);
        if ticks * 5 >= timeout {
            idle_app.quit();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn main() {
    soberano_theme_style::init_fast_gtk_env();
    let args: Vec<String> = env::args().collect();
    let invoked_as_switcher = args
        .first()
        .is_some_and(|a| a.ends_with("soberano-switcher"));
    if invoked_as_switcher
        || args
            .iter()
            .any(|a| a == "--switcher" || a == "--switcher-prev")
    {
        let reverse = args
            .iter()
            .any(|a| a == "--switcher-prev" || a == "--prev" || a == "--reverse");
        switcher::run(reverse);
        return;
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "soberano-overview-rs — Overview de workspaces + Switcher Alt+Tab visual\n\
             Uso:\n\
               soberano-overview-rs                 Daemon do overview (Super + A)\n\
               soberano-overview-rs --toggle        Alterna visibilidade do overview\n\
               soberano-overview-rs --open          Abre o overview (sobe o daemon se preciso)\n\
               soberano-overview-rs --switcher      Abre switcher Alt+Tab visual (MRU)\n\
               soberano-overview-rs --switcher-prev Abre switcher Alt+Tab reverso"
        );
        return;
    }

    let open_mode = args.iter().any(|argument| argument == "--open");

    if args.iter().any(|argument| argument == "--toggle") {
        match UnixStream::connect(socket_path()) {
            Ok(mut stream) => {
                let _ = stream.write_all(b"toggle");
            }
            Err(_) => std::process::exit(1),
        }
        return;
    }

    // Daemon já vivo: se --open, alterna a UI imediatamente; caso contrário não duplica.
    if let Ok(mut stream) = UnixStream::connect(socket_path()) {
        if open_mode {
            let _ = stream.write_all(b"toggle");
        }
        return;
    }

    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| build_ui(app, open_mode));
    app.run_with_args(&["soberano-overview-rs"]);
}
