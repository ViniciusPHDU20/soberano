// language: Rust, file: src/gui.rs, target: soberano-audiod-rs
// GTK4 + soberano-theme-style front-end. Talks to the daemon exclusively through the
// JSON-RPC Unix socket. A single persistent RPC worker thread (one current_thread tokio
// runtime) processes commands and full snapshots; a separate event-watcher thread follows
// state.changed. Both feed an async-channel drained by the GTK main loop via
// glib::spawn_future_local (no polling timer). No Rc ever crosses threads.
// Rows are rebuilt only when their structure changes; volume/mute update in place so
// dragging a fader is not interrupted by an incoming state.changed event.

use crate::ipc;
use crate::store::{load_config, Paths};
use gtk4::prelude::*;
use gtk4::{
    gdk, gio, glib, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropDown,
    Entry, Label, Notebook, Orientation, ProgressBar, Scale, ScrolledWindow, ToggleButton,
};
use async_channel::Sender as UiSender;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const APP_ID: &str = "org.soberano.audiod";

enum UiMsg {
    Refresh,
    Data(Value, Value, Value, Value),
    ActionError(String),
    ActionNotice(String),
    Offline(String),
}

/// Local fader state: while a volume change is still in flight (or the user is dragging),
/// incoming daemon snapshots must not overwrite the thumb position.
type PendingVolume = Rc<Cell<Option<(f32, Instant)>>>;

struct ChannelRow {
    id: String,
    scale: Scale,
    value_label: Label,
    mute: ToggleButton,
    meter: Option<ProgressBar>,
    pending: PendingVolume,
}

struct AppRow {
    id: u32,
    scale: Scale,
    value_label: Label,
    mute: ToggleButton,
    pending: PendingVolume,
}

struct GuiState {
    rpc_tx: tokio::sync::mpsc::UnboundedSender<RpcCmd>,
    known_channels: Rc<RefCell<Vec<String>>>,
    known_scenes: Rc<RefCell<Vec<String>>>,
    updating: Rc<Cell<bool>>,
    refresh_scheduled: Rc<Cell<bool>>,
    refresh_in_flight: Rc<Cell<bool>>,
    refresh_again: Rc<Cell<bool>>,
    status_label: Label,
    status_dot: Label,
    notice_label: Label,
    notice_clear: Rc<RefCell<Option<glib::SourceId>>>,
    start_btn: Button,
    default_sink_box: GtkBox,
    default_sink_dd: DropDown,
    scene_box: GtkBox,
    scene_dd: DropDown,
    channels_box: GtkBox,
    apps_box: GtkBox,
    scenes_box: GtkBox,
    header_sig: String,
    channels_sig: String,
    apps_sig: String,
    scenes_sig: String,
    channel_rows: Vec<ChannelRow>,
    app_rows: Vec<AppRow>,
    _theme_monitors: Vec<gio::FileMonitor>,
}

fn build_css() -> String {
    let colors = soberano_theme_style::load_matugen_gtk_css();
    let (st, texture) = soberano_theme_style::ThemeUiStyle::resolve_for_app(
        "audio",
        ".audio-shell",
        ".audio-card, .audio-header",
    );
    let shell_bg = st.shell_bg_css("@window_bg_color");
    let shell_border = st.shell_border_css("@accent_color", "@window_fg_color");
    let entry_sb = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
    let bar_alpha = (st.shell_bg_alpha * 0.94).clamp(0.55, 1.0);
    let header_card_alpha = (st.shell_bg_alpha * 0.64).clamp(0.38, 0.86);
    let card_alpha = (st.shell_bg_alpha * 0.78).clamp(0.46, 0.90);
    format!(
        r#"{colors}
window.audio-window, window.audio-window.background {{
    background-color: transparent;
    background-image: none;
    color: @window_fg_color;
    font-family: {font_family};
}}
window.audio-window headerbar {{
    background-image: none;
    background-color: alpha(@window_bg_color, {bar_alpha:.2});
    color: @window_fg_color;
    border-bottom: 1px solid alpha(@accent_color, 0.24);
    box-shadow: none;
}}
window.audio-window headerbar title,
window.audio-window headerbar windowcontrols button {{
    color: @window_fg_color;
}}
.audio-shell {{
    background-image: none;
    background-color: {shell_bg};
    border: {shell_bw}px solid {shell_border};
    border-radius: {shell_radius}px;
    box-shadow: none;
    margin: 0px;
    padding: 14px 16px 16px 16px;
    font-family: {font_family};
}}
.audio-header {{
    background-image: none;
    padding: 10px 12px;
    border: {shell_bw}px solid {shell_border};
    border-radius: {card_radius}px;
    background-color: alpha(@card_bg_color, {header_card_alpha:.2});
}}
.audio-title {{
    font-size: 14px;
    font-weight: 800;
    color: @accent_color;
    letter-spacing: {letter_spacing};
    text-transform: {title_transform};
}}
.audio-sub {{
    font-size: 11px;
    color: alpha(@window_fg_color, 0.64);
}}
.audio-dot {{
    font-size: 12px;
    font-weight: 800;
    color: @accent_color;
}}
.audio-dot-offline {{
    color: alpha(@window_fg_color, 0.42);
}}
.audio-section-title {{
    font-size: 12px;
    font-weight: 800;
    color: alpha(@window_fg_color, 0.86);
    letter-spacing: {letter_spacing};
    text-transform: {title_transform};
    margin-top: 6px;
}}
.audio-card {{
    background-image: none;
    background-color: alpha(@card_bg_color, {card_alpha:.2});
    border: 1px solid alpha(@window_fg_color, 0.12);
    border-radius: {card_radius}px;
    padding: 8px 10px;
}}
.audio-card-active {{
    border-color: alpha(@accent_color, 0.60);
}}
.audio-badge {{
    font-size: 10px;
    font-weight: 800;
    color: @accent_fg_color;
    background-color: @accent_color;
    border-radius: {pill_radius}px;
    padding: 1px 8px;
    letter-spacing: 0.04em;
}}
.audio-warn {{
    color: @destructive_color;
}}
.audio-name {{
    font-size: 13px;
    font-weight: 700;
    color: @window_fg_color;
}}
.audio-meta {{
    font-size: 11px;
    color: alpha(@window_fg_color, 0.60);
}}
.audio-value {{
    font-size: 11.5px;
    font-weight: 700;
    color: @accent_color;
    min-width: 46px;
}}
button.audio-btn {{
    background-image: none;
    background-color: alpha(@card_bg_color, 0.85);
    border: 1px solid alpha(@accent_color, 0.35);
    border-radius: {control_radius}px;
    color: @window_fg_color;
    font-size: 11.5px;
    font-weight: 700;
    padding: 6px 10px;
    box-shadow: none;
    outline-style: none;
    outline-width: 0px;
    outline-color: transparent;
}}
button.audio-btn:hover {{
    background-image: none;
    background-color: @accent_color;
    color: @accent_fg_color;
    border-color: @accent_color;
}}
button.audio-btn:checked {{
    background-image: none;
    background-color: @accent_color;
    color: @accent_fg_color;
}}
button.audio-btn-primary {{
    background-image: none;
    background-color: @accent_color;
    color: @accent_fg_color;
    border-color: @accent_color;
}}
button.audio-btn-primary:hover {{
    background-image: none;
    background-color: alpha(@accent_color, 0.85);
    color: @accent_fg_color;
}}
dropdown > button, entry, scale, notebook tab {{
    border-radius: {control_radius}px;
    outline-style: none;
    outline-width: 0px;
    outline-color: transparent;
}}
dropdown > button {{
    background-image: none;
    background-color: alpha(@card_bg_color, 0.88);
    border: 1px solid alpha(@window_fg_color, 0.18);
    color: @window_fg_color;
    box-shadow: none;
}}
dropdown > button:hover {{
    border-color: alpha(@accent_color, 0.70);
}}
popover > contents {{
    background-image: none;
    background-color: @window_bg_color;
    color: @window_fg_color;
    border: 1px solid alpha(@accent_color, 0.45);
    border-radius: {card_radius}px;
}}
popover listview {{
    background-color: transparent;
    color: @window_fg_color;
}}
popover listview row:selected {{
    background-color: alpha(@accent_color, 0.24);
    color: @window_fg_color;
}}
entry {{
    background-image: none;
    background-color: alpha(@card_bg_color, 0.86);
    border: 1px solid alpha(@window_fg_color, 0.18);
    color: @window_fg_color;
    box-shadow: none;
}}
entry:focus-within {{
    border-color: @accent_color;
}}
scrolledwindow, scrolledwindow viewport {{
    background-color: transparent;
}}
scale trough {{
    min-height: 6px;
    border-radius: {pill_radius}px;
    background-color: alpha(@window_fg_color, 0.14);
}}
scale.vertical trough {{
    min-width: 8px;
    min-height: 150px;
}}
scale highlight {{
    min-height: 6px;
    border-radius: {pill_radius}px;
    background-color: @accent_color;
}}
scale.vertical highlight {{
    min-width: 8px;
}}
scale slider {{
    min-width: 14px;
    min-height: 14px;
    border-radius: {pill_radius}px;
    background-color: @accent_color;
    border: 2px solid @accent_fg_color;
}}
.audio-shell.audio-compact .audio-card {{
    padding: 4px 8px;
    border-radius: {control_radius}px;
}}
.audio-shell.audio-compact .audio-header {{
    padding: 6px 10px;
}}
.audio-shell.audio-compact .audio-name {{
    font-size: 12px;
}}
.audio-shell.audio-compact scale trough,
.audio-shell.audio-compact scale highlight {{
    min-height: 4px;
}}
.audio-shell.audio-compact scale slider {{
    min-width: 11px;
    min-height: 11px;
}}
.audio-shell.audio-console .audio-header {{
    border-bottom: 2px solid alpha(@accent_color, 0.55);
}}
.audio-console-strip {{
    min-width: 158px;
    padding: 12px 10px;
    border-top: 3px solid @accent_color;
    background-color: alpha(@window_bg_color, 0.58);
}}
.audio-console-strip scale.vertical trough {{
    min-width: 10px;
    min-height: 190px;
    background-color: alpha(@window_fg_color, 0.14);
}}
.audio-console-strip scale.vertical highlight {{
    min-width: 10px;
}}
.audio-console-strip scale.vertical slider {{
    min-width: 24px;
    min-height: 12px;
    border-radius: 3px;
}}
.audio-console-val {{
    font-family: 'JetBrainsMono Nerd Font', monospace;
    font-size: 16px;
    font-weight: 900;
    color: @accent_color;
}}
.audio-meter trough {{
    min-height: 5px;
    border-radius: 2px;
    background-color: alpha(@window_fg_color, 0.14);
}}
.audio-meter progress {{
    min-height: 5px;
    border-radius: 2px;
    background-color: @accent_color;
}}
.audio-shell.audio-split .audio-col-channels,
.audio-shell.audio-split .audio-col-apps {{
    background-color: alpha(@card_bg_color, 0.46);
    border: 1px solid alpha(@accent_color, 0.28);
    border-top: 3px solid @accent_color;
    border-radius: {card_radius}px;
    padding: 10px 12px;
}}
.audio-rack-unit {{
    border-radius: 3px;
    border-top: 1px solid alpha(@window_fg_color, 0.22);
    border-bottom: 1px solid alpha(@window_fg_color, 0.22);
    border-left: 6px solid @accent_color;
    border-right: 6px solid alpha(@window_fg_color, 0.28);
    padding: 8px 12px;
    background-color: alpha(@window_bg_color, 0.62);
}}
.audio-rack-unit .audio-name {{
    font-family: 'JetBrainsMono Nerd Font', monospace;
    text-transform: uppercase;
    letter-spacing: 0.06em;
}}
.audio-rack-unit scale slider {{
    min-width: 12px;
    min-height: 18px;
    border-radius: 2px;
}}
.audio-rack-tag {{
    font-family: 'JetBrainsMono Nerd Font', monospace;
    font-size: 10px;
    font-weight: 900;
    color: @accent_fg_color;
    background-color: @accent_color;
    border-radius: 2px;
    padding: 2px 6px;
    letter-spacing: 0.06em;
}}
.audio-broadcast-bar {{
    background-color: alpha(@accent_color, 0.16);
    border: 1px solid alpha(@accent_color, 0.55);
    border-left: 4px solid @accent_color;
    border-radius: {card_radius}px;
    padding: 8px 12px;
}}
.audio-broadcast-pill {{
    font-size: 10.5px;
    font-weight: 900;
    color: @accent_fg_color;
    background-color: @accent_color;
    border-radius: 999px;
    padding: 2px 10px;
    letter-spacing: 0.08em;
}}
.audio-shell.audio-streamer .audio-col-apps {{
    background-color: alpha(@card_bg_color, 0.56);
    border: 1px solid alpha(@accent_color, 0.42);
    border-radius: {card_radius}px;
    padding: 10px 12px;
}}
.audio-shell.audio-streamer .audio-card {{
    border-left: 3px solid @accent_color;
    border-radius: 14px;
}}
.audio-shell.audio-streamer scale trough,
.audio-shell.audio-streamer scale highlight {{
    min-height: 9px;
    border-radius: 999px;
}}
.audio-shell.audio-streamer .audio-value {{
    font-size: 14px;
    font-weight: 900;
}}
.audio-grid-card {{
    min-width: 240px;
    padding: 14px 16px;
    border-top: 3px solid alpha(@accent_color, 0.72);
}}
.audio-grid-hero {{
    font-family: 'JetBrainsMono Nerd Font', monospace;
    font-size: 26px;
    font-weight: 900;
    color: @accent_color;
}}
.audio-grid-card scale trough,
.audio-grid-card scale highlight {{
    min-height: 9px;
}}
.audio-shell.audio-minimal .audio-header {{
    background-color: transparent;
    border-color: transparent;
    border-bottom: 1px solid alpha(@window_fg_color, 0.12);
    border-radius: 0px;
    padding: 6px 8px;
}}
.audio-shell.audio-minimal .audio-card {{
    background-color: alpha(@card_bg_color, 0.42);
    border: 1px solid alpha(@window_fg_color, 0.08);
    padding: 10px 14px;
}}
.audio-shell.audio-minimal scale trough,
.audio-shell.audio-minimal scale highlight {{
    min-height: 3px;
}}
.audio-shell.audio-sidebar .audio-header {{
    min-width: 242px;
    padding: 16px 14px;
    border-right: 2px solid alpha(@accent_color, 0.40);
    background-color: alpha(@window_bg_color, 0.54);
}}
.audio-shell.audio-patchbay .audio-col-channels {{
    background-color: alpha(@window_bg_color, 0.48);
    border: 1px solid alpha(@accent_color, 0.34);
    border-right: 2px dashed alpha(@accent_color, 0.58);
    border-radius: 3px;
    padding: 10px 12px;
}}
.audio-shell.audio-patchbay .audio-col-apps {{
    background-color: alpha(@window_bg_color, 0.40);
    border: 1px solid alpha(@window_fg_color, 0.18);
    border-radius: 3px;
    padding: 10px 12px;
}}
.audio-patch-node {{
    border-radius: 2px;
    border: 1px solid alpha(@accent_color, 0.36);
    border-left: 3px solid @accent_color;
    padding: 7px 10px;
    font-family: 'JetBrainsMono Nerd Font', monospace;
}}
.audio-patch-port {{
    font-family: 'JetBrainsMono Nerd Font', monospace;
    font-size: 10px;
    font-weight: 800;
    color: @accent_fg_color;
    background-color: alpha(@accent_color, 0.90);
    border-radius: 2px;
    padding: 1px 6px;
}}
.audio-patch-empty {{
    border: 1px dashed alpha(@accent_color, 0.42);
    border-radius: 3px;
    padding: 14px 12px;
    background-color: alpha(@card_bg_color, 0.35);
}}
notebook, notebook > stack, notebook > header, notebook > header tabs {{
    background-image: none;
    background-color: transparent;
    border-color: alpha(@window_fg_color, 0.14);
}}
notebook tab {{
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 700;
    color: alpha(@window_fg_color, 0.66);
    background-color: transparent;
    box-shadow: none;
    border-bottom: 2px solid transparent;
}}
notebook tab:checked {{
    color: @accent_color;
    box-shadow: none;
    border-bottom: 2px solid @accent_color;
}}
{entry_sb}
{texture}
"#,
        shell_bw = st.shell_bw,
        shell_radius = st.shell_radius,
        font_family = st.font_family,
        letter_spacing = st.letter_spacing,
        title_transform = st.title_transform,
        card_radius = st.card_radius,
        control_radius = st.control_radius,
        pill_radius = st.pill_radius,
    )
}

fn sync_gtk_color_scheme() {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
}

fn install_fresh_provider(
    slot: &Rc<RefCell<Option<CssProvider>>>,
    window: Option<&ApplicationWindow>,
) {
    sync_gtk_color_scheme();
    let next = CssProvider::new();
    next.load_from_string(&build_css());
    if let Some(display) = gdk::Display::default() {
        if let Some(prev) = slot.borrow_mut().take() {
            gtk4::style_context_remove_provider_for_display(&display, &prev);
        }
        gtk4::style_context_add_provider_for_display(
            &display,
            &next,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        *slot.borrow_mut() = Some(next);
    }
    if let Some(win) = window {
        win.queue_draw();
    }
}

/// Zero-polling directory inotify watcher: watches `~/.config/gtk-4.0` and `~/.cache`
/// (2 FDs total) so atomic renames, newly created external theme overrides, deletions,
/// and `matugen` writes all trigger a clean trailing-edge CssProvider swap.
#[derive(Clone)]
struct AudioLayoutRefs {
    shell: GtkBox,
    header: GtkBox,
    notebook: Notebook,
    output_scroll: ScrolledWindow,
    mixer_body: GtkBox,
    channels_col: GtkBox,
    apps_col: GtkBox,
    channels_box: GtkBox,
    create_row: GtkBox,
    broadcast_bar: GtkBox,
    ch_title: Label,
    app_title: Label,
    sink_caption: Label,
    scene_caption: Label,
    save_btn: Button,
}

fn apply_audio_layout_chrome(refs: &AudioLayoutRefs) {
    let lay = soberano_theme_style::read_tool_layout("audio");
    for cls in [
        "audio-console",
        "audio-split",
        "audio-compact",
        "audio-rack",
        "audio-streamer",
        "audio-grid",
        "audio-minimal",
        "audio-sidebar",
        "audio-patchbay",
    ] {
        refs.shell.remove_css_class(cls);
    }

    // Reset baseline orientation, spacing, visibility & captions
    refs.shell.set_orientation(Orientation::Vertical);
    refs.header.set_orientation(Orientation::Horizontal);
    refs.notebook.set_show_tabs(true);
    refs.output_scroll
        .set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    refs.create_row.set_visible(true);
    refs.broadcast_bar.set_visible(false);
    refs.sink_caption.set_visible(true);
    refs.scene_caption.set_visible(true);
    refs.save_btn.set_visible(true);
    refs.apps_col.set_visible(true);
    refs.mixer_body.set_margin_start(2);
    refs.mixer_body.set_margin_end(2);
    refs.channels_col.set_size_request(-1, -1);
    refs.ch_title.set_text("CANAIS");
    refs.app_title.set_text("APLICATIVOS");
    refs.mixer_body
        .reorder_child_after(&refs.broadcast_bar, None::<&gtk4::Widget>);
    refs.mixer_body
        .reorder_child_after(&refs.channels_col, Some(&refs.broadcast_bar));
    refs.mixer_body
        .reorder_child_after(&refs.apps_col, Some(&refs.channels_col));

    match lay.as_str() {
        "console" => {
            refs.shell.add_css_class("audio-console");
            refs.output_scroll
                .set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Horizontal);
            refs.channels_box.set_spacing(10);
            refs.ch_title.set_text("MESA DE MIXAGEM · CANAIS VERTICAIS");
        }
        "split" => {
            refs.shell.add_css_class("audio-split");
            refs.mixer_body.set_orientation(Orientation::Horizontal);
            refs.mixer_body.set_homogeneous(true);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(8);
            refs.ch_title.set_text("DECK ESQUERDO · CANAIS");
            refs.app_title.set_text("DECK DIREITO · APLICATIVOS");
        }
        "compact" => {
            refs.shell.add_css_class("audio-compact");
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(3);
        }
        "rack" => {
            refs.shell.add_css_class("audio-rack");
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(7);
            refs.ch_title.set_text("RACK 19\" · MÓDULOS DE SAÍDA");
            refs.app_title.set_text("ENTRADAS DE APLICATIVOS");
        }
        "streamer" => {
            refs.shell.add_css_class("audio-streamer");
            refs.broadcast_bar.set_visible(true);
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.mixer_body
                .reorder_child_after(&refs.apps_col, Some(&refs.broadcast_bar));
            refs.mixer_body
                .reorder_child_after(&refs.channels_col, Some(&refs.apps_col));
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(8);
            refs.app_title.set_text("PALCO AO VIVO · APLICATIVOS");
            refs.ch_title.set_text("MIX DE TRANSMISSÃO · CANAIS");
        }
        "grid" => {
            refs.shell.add_css_class("audio-grid");
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(10);
            refs.ch_title.set_text("GRADE DE CANAIS · MONITORAMENTO");
        }
        "minimal" => {
            refs.shell.add_css_class("audio-minimal");
            refs.notebook.set_show_tabs(false);
            refs.create_row.set_visible(false);
            refs.sink_caption.set_visible(false);
            refs.scene_caption.set_visible(false);
            refs.save_btn.set_visible(false);
            refs.mixer_body.set_margin_start(64);
            refs.mixer_body.set_margin_end(64);
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(8);
        }
        "sidebar" => {
            refs.shell.add_css_class("audio-sidebar");
            refs.shell.set_orientation(Orientation::Horizontal);
            refs.header.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(6);
        }
        "patchbay" => {
            refs.shell.add_css_class("audio-patchbay");
            refs.mixer_body.set_orientation(Orientation::Horizontal);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_col.set_size_request(410, -1);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(6);
            refs.ch_title.set_text("BUSES // SAÍDAS VIRTUAIS →");
            refs.app_title.set_text("→ FLUXOS // ENTRADAS DE APPS");
        }
        _ => {
            refs.mixer_body.set_orientation(Orientation::Vertical);
            refs.mixer_body.set_homogeneous(false);
            refs.channels_box.set_orientation(Orientation::Vertical);
            refs.channels_box.set_spacing(6);
        }
    }
}

fn watch_theme_changes(
    provider_slot: Rc<RefCell<Option<CssProvider>>>,
    window: ApplicationWindow,
    on_reload: Rc<dyn Fn()>,
) -> Vec<gio::FileMonitor> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = PathBuf::from(
        std::env::var("XDG_CACHE_HOME").unwrap_or_else(|_| format!("{home}/.cache")),
    );
    let gtk4_dir = PathBuf::from(
        std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config")),
    )
    .join("gtk-4.0");
    let colors_path = gtk4_dir.join("colors.css");

    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let schedule_reload = {
        let pending = Rc::clone(&pending);
        let slot = Rc::clone(&provider_slot);
        let win = window.clone();
        let colors_path = colors_path.clone();
        let on_reload = Rc::clone(&on_reload);
        Rc::new(move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_inner = Rc::clone(&pending);
            let slot_inner = Rc::clone(&slot);
            let win_inner = win.clone();
            let colors_inner = colors_path.clone();
            let on_reload_inner = Rc::clone(&on_reload);
            let id = glib::timeout_add_local_once(Duration::from_millis(150), move || {
                *pending_inner.borrow_mut() = None;
                // If matugen momentarily truncated colors.css, wait one extra beat.
                let empty_colors = std::fs::metadata(&colors_inner)
                    .map(|m| m.len() == 0)
                    .unwrap_or(false);
                if empty_colors {
                    let slot_retry = Rc::clone(&slot_inner);
                    let win_retry = win_inner.clone();
                    let on_reload_retry = Rc::clone(&on_reload_inner);
                    glib::timeout_add_local_once(Duration::from_millis(200), move || {
                        install_fresh_provider(&slot_retry, Some(&win_retry));
                        on_reload_retry();
                    });
                    return;
                }
                install_fresh_provider(&slot_inner, Some(&win_inner));
                on_reload_inner();
            });
            *pending.borrow_mut() = Some(id);
        })
    };

    let mut monitors = Vec::new();
    let watched_dirs: [(PathBuf, &[&str]); 2] = [
        (gtk4_dir, &["colors.css", "settings.ini"]),
        (
            cache_dir,
            &[
                soberano_theme_style::ACTIVE_THEME_FILE,
                soberano_theme_style::ACTIVE_EXT_SLUG_FILE,
                soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE,
                soberano_theme_style::MATUGEN_LIGHT_FILE,
                soberano_theme_style::APP_THEMES_FILE,
            ],
        ),
    ];

    for (dir, names) in watched_dirs {
        let dir_file = gio::File::for_path(&dir);
        if let Ok(mon) =
            dir_file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        {
            let trigger = Rc::clone(&schedule_reload);
            let allow: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
            mon.connect_changed(move |_, file, other, _| {
                let matches = |f: &gio::File| {
                    f.basename()
                        .and_then(|b| b.to_str().map(|s| allow.iter().any(|a| a == s)))
                        .unwrap_or(false)
                };
                if matches(file) || other.is_some_and(matches) {
                    trigger();
                }
            });
            monitors.push(mon);
        }
    }
    monitors
}

/// Commands handled sequentially by the single persistent RPC worker thread.
enum RpcCmd {
    Refresh,
    Action { method: &'static str, params: Value },
}

/// Queue an action RPC; the worker runs it and then fetches a fresh snapshot.
fn send_rpc(rpc_tx: &tokio::sync::mpsc::UnboundedSender<RpcCmd>, method: &'static str, params: Value) {
    let _ = rpc_tx.send(RpcCmd::Action { method, params });
}

fn spawn_rpc_worker(
    socket: PathBuf,
    ui_tx: UiSender<UiMsg>,
    mut cmd_rx: tokio::sync::mpsc::UnboundedReceiver<RpcCmd>,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = ui_tx.send_blocking(UiMsg::Offline(format!("runtime: {e}")));
                return;
            }
        };
        rt.block_on(async move {
            // One RPC (`snapshot.get`) replaces the old four sequential calls
            // (status/devices/streams/scene.list) so the GUI refreshes in one round-trip.
            async fn fetch_snapshot(socket: &Path, ui_tx: &UiSender<UiMsg>) {
                match ipc::rpc_call(socket, "snapshot.get", json!({})).await {
                    Ok(v) => {
                        let status = v.get("status").cloned().unwrap_or(Value::Null);
                        let devices = v.get("devices").cloned().unwrap_or(Value::Null);
                        let streams = v.get("streams").cloned().unwrap_or(Value::Null);
                        let scenes = v.get("scenes").cloned().unwrap_or(Value::Null);
                        let _ = ui_tx.send_blocking(UiMsg::Data(status, devices, streams, scenes));
                    }
                    Err(e) => {
                        let _ = ui_tx.send_blocking(UiMsg::Offline(e));
                    }
                }
            }
            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    RpcCmd::Refresh => fetch_snapshot(&socket, &ui_tx).await,
                    RpcCmd::Action { method, params } => {
                        match ipc::rpc_call(&socket, method, params).await {
                            Ok(res) => {
                                if method == "app.assign"
                                    && res.get("channel_routed").and_then(|v| v.as_bool()) == Some(false)
                                {
                                    let _ = ui_tx.send_blocking(UiMsg::ActionNotice(
                                        "Regra salva — canal sem saída física ativa (áudio permanece no dispositivo físico)."
                                            .to_string(),
                                    ));
                                }
                            }
                            Err(e) => {
                                eprintln!("{method}: {e}");
                                let _ = ui_tx.send_blocking(UiMsg::ActionError(format!(
                                    "{method}: {e}"
                                )));
                            }
                        }
                        fetch_snapshot(&socket, &ui_tx).await;
                    }
                }
            }
        });
    });
}

fn schedule_refresh(weak: &Weak<RefCell<GuiState>>) {
    let Some(st) = weak.upgrade() else {
        return;
    };
    {
        let st = st.borrow();
        if st.refresh_in_flight.get() {
            // A refresh is already running: remember to run one more when it lands so the
            // GUI converges on the latest state without piling up concurrent RPC batches.
            st.refresh_again.set(true);
            return;
        }
        if st.refresh_scheduled.get() {
            return;
        }
        st.refresh_scheduled.set(true);
    }
    let rpc_tx = st.borrow().rpc_tx.clone();
    let weak2 = weak.clone();
    glib::timeout_add_local_once(Duration::from_millis(80), move || {
        if let Some(st) = weak2.upgrade() {
            let s = st.borrow_mut();
            s.refresh_scheduled.set(false);
            if s.refresh_in_flight.get() {
                s.refresh_again.set(true);
                return;
            }
            s.refresh_in_flight.set(true);
        }
        let _ = rpc_tx.send(RpcCmd::Refresh);
    });
}

/// Called once a `UiMsg::Data`/`UiMsg::Offline` batch has been applied: release the
/// in-flight gate and run a trailing refresh if something changed meanwhile.
fn finish_refresh(weak: &Weak<RefCell<GuiState>>) {
    let Some(st) = weak.upgrade() else {
        return;
    };
    let again = {
        let s = st.borrow_mut();
        s.refresh_in_flight.set(false);
        s.refresh_again.replace(false)
    };
    if again {
        schedule_refresh(weak);
    }
}

/// Wires a fader to a daemon volume RPC with coalescing: high-frequency drag events are
/// collapsed into one RPC every ~60 ms carrying the latest value. Sending an RPC per
/// pointer event flooded the single-actor daemon and made the thumb jump back to stale
/// snapshots (the "sticky" drag).
struct VolumeRpc {
    rpc_tx: tokio::sync::mpsc::UnboundedSender<RpcCmd>,
    method: &'static str,
    target_key: &'static str,
    target_val: Value,
}

fn connect_volume_slider(
    scale: &Scale,
    value_label: &Label,
    meter: Option<&ProgressBar>,
    updating: &Rc<Cell<bool>>,
    pending: &PendingVolume,
    rpc: VolumeRpc,
) {
    let updating = updating.clone();
    let pending = pending.clone();
    let value_label = value_label.clone();
    let meter = meter.cloned();
    let scheduled = Rc::new(Cell::new(false));
    let last_sent: Rc<Cell<Option<f32>>> = Rc::new(Cell::new(None));
    scale.connect_value_changed(move |s| {
        if updating.get() {
            return;
        }
        let pct = s.value();
        value_label.set_text(&format!("{pct:.0}%"));
        if let Some(ref m) = meter {
            m.set_fraction((pct / 150.0).clamp(0.0, 1.0));
        }
        pending.set(Some((pct as f32, Instant::now())));
        if scheduled.replace(true) {
            return;
        }
        let pending = pending.clone();
        let scheduled = scheduled.clone();
        let last_sent = last_sent.clone();
        let rpc_tx = rpc.rpc_tx.clone();
        let method = rpc.method;
        let target_key = rpc.target_key;
        let target_val = rpc.target_val.clone();
        glib::timeout_add_local_once(Duration::from_millis(60), move || {
            scheduled.set(false);
            let Some((pct, _)) = pending.get() else {
                return;
            };
            if last_sent.get() == Some(pct) {
                return;
            }
            last_sent.set(Some(pct));
            let vol = (pct / 100.0).clamp(0.0, 1.5);
            let mut params = json!({ "volume": vol });
            if let Some(obj) = params.as_object_mut() {
                obj.insert(target_key.to_string(), target_val.clone());
            }
            send_rpc(&rpc_tx, method, params);
        });
    });
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn sig_of(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// Signature of the device data the GUI actually renders (sink selector labels).
/// Deliberately excludes volume/mute/state: those change on every fader step and a full
/// JSON signature would force `rebuild_channels` mid-drag, destroying the GtkScale and
/// cancelling the drag (the "sticky" Principal fader).
fn devices_ui_sig(devices: &Value) -> String {
    let mut items: Vec<String> = Vec::new();
    if let Some(arr) = devices.get("devices").and_then(|d| d.as_array()) {
        for d in arr {
            if d.get("kind").and_then(|v| v.as_str()) != Some("sink") {
                continue;
            }
            items.push(format!(
                "{}|{}",
                d.get("node_name").and_then(|v| v.as_str()).unwrap_or(""),
                d.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
    }
    items.join(";")
}

/// Human-friendly sink label derived from the node description instead of the raw
/// `alsa_output.*` node name. Falls back to the node name when the description is empty.
fn friendly_sink_label(name: &str, desc: &str) -> String {
    let n_low = name.to_ascii_lowercase();
    let d_low = desc.to_ascii_lowercase();
    if d_low.contains("hdmi") || n_low.contains("hdmi") {
        let monitor = desc
            .rfind('[')
            .and_then(|i| desc[i + 1..].find(']').map(|j| desc[i + 1..i + 1 + j].trim()))
            .filter(|s| !s.is_empty());
        let chip = desc
            .split_whitespace()
            .next()
            .filter(|w| {
                w.chars().any(|c| c.is_ascii_digit())
                    && w.chars().any(|c| c.is_ascii_uppercase())
            })
            .filter(|w| !w.eq_ignore_ascii_case("hdmi"));
        return match (monitor, chip) {
            (Some(m), Some(c)) => format!("HDMI · {m} ({c})"),
            (Some(m), None) => format!("HDMI · {m}"),
            (None, Some(c)) => format!("HDMI · {c}"),
            (None, None) => "HDMI".to_string(),
        };
    }
    let mut clean = desc.trim();
    for marker in [
        " Estéreo",
        " Stereo",
        " 7.1",
        " Surround",
        " Digital",
        " Analógico",
        " Analog",
    ] {
        if let Some(pos) = clean.find(marker) {
            clean = &clean[..pos];
        }
    }
    let mut label = clean.trim().to_string();
    if label.is_empty() {
        label = name.to_string();
    }
    if n_low.contains("usb-") && !label.to_ascii_lowercase().contains("usb") {
        label.push_str(" · USB");
    } else if n_low.contains("bluez") && !label.to_ascii_lowercase().contains("bluetooth") {
        label.push_str(" · Bluetooth");
    }
    label
}

fn sink_label_for(sinks: &[(String, String)], node_name: &str) -> String {
    sinks
        .iter()
        .find(|(n, _)| n == node_name)
        .map(|(n, d)| friendly_sink_label(n, d))
        .unwrap_or_else(|| node_name.to_string())
}

/// ASCII slug for channel/scene ids, derived from a display name (accents folded).
fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        let mapped = match ch {
            'a'..='z' | '0'..='9' => Some(ch),
            'A'..='Z' => Some(ch.to_ascii_lowercase()),
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => Some('u'),
            'ç' | 'Ç' => Some('c'),
            'ñ' | 'Ñ' => Some('n'),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                last_dash = false;
            }
            None if !out.is_empty() && !last_dash => {
                out.push('-');
                last_dash = true;
            }
            None => {}
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 32 {
        out.truncate(32);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if out.is_empty() {
        "canal".to_string()
    } else {
        out
    }
}

fn unique_slug(base: &str, existing: &[String]) -> String {
    if !existing.iter().any(|id| id == base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base}-{n}");
        if !existing.iter().any(|id| id == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn plural_count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn dropdown_from_labels(labels: &[String], selected: Option<u32>) -> DropDown {
    let refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
    let dd = DropDown::from_strings(&refs);
    if let Some(idx) = selected {
        dd.set_selected(idx);
    }
    dd
}

fn rebuild_header(
    st: &mut GuiState,
    sinks: &[(String, String)],
    scenes: &[(String, String)],
    active_scene: &str,
    default_sink: Option<&str>,
) {
    let updating = st.updating.clone();
    let rpc_tx = st.rpc_tx.clone();

    // Default sink dropdown
    let mut sink_labels: Vec<String> = Vec::new();
    let mut sink_names: Vec<String> = Vec::new();
    for (name, desc) in sinks {
        sink_names.push(name.clone());
        sink_labels.push(friendly_sink_label(name, desc));
    }
    if sink_labels.is_empty() {
        sink_labels.push("(nenhuma saída)".to_string());
    }
    let selected_sink = default_sink
        .and_then(|n| sink_names.iter().position(|x| x == n))
        .map(|i| i as u32);
    let dd_sink = dropdown_from_labels(&sink_labels, selected_sink);
    dd_sink.set_tooltip_text(Some("Saída padrão do sistema"));
    {
        let updating = updating.clone();
        let rpc_tx = rpc_tx.clone();
        let names = sink_names.clone();
        dd_sink.connect_selected_notify(move |dd| {
            if updating.get() {
                return;
            }
            if let Some(name) = names.get(dd.selected() as usize) {
                send_rpc(
                    &rpc_tx,
                    "default.set",
                    json!({ "kind": "sink", "name": name }),
                );
            }
        });
    }
    st.default_sink_box.remove(&st.default_sink_dd);
    st.default_sink_box.append(&dd_sink);
    st.default_sink_dd = dd_sink;

    // Scene dropdown
    let mut scene_labels: Vec<String> = Vec::new();
    let mut scene_ids: Vec<String> = Vec::new();
    for (id, name) in scenes {
        scene_ids.push(id.clone());
        scene_labels.push(if name.trim().is_empty() {
            id.clone()
        } else {
            name.clone()
        });
    }
    if scene_labels.is_empty() {
        scene_labels.push("(nenhuma cena)".to_string());
    }
    let selected_scene = scene_ids
        .iter()
        .position(|x| x == active_scene)
        .map(|i| i as u32);
    let dd_scene = dropdown_from_labels(&scene_labels, selected_scene);
    dd_scene.set_tooltip_text(Some("Cena ativa"));
    {
        let updating = updating.clone();
        let rpc_tx = rpc_tx.clone();
        let ids = scene_ids.clone();
        dd_scene.connect_selected_notify(move |dd| {
            if updating.get() {
                return;
            }
            if let Some(id) = ids.get(dd.selected() as usize) {
                send_rpc(&rpc_tx, "scene.load", json!({ "id": id }));
            }
        });
    }
    st.scene_box.remove(&st.scene_dd);
    st.scene_box.append(&dd_scene);
    st.scene_dd = dd_scene;
}

fn rebuild_channels(
    st: &mut GuiState,
    channels: &Value,
    sinks: &[(String, String)],
) {
    let updating = st.updating.clone();
    let rpc_tx = st.rpc_tx.clone();
    clear_box(&st.channels_box);
    st.channel_rows.clear();

    let mut target_names: Vec<String> = vec!["auto".to_string()];
    let mut target_labels: Vec<String> = vec!["Automático".to_string()];
    for (name, desc) in sinks {
        target_names.push(name.clone());
        target_labels.push(friendly_sink_label(name, desc));
    }

    let list = channels.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        let empty = Label::new(Some(
            "Nenhum canal virtual nesta cena. Crie um abaixo para separar o áudio por aplicativo.",
        ));
        empty.set_xalign(0.0);
        empty.add_css_class("audio-meta");
        st.channels_box.append(&empty);
        return;
    }

    let audio_layout = soberano_theme_style::read_tool_layout("audio");
    let is_console = audio_layout == "console";
    let is_rack = audio_layout == "rack";
    let is_grid = audio_layout == "grid";
    let is_compact = audio_layout == "compact";
    let is_patchbay = audio_layout == "patchbay";
    let is_minimal = audio_layout == "minimal";
    let mut grid_row: Option<GtkBox> = None;

    for (idx, c) in list.iter().enumerate() {
        let id = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let display_name = if name.trim().is_empty() {
            id.clone()
        } else {
            name.clone()
        };
        let target = c.get("target").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
        let resolved = c.get("resolved_target").and_then(|v| v.as_str());
        let routed = c.get("routed").and_then(|v| v.as_bool()).unwrap_or(false);
        let failed = c.get("failed").and_then(|v| v.as_bool()).unwrap_or(false);
        let volume_pct = c.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = c.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        let node_id = c.get("node_id").and_then(|v| v.as_u64());

        let card = GtkBox::new(Orientation::Vertical, if is_compact { 2 } else { 6 });
        card.add_css_class("audio-card");
        if is_console {
            card.add_css_class("audio-console-strip");
        } else if is_rack {
            card.add_css_class("audio-rack-unit");
        } else if is_grid {
            card.add_css_class("audio-grid-card");
            card.set_hexpand(true);
        } else if is_patchbay {
            card.add_css_class("audio-patch-node");
        }
        card.set_tooltip_text(Some(&format!(
            "ID: {id}\nNó: {}\nDestino: {target}\nResolvido: {}",
            node_id.map(|n| n.to_string()).unwrap_or_else(|| "—".to_string()),
            resolved.unwrap_or("—"),
        )));

        let top = GtkBox::new(Orientation::Horizontal, 8);
        if is_console {
            let ch_tag = Label::new(Some(&format!("CH {:02}", idx + 1)));
            ch_tag.add_css_class("audio-rack-tag");
            top.append(&ch_tag);
        } else if is_rack {
            let rack_tag = Label::new(Some(&format!("{}U · CH-{:02}", idx + 1, idx + 1)));
            rack_tag.add_css_class("audio-rack-tag");
            top.append(&rack_tag);
        } else if is_patchbay {
            let port_tag = Label::new(Some(&format!("BUS {:02} → OUT", idx + 1)));
            port_tag.add_css_class("audio-patch-port");
            top.append(&port_tag);
        }

        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_hexpand(true);
        let title = Label::new(Some(&display_name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.set_max_width_chars(if is_console { 12 } else if is_compact { 16 } else { 28 });
        let resolved_label = resolved.map(|r| sink_label_for(sinks, r));
        let (meta_text, meta_warn) = if failed {
            (
                "Canal virtual · Erro no PipeWire (recuperando — fallback físico)".to_string(),
                true,
            )
        } else {
            match (&resolved_label, routed) {
                (Some(label), true) => (format!("Canal virtual · Saída: {label}"), false),
                (Some(label), false) => (format!("Canal virtual · Sem rota para {label}"), true),
                (None, _) => ("Canal virtual · Sem saída disponível".to_string(), true),
            }
        };
        let meta = Label::new(Some(&meta_text));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        if meta_warn {
            meta.add_css_class("audio-warn");
        }
        meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        meta.set_max_width_chars(if is_console { 16 } else { 40 });
        info.append(&title);
        if !is_console && !is_compact && !is_minimal && !is_grid {
            info.append(&meta);
        }
        top.append(&info);

        let mut row_target_names = target_names.clone();
        let mut row_target_labels = target_labels.clone();
        let target_idx = if target == "auto" {
            0
        } else if let Some(pos) = row_target_names.iter().position(|n| n == &target) {
            pos
        } else if let Some(pos) = resolved
            .and_then(|r| row_target_names.iter().position(|n| n == r))
        {
            // Pinned USB sink renumbered (e.g. `.99` -> base) and resolved cleanly to live sink.
            pos
        } else {
            // Explicitly pinned sink currently disconnected: show it honestly instead of "Automático".
            row_target_names.push(target.clone());
            row_target_labels.push(format!("Indisponível · {}", friendly_sink_label(&target, "")));
            row_target_names.len() - 1
        } as u32;
        let target_dd = dropdown_from_labels(&row_target_labels, Some(target_idx));
        target_dd.set_tooltip_text(Some("Saída do canal (Automático segue a saída padrão)"));
        {
            let updating = updating.clone();
            let rpc_tx = rpc_tx.clone();
            let id = id.clone();
            let names = row_target_names;
            target_dd.connect_selected_notify(move |dd| {
                if updating.get() {
                    return;
                }
                if let Some(target) = names.get(dd.selected() as usize) {
                    send_rpc(
                        &rpc_tx,
                        "channel.set_target",
                        json!({ "id": id, "target": target }),
                    );
                }
            });
        }
        if !is_console && !is_compact && !is_grid && !is_minimal {
            top.append(&target_dd);
        }

        let remove_btn = Button::with_label("×");
        remove_btn.add_css_class("audio-btn");
        remove_btn.set_tooltip_text(Some("Remover canal"));
        {
            let rpc_tx = rpc_tx.clone();
            let id = id.clone();
            remove_btn.connect_clicked(move |_| {
                send_rpc(&rpc_tx, "channel.remove", json!({ "id": id }));
            });
        }
        if !is_compact && !is_minimal {
            top.append(&remove_btn);
        }

        let scale = if is_console {
            let s = Scale::with_range(Orientation::Vertical, 0.0, 150.0, 1.0);
            s.set_inverted(true);
            s.set_size_request(40, 192);
            s.set_halign(gtk4::Align::Center);
            s.set_vexpand(true);
            s
        } else {
            let s = Scale::with_range(Orientation::Horizontal, 0.0, 150.0, 1.0);
            s.set_hexpand(true);
            s.set_size_request(130, -1);
            s
        };
        scale.set_draw_value(false);
        scale.set_value(volume_pct);
        scale.set_tooltip_text(Some("Volume do canal (0–150%)"));

        let meter = if is_console || is_rack {
            let pb = ProgressBar::new();
            pb.add_css_class("audio-meter");
            pb.set_fraction((volume_pct / 150.0).clamp(0.0, 1.0));
            pb.set_hexpand(true);
            Some(pb)
        } else {
            None
        };

        let value_label = Label::new(Some(&format!("{volume_pct:.0}%")));
        value_label.add_css_class("audio-value");
        if is_console {
            value_label.add_css_class("audio-console-val");
        } else if is_grid {
            value_label.add_css_class("audio-grid-hero");
        }
        value_label.set_width_chars(5);
        let pending: PendingVolume = Rc::new(Cell::new(None));
        connect_volume_slider(
            &scale,
            &value_label,
            meter.as_ref(),
            &updating,
            &pending,
            VolumeRpc {
                rpc_tx: rpc_tx.clone(),
                method: "channel.set_volume",
                target_key: "id",
                target_val: Value::String(id.clone()),
            },
        );

        let mute_btn = ToggleButton::with_label("Mudo");
        mute_btn.add_css_class("audio-btn");
        mute_btn.set_active(mute);
        mute_btn.set_tooltip_text(Some("Silenciar canal"));
        {
            let updating = updating.clone();
            let rpc_tx = rpc_tx.clone();
            let id = id.clone();
            mute_btn.connect_toggled(move |b| {
                if updating.get() {
                    return;
                }
                send_rpc(
                    &rpc_tx,
                    "channel.set_mute",
                    json!({ "id": id, "mute": b.is_active() }),
                );
            });
        }

        if is_compact {
            let inline = GtkBox::new(Orientation::Horizontal, 8);
            info.set_hexpand(false);
            info.set_size_request(124, -1);
            inline.append(&info);
            inline.append(&scale);
            inline.append(&value_label);
            inline.append(&target_dd);
            inline.append(&mute_btn);
            inline.append(&remove_btn);
            card.append(&inline);
        } else if is_console {
            card.append(&top);
            if let Some(ref pb) = meter {
                card.append(pb);
            }
            card.append(&scale);
            value_label.set_halign(gtk4::Align::Center);
            card.append(&value_label);
            card.append(&target_dd);
            card.append(&mute_btn);
        } else if is_rack {
            card.append(&top);
            if let Some(ref pb) = meter {
                card.append(pb);
            }
            let rack_bar = GtkBox::new(Orientation::Horizontal, 10);
            rack_bar.append(&scale);
            rack_bar.append(&value_label);
            rack_bar.append(&mute_btn);
            card.append(&rack_bar);
        } else if is_grid {
            card.append(&top);
            let hero_row = GtkBox::new(Orientation::Horizontal, 10);
            value_label.set_xalign(0.0);
            value_label.set_hexpand(true);
            hero_row.append(&value_label);
            hero_row.append(&target_dd);
            card.append(&hero_row);
            card.append(&scale);
            mute_btn.set_hexpand(true);
            card.append(&mute_btn);
        } else {
            card.append(&top);
            let bottom = GtkBox::new(Orientation::Horizontal, 8);
            bottom.append(&scale);
            bottom.append(&value_label);
            bottom.append(&mute_btn);
            card.append(&bottom);
        }

        if is_grid {
            if idx % 2 == 0 {
                let row = GtkBox::new(Orientation::Horizontal, 10);
                row.set_homogeneous(true);
                row.append(&card);
                st.channels_box.append(&row);
                grid_row = Some(row);
            } else if let Some(ref row) = grid_row {
                row.append(&card);
            } else {
                st.channels_box.append(&card);
            }
        } else {
            st.channels_box.append(&card);
        }
        st.channel_rows.push(ChannelRow {
            id,
            scale,
            value_label,
            mute: mute_btn,
            meter,
            pending,
        });
    }
}

fn rebuild_apps(st: &mut GuiState, streams: &Value, channels: &[(String, String)]) {
    let updating = st.updating.clone();
    let rpc_tx = st.rpc_tx.clone();
    clear_box(&st.apps_box);
    st.app_rows.clear();

    let list: Vec<Value> = streams
        .get("streams")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    let audio_layout = soberano_theme_style::read_tool_layout("audio");
    if list.is_empty() {
        if audio_layout == "patchbay" {
            let bay = GtkBox::new(Orientation::Vertical, 6);
            bay.add_css_class("audio-patch-empty");
            let port = Label::new(Some("→ PORTA DE ENTRADA · STANDBY"));
            port.set_xalign(0.0);
            port.add_css_class("audio-patch-port");
            port.set_halign(gtk4::Align::Start);
            let hint = Label::new(Some(
                "Nenhum aplicativo reproduzindo ou gravando áudio agora.\nQuando um app iniciar, o bloco de roteamento aparecerá conectado aqui.",
            ));
            hint.set_xalign(0.0);
            hint.set_wrap(true);
            hint.add_css_class("audio-meta");
            bay.append(&port);
            bay.append(&hint);
            st.apps_box.append(&bay);
        } else {
            let empty = Label::new(Some("Nenhum aplicativo reproduzindo ou gravando áudio agora."));
            empty.set_xalign(0.0);
            empty.add_css_class("audio-meta");
            st.apps_box.append(&empty);
        }
        return;
    }

    let mut channel_ids: Vec<String> = vec![String::new()];
    let mut channel_labels: Vec<String> = vec!["Sem canal (saída padrão)".to_string()];
    for (id, name) in channels {
        channel_ids.push(id.clone());
        channel_labels.push(if name.trim().is_empty() {
            id.clone()
        } else {
            name.clone()
        });
    }

    for a in &list {
        let stream_id = a.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let app_name = a
            .get("app_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                a.get("media_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                a.get("binary")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("Aplicativo sem nome");
        let binary = a
            .get("binary")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("—");
        let is_input = a.get("is_input").and_then(|v| v.as_bool()).unwrap_or(false);
        let current_channel = a.get("channel").and_then(|v| v.as_str());
        let volume_pct = a.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = a.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);

        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("audio-card");
        card.set_tooltip_text(Some(&format!(
            "Fluxo {stream_id} · binário: {binary}"
        )));

        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_size_request(210, -1);
        let title = Label::new(Some(app_name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.set_max_width_chars(28);
        let meta = Label::new(Some(if is_input {
            "Captura de áudio"
        } else {
            "Reprodução de áudio"
        }));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        meta.set_max_width_chars(34);
        info.append(&title);
        info.append(&meta);
        card.append(&info);

        let scale = Scale::with_range(Orientation::Horizontal, 0.0, 150.0, 1.0);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_size_request(140, -1);
        scale.set_value(volume_pct);
        scale.set_tooltip_text(Some("Volume do aplicativo"));
        let value_label = Label::new(Some(&format!("{volume_pct:.0}%")));
        value_label.add_css_class("audio-value");
        value_label.set_width_chars(5);
        let pending: PendingVolume = Rc::new(Cell::new(None));
        connect_volume_slider(
            &scale,
            &value_label,
            None,
            &updating,
            &pending,
            VolumeRpc {
                rpc_tx: rpc_tx.clone(),
                method: "app.set_volume",
                target_key: "stream_id",
                target_val: Value::from(stream_id),
            },
        );
        card.append(&scale);
        card.append(&value_label);

        let mute_btn = ToggleButton::with_label("Mudo");
        mute_btn.add_css_class("audio-btn");
        mute_btn.set_active(mute);
        mute_btn.set_tooltip_text(Some("Silenciar aplicativo"));
        {
            let updating = updating.clone();
            let rpc_tx = rpc_tx.clone();
            mute_btn.connect_toggled(move |b| {
                if updating.get() {
                    return;
                }
                send_rpc(
                    &rpc_tx,
                    "app.set_mute",
                    json!({ "stream_id": stream_id, "mute": b.is_active() }),
                );
            });
        }
        card.append(&mute_btn);

        if !is_input {
            let selected = current_channel
                .and_then(|c| channel_ids.iter().position(|id| id == c))
                .unwrap_or(0) as u32;
            let dd = dropdown_from_labels(&channel_labels, Some(selected));
            dd.set_tooltip_text(Some("Canal do aplicativo"));
            {
                let updating = updating.clone();
                let rpc_tx = rpc_tx.clone();
                let ids = channel_ids.clone();
                dd.connect_selected_notify(move |dd| {
                    if updating.get() {
                        return;
                    }
                    let Some(channel_id) = ids.get(dd.selected() as usize).cloned() else {
                        return;
                    };
                    if channel_id.is_empty() {
                        send_rpc(&rpc_tx, "app.unassign", json!({ "stream_id": stream_id }));
                    } else {
                        send_rpc(
                            &rpc_tx,
                            "app.assign",
                            json!({ "stream_id": stream_id, "channel": channel_id }),
                        );
                    }
                });
            }
            card.append(&dd);
        }

        st.apps_box.append(&card);
        st.app_rows.push(AppRow {
            id: stream_id,
            scale,
            value_label,
            mute: mute_btn,
            pending,
        });
    }
}

fn rebuild_scenes(st: &mut GuiState, scenes: &Value) {
    let rpc_tx = st.rpc_tx.clone();
    clear_box(&st.scenes_box);
    let list = scenes
        .get("scenes")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    let all_ids: Vec<String> = list
        .iter()
        .filter_map(|s| s.get("id").and_then(|v| v.as_str()).map(|x| x.to_string()))
        .collect();

    if list.is_empty() {
        let empty = Label::new(Some("Nenhuma cena salva."));
        empty.set_xalign(0.0);
        empty.add_css_class("audio-meta");
        st.scenes_box.append(&empty);
        return;
    }

    for s in &list {
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let display_name = if name.trim().is_empty() {
            id.clone()
        } else {
            name.clone()
        };
        let active = s.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
        let channels = s.get("channels").and_then(|v| v.as_u64()).unwrap_or(0);
        let apps = s.get("apps").and_then(|v| v.as_u64()).unwrap_or(0);
        let mode = s
            .get("default_sink_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("hardware");
        let mode_label = if mode == "channel" {
            "Saída padrão: canal virtual"
        } else {
            "Saída padrão: dispositivo físico"
        };

        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("audio-card");
        if active {
            card.add_css_class("audio-card-active");
        }
        card.set_tooltip_text(Some(&format!("ID: {id}")));
        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_hexpand(true);
        let title = Label::new(Some(&display_name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        let meta = Label::new(Some(&format!(
            "{} · {} · {mode_label}",
            plural_count(channels, "canal", "canais"),
            plural_count(apps, "regra", "regras"),
        )));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        info.append(&title);
        info.append(&meta);
        card.append(&info);

        if active {
            let badge = Label::new(Some("ATIVA"));
            badge.add_css_class("audio-badge");
            card.append(&badge);
        }

        if !active {
            let load_btn = Button::with_label("Carregar");
            load_btn.add_css_class("audio-btn");
            load_btn.add_css_class("audio-btn-primary");
            {
                let rpc_tx = rpc_tx.clone();
                let id = id.clone();
                load_btn.connect_clicked(move |_| {
                    send_rpc(&rpc_tx, "scene.load", json!({ "id": id }));
                });
            }
            card.append(&load_btn);
        }

        let dup_btn = Button::with_label("Duplicar");
        dup_btn.add_css_class("audio-btn");
        {
            let rpc_tx = rpc_tx.clone();
            let id = id.clone();
            let display_name = display_name.clone();
            let all_ids = all_ids.clone();
            dup_btn.connect_clicked(move |_| {
                let new_id = unique_slug(&format!("{id}-copy"), &all_ids);
                let new_name = format!("{display_name} (cópia)");
                send_rpc(
                    &rpc_tx,
                    "scene.duplicate",
                    json!({ "id": id, "new_id": new_id, "name": new_name }),
                );
            });
        }
        card.append(&dup_btn);

        if !active {
            let del_btn = Button::with_label("Remover");
            del_btn.add_css_class("audio-btn");
            {
                let rpc_tx = rpc_tx.clone();
                let id = id.clone();
                del_btn.connect_clicked(move |_| {
                    send_rpc(&rpc_tx, "scene.delete", json!({ "id": id }));
                });
            }
            card.append(&del_btn);
        }

        st.scenes_box.append(&card);
    }
}

/// True while the fader holds an unconfirmed local value: the daemon snapshot is older
/// than the user's drag, so overwriting the scale would yank the thumb backwards. The
/// guard also holds for a short quiet period after the last local change because writing
/// `set_value()` into a GtkScale mid-drag resets its drag baseline and makes the thumb
/// crawl behind the pointer ("sticky" fader).
/// True only while the fader received a local change within the last 350 ms: incoming
/// daemon snapshots must not overwrite the thumb mid-drag (stale echo) nor in the short
/// quiet window right after release. After that the daemon is authoritative again, so an
/// external change (CLI, another client) shows up on the next snapshot instead of being
/// swallowed for 2 s and leaving the label stuck on the dragged value.
fn fader_pending(pending: &PendingVolume, _pct: f64) -> bool {
    if let Some((_, at)) = pending.get() {
        if at.elapsed() < Duration::from_millis(350) {
            return true;
        }
        pending.set(None);
    }
    false
}

fn update_channels_in_place(st: &GuiState, channels: &Value) {
    let list = channels.as_array().cloned().unwrap_or_default();
    st.updating.set(true);
    for c in &list {
        let Some(id) = c.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(row) = st.channel_rows.iter().find(|r| r.id == id) else {
            continue;
        };
        let pct = c.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = c.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        if row.mute.is_active() != mute {
            row.mute.set_active(mute);
        }
        if fader_pending(&row.pending, pct) {
            continue;
        }
        if (row.scale.value() - pct).abs() > 0.05 {
            row.scale.set_value(pct);
        }
        if let Some(ref m) = row.meter {
            m.set_fraction((pct / 150.0).clamp(0.0, 1.0));
        }
        row.value_label.set_text(&format!("{pct:.0}%"));
    }
    st.updating.set(false);
}

fn update_apps_in_place(st: &GuiState, streams: &Value) {
    let list = streams
        .get("streams")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    st.updating.set(true);
    for a in &list {
        let Some(id) = a.get("id").and_then(|v| v.as_u64()).map(|v| v as u32) else {
            continue;
        };
        let Some(row) = st.app_rows.iter().find(|r| r.id == id) else {
            continue;
        };
        let pct = a.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = a.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        if row.mute.is_active() != mute {
            row.mute.set_active(mute);
        }
        if fader_pending(&row.pending, pct) {
            continue;
        }
        if (row.scale.value() - pct).abs() > 0.05 {
            row.scale.set_value(pct);
        }
        row.value_label.set_text(&format!("{pct:.0}%"));
    }
    st.updating.set(false);
}

fn apply_data(state: &Rc<RefCell<GuiState>>, status: Value, devices: Value, streams: Value, scenes: Value) {
    let sinks: Vec<(String, String)> = devices
        .get("devices")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|d| d.get("kind").and_then(|k| k.as_str()) == Some("sink"))
                .filter_map(|d| {
                    Some((
                        d.get("node_name").and_then(|v| v.as_str())?.to_string(),
                        d.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let channels_for_apps: Vec<(String, String)> = status
        .get("channels")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    Some((
                        c.get("id").and_then(|v| v.as_str())?.to_string(),
                        c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let scene_list: Vec<(String, String)> = scenes
        .get("scenes")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    Some((
                        s.get("id").and_then(|v| v.as_str())?.to_string(),
                        s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let active_scene = status.get("active_scene").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let default_sink = status
        .pointer("/default_sink/node_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let pw_version = status
        .get("pipewire_version")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    let scene_name = status.get("scene_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let scene_display = if scene_name.trim().is_empty() {
        active_scene.clone()
    } else {
        scene_name.clone()
    };
    let dirty = status.get("scene_dirty").and_then(|v| v.as_bool()).unwrap_or(false);
    let degraded = status.get("degraded").and_then(|v| v.as_bool()).unwrap_or(false);

    let status_line = format!(
        "PipeWire {pw_version} · Cena: {scene_display}{}{}",
        if dirty { " · Alterações não salvas" } else { "" },
        if degraded { " · Modo degradado (fallback físico)" } else { "" }
    );
    let devices_sig = devices_ui_sig(&devices);
    let header_sig = format!(
        "{}|{}|{}|{}|{}",
        default_sink.clone().unwrap_or_default(),
        devices_sig,
        sig_of(&scenes),
        active_scene,
        status_line
    );
    let channels_sig = {
        let mut items: Vec<String> = Vec::new();
        if let Some(arr) = status.get("channels").and_then(|c| c.as_array()) {
            for c in arr {
                items.push(format!(
                    "{}|{}|{}|{}|{}|{}|{}",
                    c.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("node_id").and_then(|v| v.as_u64()).unwrap_or(0),
                    c.get("target").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("resolved_target").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("routed").and_then(|v| v.as_bool()).unwrap_or(false),
                    c.get("failed").and_then(|v| v.as_bool()).unwrap_or(false),
                ));
            }
        }
        let lay_tag = soberano_theme_style::read_tool_layout("audio");
        format!("{}|{}|{}", lay_tag, devices_sig, items.join(";"))
    };
    let apps_sig = {
        let mut items: Vec<String> = Vec::new();
        if let Some(arr) = streams.get("streams").and_then(|s| s.as_array()) {
            for a in arr {
                // Use only the rendered display title (not volatile media_name when app_name
                // is present) so switching songs or browser tabs does not rebuild app rows
                // and tear down open channel dropdowns or active volume drags.
                let display = a
                    .get("app_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        a.get("media_name")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                    })
                    .or_else(|| {
                        a.get("binary")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or("");
                items.push(format!(
                    "{}|{}|{}|{}|{}",
                    a.get("id").and_then(|v| v.as_u64()).unwrap_or(0),
                    display,
                    a.get("binary").and_then(|v| v.as_str()).unwrap_or(""),
                    a.get("channel").and_then(|v| v.as_str()).unwrap_or(""),
                    a.get("is_input").and_then(|v| v.as_bool()).unwrap_or(false),
                ));
            }
        }
        let channel_names: Vec<String> = channels_for_apps
            .iter()
            .map(|(id, name)| format!("{id}={name}"))
            .collect();
        let lay_tag = soberano_theme_style::read_tool_layout("audio");
        format!("{}|{}|{}", lay_tag, channel_names.join(","), items.join(";"))
    };
    let scenes_sig = sig_of(&scenes);

    let channel_ids_now: Vec<String> = channels_for_apps.iter().map(|(id, _)| id.clone()).collect();
    let scene_ids_now: Vec<String> = scene_list.iter().map(|(id, _)| id.clone()).collect();

    let mut st = state.borrow_mut();
    st.updating.set(true);
    st.status_dot.set_text("●");
    st.status_dot.remove_css_class("audio-dot-offline");
    if degraded {
        st.status_label.add_css_class("audio-warn");
    } else {
        st.status_label.remove_css_class("audio-warn");
    }
    st.start_btn.set_visible(false);
    st.status_label.set_text(&status_line);
    st.status_label.set_tooltip_text(Some(&format!(
        "{status_line}\nCena ativa: {scene_display} ({active_scene})"
    )));
    *st.known_channels.borrow_mut() = channel_ids_now;
    *st.known_scenes.borrow_mut() = scene_ids_now;
    st.updating.set(false);

    let rebuild_header_needed = st.header_sig != header_sig;
    let rebuild_channels_needed = st.channels_sig != channels_sig;
    let rebuild_apps_needed = st.apps_sig != apps_sig;
    let rebuild_scenes_needed = st.scenes_sig != scenes_sig;

    if rebuild_header_needed {
        st.header_sig = header_sig;
        st.updating.set(true);
        rebuild_header(&mut st, &sinks, &scene_list, &active_scene, default_sink.as_deref());
        st.updating.set(false);
    }
    if rebuild_channels_needed {
        st.channels_sig = channels_sig;
        st.updating.set(true);
        rebuild_channels(&mut st, status.get("channels").unwrap_or(&Value::Null), &sinks);
        st.updating.set(false);
    } else {
        update_channels_in_place(&st, status.get("channels").unwrap_or(&Value::Null));
    }
    if rebuild_apps_needed {
        st.apps_sig = apps_sig;
        st.updating.set(true);
        rebuild_apps(&mut st, &streams, &channels_for_apps);
        st.updating.set(false);
    } else {
        update_apps_in_place(&st, &streams);
    }
    if rebuild_scenes_needed {
        st.scenes_sig = scenes_sig;
        st.updating.set(true);
        rebuild_scenes(&mut st, &scenes);
        st.updating.set(false);
    }
}

fn show_notice(state: &Rc<RefCell<GuiState>>, text: &str, is_error: bool) {
    let (label, timer_slot) = {
        let st = state.borrow();
        (st.notice_label.clone(), st.notice_clear.clone())
    };
    if let Some(prev) = timer_slot.borrow_mut().take() {
        prev.remove();
    }
    label.set_text(text);
    if is_error {
        label.add_css_class("audio-warn");
    } else {
        label.remove_css_class("audio-warn");
    }
    label.set_visible(true);
    let lbl_clear = label.clone();
    let slot_clear = timer_slot.clone();
    let id = glib::timeout_add_local_once(Duration::from_secs(5), move || {
        *slot_clear.borrow_mut() = None;
        lbl_clear.set_visible(false);
    });
    *timer_slot.borrow_mut() = Some(id);
}

fn apply_offline(state: &Rc<RefCell<GuiState>>, err: &str) {
    let st = state.borrow();
    st.status_dot.set_text("○");
    st.status_dot.add_css_class("audio-dot-offline");
    st.start_btn.set_visible(true);
    st.status_label.set_text(
        "Daemon offline — inicie o serviço para controlar o áudio.",
    );
    st.status_label.set_tooltip_text(Some(
        "systemctl --user start soberano-audiod.service",
    ));
    eprintln!("soberano-audio: {err}");
}

fn spawn_event_watcher(socket: PathBuf, ui_tx: UiSender<UiMsg>) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(_) => return,
        };
        rt.block_on(async move {
            loop {
                match ipc::subscribe(&socket).await {
                    Ok(mut stream) => {
                        while let Ok(Some(_event)) = stream.next_event().await {
                            let _ = ui_tx.send_blocking(UiMsg::Refresh);
                        }
                    }
                    Err(_) => {
                        let _ = ui_tx.send_blocking(UiMsg::Refresh);
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    });
}

fn build_ui(app: &Application, socket: PathBuf) {
    let provider_slot: Rc<RefCell<Option<CssProvider>>> = Rc::new(RefCell::new(None));
    install_fresh_provider(&provider_slot, None);
    let (width, height) = load_config(&Paths::from_env().config_file)
        .map(|c| (c.ui.window_width, c.ui.window_height))
        .unwrap_or((980, 640));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Audio")
        .default_width(width)
        .default_height(height)
        .build();
    window.add_css_class("audio-window");

    let shell = GtkBox::new(Orientation::Vertical, 10);
    shell.add_css_class("audio-shell");
    window.set_child(Some(&shell));

    // ---- header ----
    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.add_css_class("audio-header");
    let title_box = GtkBox::new(Orientation::Vertical, 1);
    title_box.set_hexpand(true);
    let title_row = GtkBox::new(Orientation::Horizontal, 6);
    let status_dot = Label::new(Some("○"));
    status_dot.add_css_class("audio-dot");
    status_dot.add_css_class("audio-dot-offline");
    let title = Label::new(Some("SOBERANO AUDIO"));
    title.set_xalign(0.0);
    title.add_css_class("audio-title");
    title_row.append(&status_dot);
    title_row.append(&title);
    let status_label = Label::new(Some("Conectando ao serviço…"));
    status_label.set_xalign(0.0);
    // Ellipsize so a narrow/tiled window never pushes the header actions off-screen; the
    // full status is available in the tooltip.
    status_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    status_label.set_max_width_chars(26);
    status_label.add_css_class("audio-sub");
    title_box.append(&title_row);
    title_box.append(&status_label);
    header.append(&title_box);

    let sink_caption = Label::new(Some("Saída:"));
    sink_caption.add_css_class("audio-sub");
    header.append(&sink_caption);
    let default_sink_box = GtkBox::new(Orientation::Horizontal, 0);
    let placeholder_sink = DropDown::from_strings(&["—"]);
    default_sink_box.append(&placeholder_sink);
    header.append(&default_sink_box);

    let scene_caption = Label::new(Some("Cena:"));
    scene_caption.add_css_class("audio-sub");
    header.append(&scene_caption);
    let scene_box = GtkBox::new(Orientation::Horizontal, 0);
    let placeholder_scene = DropDown::from_strings(&["—"]);
    scene_box.append(&placeholder_scene);
    header.append(&scene_box);

    let save_btn = Button::with_label("Salvar cena");
    save_btn.add_css_class("audio-btn");
    save_btn.add_css_class("audio-btn-primary");
    header.append(&save_btn);

    let style_btn = Button::from_icon_name("applications-graphics-symbolic");
    style_btn.add_css_class("audio-btn");
    style_btn.set_tooltip_text(Some("Personalizar estilo do Soberano Audio no Studio"));
    style_btn.connect_clicked(|_| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let bin = PathBuf::from(home).join("dotfiles/scripts/soberano-theme-rs");
        let _ = std::process::Command::new("setsid")
            .arg("-f")
            .arg(bin)
            .args(["ferramentas", "--tool", "audio"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    });
    header.append(&style_btn);

    let start_btn = Button::with_label("Iniciar serviço");
    start_btn.add_css_class("audio-btn");
    start_btn.set_tooltip_text(Some("systemctl --user start soberano-audiod.service"));
    start_btn.set_visible(false);
    header.append(&start_btn);

    shell.append(&header);

    let notice_label = Label::new(None);
    notice_label.set_xalign(0.0);
    notice_label.set_wrap(true);
    notice_label.add_css_class("audio-meta");
    notice_label.set_visible(false);
    shell.append(&notice_label);

    // ---- notebook ----
    let notebook = Notebook::new();
    notebook.set_vexpand(true);
    notebook.set_hexpand(true);
    shell.append(&notebook);

    // Output page
    let output_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .build();
    let output_page = GtkBox::new(Orientation::Vertical, 12);
    output_page.set_margin_top(8);
    output_page.set_margin_bottom(8);
    output_page.set_margin_start(2);
    output_page.set_margin_end(2);

    let broadcast_bar = GtkBox::new(Orientation::Horizontal, 10);
    broadcast_bar.add_css_class("audio-broadcast-bar");
    broadcast_bar.set_visible(false);
    let broadcast_pill = Label::new(Some("● ON AIR · STREAM DECK"));
    broadcast_pill.add_css_class("audio-broadcast-pill");
    let broadcast_sub = Label::new(Some("Aplicativos priorizados no palco superior · Mixer ao vivo"));
    broadcast_sub.set_xalign(0.0);
    broadcast_sub.set_hexpand(true);
    broadcast_sub.add_css_class("audio-meta");
    broadcast_bar.append(&broadcast_pill);
    broadcast_bar.append(&broadcast_sub);

    let channels_col = GtkBox::new(Orientation::Vertical, 8);
    channels_col.add_css_class("audio-col-channels");
    channels_col.set_hexpand(true);
    let ch_title = Label::new(Some("CANAIS"));
    ch_title.set_xalign(0.0);
    ch_title.add_css_class("audio-section-title");
    channels_col.append(&ch_title);
    let channels_box = GtkBox::new(Orientation::Vertical, 6);
    channels_col.append(&channels_box);

    let create_row = GtkBox::new(Orientation::Horizontal, 6);
    let name_entry = Entry::new();
    name_entry.set_placeholder_text(Some("Nome do canal (ex.: Jogos, Música, Voz)"));
    name_entry.set_width_chars(32);
    name_entry.set_hexpand(true);
    let create_btn = Button::with_label("Criar canal");
    create_btn.add_css_class("audio-btn");
    create_row.append(&name_entry);
    create_row.append(&create_btn);
    channels_col.append(&create_row);

    let apps_col = GtkBox::new(Orientation::Vertical, 8);
    apps_col.add_css_class("audio-col-apps");
    apps_col.set_hexpand(true);
    let app_title = Label::new(Some("APLICATIVOS"));
    app_title.set_xalign(0.0);
    app_title.add_css_class("audio-section-title");
    apps_col.append(&app_title);
    let apps_box = GtkBox::new(Orientation::Vertical, 6);
    apps_col.append(&apps_box);

    output_page.append(&broadcast_bar);
    output_page.append(&channels_col);
    output_page.append(&apps_col);
    let layout_refs = AudioLayoutRefs {
        shell: shell.clone(),
        header: header.clone(),
        notebook: notebook.clone(),
        output_scroll: output_scroll.clone(),
        mixer_body: output_page.clone(),
        channels_col: channels_col.clone(),
        apps_col: apps_col.clone(),
        channels_box: channels_box.clone(),
        create_row: create_row.clone(),
        broadcast_bar: broadcast_bar.clone(),
        ch_title: ch_title.clone(),
        app_title: app_title.clone(),
        sink_caption: sink_caption.clone(),
        scene_caption: scene_caption.clone(),
        save_btn: save_btn.clone(),
    };
    apply_audio_layout_chrome(&layout_refs);

    output_scroll.set_child(Some(&output_page));
    notebook.append_page(&output_scroll, Some(&Label::new(Some("Mixer"))));

    // Scenes page
    let scenes_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .build();
    let scenes_page = GtkBox::new(Orientation::Vertical, 8);
    scenes_page.set_margin_top(8);
    scenes_page.set_margin_bottom(8);
    scenes_page.set_margin_start(2);
    scenes_page.set_margin_end(2);
    let scenes_title = Label::new(Some("CENAS"));
    scenes_title.set_xalign(0.0);
    scenes_title.add_css_class("audio-section-title");
    scenes_page.append(&scenes_title);
    let save_as_row = GtkBox::new(Orientation::Horizontal, 6);
    let new_scene_entry = Entry::new();
    new_scene_entry.set_placeholder_text(Some("Nome da nova cena (ex.: Jogos, Trabalho)"));
    new_scene_entry.set_width_chars(32);
    new_scene_entry.set_hexpand(true);
    let save_as_btn = Button::with_label("Salvar como nova cena");
    save_as_btn.add_css_class("audio-btn");
    save_as_row.append(&new_scene_entry);
    save_as_row.append(&save_as_btn);
    scenes_page.append(&save_as_row);
    let scenes_box = GtkBox::new(Orientation::Vertical, 6);
    scenes_page.append(&scenes_box);
    scenes_scroll.set_child(Some(&scenes_page));
    notebook.append_page(&scenes_scroll, Some(&Label::new(Some("Cenas"))));

    let (ui_tx, ui_rx) = async_channel::unbounded::<UiMsg>();
    let (rpc_tx, rpc_rx) = tokio::sync::mpsc::unbounded_channel::<RpcCmd>();
    let known_channels: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let known_scenes: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    let state = Rc::new(RefCell::new(GuiState {
        rpc_tx: rpc_tx.clone(),
        known_channels: known_channels.clone(),
        known_scenes: known_scenes.clone(),
        updating: Rc::new(Cell::new(false)),
        refresh_scheduled: Rc::new(Cell::new(false)),
        // *No refresh is in flight at startup: the initial `schedule_refresh` below must be
        //  able to enqueue `RpcCmd::Refresh`. Leaving this true (as when the old code called
        //  refresh_async directly) deadlocks the gate and the GUI stays "Conectando...".*
        refresh_in_flight: Rc::new(Cell::new(false)),
        refresh_again: Rc::new(Cell::new(false)),
        status_label: status_label.clone(),
        status_dot: status_dot.clone(),
        notice_label: notice_label.clone(),
        notice_clear: Rc::new(RefCell::new(None)),
        start_btn: start_btn.clone(),
        default_sink_box,
        default_sink_dd: placeholder_sink,
        scene_box,
        scene_dd: placeholder_scene,
        channels_box,
        apps_box,
        scenes_box,
        header_sig: String::new(),
        channels_sig: String::new(),
        apps_sig: String::new(),
        scenes_sig: String::new(),
        channel_rows: Vec::new(),
        app_rows: Vec::new(),
        _theme_monitors: Vec::new(),
    }));
    let weak = Rc::downgrade(&state);
    {
        let refs_m = layout_refs.clone();
        let weak_m = weak.clone();
        let monitors = watch_theme_changes(
            Rc::clone(&provider_slot),
            window.clone(),
            Rc::new(move || {
                apply_audio_layout_chrome(&refs_m);
                schedule_refresh(&weak_m);
            }),
        );
        state.borrow_mut()._theme_monitors = monitors;
    }

    // Header actions
    {
        let rpc_tx = rpc_tx.clone();
        save_btn.connect_clicked(move |_| {
            send_rpc(&rpc_tx, "scene.save", json!({}));
        });
    }
    {
        let weak = weak.clone();
        start_btn.connect_clicked(move |_| {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "start", "soberano-audiod.service"])
                .spawn();
            let weak = weak.clone();
            glib::timeout_add_local_once(Duration::from_millis(1200), move || {
                schedule_refresh(&weak);
            });
        });
    }
    {
        let rpc_tx = rpc_tx.clone();
        let name_entry_cb = name_entry.clone();
        let known_channels = known_channels.clone();
        let do_create = Rc::new(move || {
            let name = name_entry_cb.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            let id = unique_slug(&slugify(&name), &known_channels.borrow());
            name_entry_cb.set_text("");
            send_rpc(
                &rpc_tx,
                "channel.create",
                json!({ "id": id, "name": name }),
            );
        });
        {
            let do_create = Rc::clone(&do_create);
            create_btn.connect_clicked(move |_| do_create());
        }
        {
            let do_create = Rc::clone(&do_create);
            name_entry.connect_activate(move |_| do_create());
        }
    }
    {
        let rpc_tx = rpc_tx.clone();
        let new_scene_entry_cb = new_scene_entry.clone();
        let known_scenes = known_scenes.clone();
        let do_save_as = Rc::new(move || {
            let name = new_scene_entry_cb.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            let id = unique_slug(&slugify(&name), &known_scenes.borrow());
            new_scene_entry_cb.set_text("");
            send_rpc(
                &rpc_tx,
                "scene.save",
                json!({ "id": id, "name": name }),
            );
        });
        {
            let do_save_as = Rc::clone(&do_save_as);
            save_as_btn.connect_clicked(move |_| do_save_as());
        }
        {
            let do_save_as = Rc::clone(&do_save_as);
            new_scene_entry.connect_activate(move |_| do_save_as());
        }
    }

    // Persistent RPC worker: one thread + one current_thread runtime for every action and
    // snapshot (previously each RPC spawned a fresh OS thread and tokio runtime).
    spawn_rpc_worker(socket.clone(), ui_tx.clone(), rpc_rx);
    // Background watcher feeds UiMsg::Refresh on every state.changed notification.
    spawn_event_watcher(socket, ui_tx);

    // Main-thread pump: drains background messages and applies them to GTK widgets.
    // *Driven by async-channel + MainContext::spawn_local: zero idle wakeups (the old
    //  timeout_add_local(40 ms) polled 25 times per second even with nothing to do).*
    {
        let weak = weak.clone();
        let state = state.clone();
        glib::MainContext::default().spawn_local(async move {
            while let Ok(msg) = ui_rx.recv().await {
                match msg {
                    UiMsg::Refresh => schedule_refresh(&weak),
                    UiMsg::Data(status, devices, streams, scenes) => {
                        apply_data(&state, status, devices, streams, scenes);
                        finish_refresh(&weak);
                    }
                    UiMsg::ActionError(msg) => show_notice(&state, &msg, true),
                    UiMsg::ActionNotice(msg) => show_notice(&state, &msg, false),
                    UiMsg::Offline(e) => {
                        apply_offline(&state, &e);
                        finish_refresh(&weak);
                    }
                }
            }
        });
    }

    schedule_refresh(&weak);
    // *GTK4 does not map an ApplicationWindow automatically; without present() the
    //  process stays alive in the main loop with no visible window.*
    window.present();
}

pub fn run(socket: PathBuf) -> anyhow::Result<()> {
    soberano_theme_style::init_fast_gtk_env();
    let app = Application::builder().application_id(APP_ID).build();
    let sock = socket.clone();
    app.connect_activate(move |app| {
        // Single-instance: a second `soberano-audio` invocation activates the existing
        // process, which must present the open window instead of spawning another one.
        if let Some(win) = app.windows().first() {
            win.present();
            return;
        }
        build_ui(app, sock.clone());
    });
    // Ignore our own CLI arguments (`gui`, `--socket ...`): GApplication would otherwise
    // reject them as unknown options.
    app.run_with_args::<&str>(&[]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_folds_accents_and_punctuation() {
        assert_eq!(slugify("Música"), "musica");
        assert_eq!(slugify("Jogos & Voz"), "jogos-voz");
        assert_eq!(slugify("  "), "canal");
        assert_eq!(
            unique_slug("jogos", &["jogos".to_string(), "jogos-2".to_string()]),
            "jogos-3"
        );
    }

    #[test]
    fn friendly_sink_labels_are_readable() {
        assert_eq!(
            friendly_sink_label(
                "alsa_output.pci-0000_01_00.1.hdmi-stereo",
                "GA104 High Definition Audio Controller Estéreo digital (HDMI) [VG270]",
            ),
            "HDMI · VG270 (GA104)"
        );
        assert_eq!(
            friendly_sink_label(
                "alsa_output.usb-3142_fifine_Microphone-00.analog-stereo",
                "fifine Microphone Estéreo analógico",
            ),
            "fifine Microphone · USB"
        );
    }

    #[test]
    fn plural_count_handles_singular_and_plural() {
        assert_eq!(plural_count(1, "canal", "canais"), "1 canal");
        assert_eq!(plural_count(2, "canal", "canais"), "2 canais");
    }

    #[test]
    fn devices_ui_sig_ignores_volume_and_mute() {
        let a = json!({"devices": [{
            "kind": "sink", "node_name": "hdmi", "description": "HDMI", "volume": 1.0, "mute": false
        }]});
        let b = json!({"devices": [{
            "kind": "sink", "node_name": "hdmi", "description": "HDMI", "volume": 0.4, "mute": true
        }]});
        assert_eq!(devices_ui_sig(&a), devices_ui_sig(&b));
        let c = json!({"devices": [{
            "kind": "sink", "node_name": "usb", "description": "USB", "volume": 1.0
        }]});
        assert_ne!(devices_ui_sig(&a), devices_ui_sig(&c));
    }

    #[test]
    fn fader_pending_holds_local_value_until_quiet_window_expires() {
        let pending: PendingVolume = Rc::new(Cell::new(Some((63.7, Instant::now()))));
        // Fresh local change: even a matching daemon snapshot must not call set_value()
        // while the user may still be dragging.
        assert!(fader_pending(&pending, 63.9));
        assert!(pending.get().is_some());
        // Stale daemon snapshot (still at 100%) must not yank the fader back either.
        assert!(fader_pending(&pending, 100.0));
        assert!(pending.get().is_some());
        // Quiet period elapsed and daemon echoed the local value: guard clears.
        let settled: PendingVolume = Rc::new(Cell::new(Some((
            63.7,
            Instant::now() - Duration::from_millis(500),
        ))));
        assert!(!fader_pending(&settled, 63.9));
        assert!(settled.get().is_none());
        // An external change right after a drag (CLI/other client) must be accepted once
        // the quiet window is over — no 2 s stuck label showing the dragged value.
        let external: PendingVolume = Rc::new(Cell::new(Some((
            107.0,
            Instant::now() - Duration::from_millis(500),
        ))));
        assert!(!fader_pending(&external, 81.3));
        assert!(external.get().is_none());
    }

    #[test]
    fn css_has_zero_hardcoded_hex_outside_matugen_defines() {
        let css = build_css();
        for line in css.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("@define-color") {
                continue;
            }
            assert!(
                !trimmed.contains('#'),
                "unexpected hardcoded hex in audio GUI CSS: {trimmed}"
            );
        }
        assert!(css.contains(".audio-shell"));
        assert!(css.contains("@destructive_color"));
        for cls in [
            ".audio-console-strip",
            ".audio-rack-unit",
            ".audio-grid-card",
            ".audio-broadcast-bar",
            ".audio-patch-node",
            ".audio-shell.audio-minimal",
            ".audio-shell.audio-sidebar",
            ".audio-shell.audio-split",
            ".audio-shell.audio-compact",
        ] {
            assert!(css.contains(cls), "missing layout selector {cls}");
        }
    }
}
