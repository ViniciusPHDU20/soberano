// language: Rust, file: src/gui.rs, target: soberano-audiod-rs
// GTK4 + soberano-theme-style front-end. Talks to the daemon exclusively through the
// JSON-RPC Unix socket. Background threads (RPC + event watcher) are Send-only and feed a
// std::sync::mpsc channel drained on the GTK main loop; no Rc ever crosses threads.
// Rows are rebuilt only when their structure changes; volume/mute update in place so
// dragging a fader is not interrupted by an incoming state.changed event.

use crate::ipc;
use crate::store::{load_config, Paths};
use gtk4::prelude::*;
use gtk4::{
    gdk, glib, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropDown,
    Entry, Label, Notebook, Orientation, Scale, ScrolledWindow, ToggleButton,
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.audiod";

enum UiMsg {
    Refresh,
    Data(Value, Value, Value, Value),
    Offline(String),
}

struct ChannelRow {
    id: String,
    scale: Scale,
    value_label: Label,
    mute: ToggleButton,
}

struct AppRow {
    id: u32,
    scale: Scale,
    value_label: Label,
    mute: ToggleButton,
}

struct GuiState {
    socket: PathBuf,
    ui_tx: std_mpsc::Sender<UiMsg>,
    updating: Rc<Cell<bool>>,
    refresh_scheduled: Rc<Cell<bool>>,
    status_label: Label,
    status_dot: Label,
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
}

fn build_css() -> String {
    let colors = soberano_theme_style::load_matugen_gtk_css();
    let st = soberano_theme_style::ThemeUiStyle::active();
    let shell_bg = st.shell_bg_css("@window_bg_color");
    let shell_border = st.shell_border_css("@accent_color", "@window_fg_color");
    let texture = st.texture_css(".audio-card", ".audio-card");
    let entry_sb = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
    format!(
        r#"{colors}
window.audio-window {{
    background-color: {shell_bg};
}}
.audio-shell {{
    padding: 14px 16px 16px 16px;
    font-family: {font_family};
}}
.audio-header {{
    padding: 10px 12px;
    border: {shell_bw}px solid {shell_border};
    border-radius: {shell_radius}px;
    background-color: alpha(@window_bg_color, 0.55);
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
    margin-top: 6px;
}}
.audio-card {{
    background-color: alpha(@card_bg_color, 0.72);
    border: 1px solid alpha(@window_fg_color, 0.10);
    border-radius: {card_radius}px;
    padding: 8px 10px;
}}
.audio-name {{
    font-size: 12.5px;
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
scale trough {{
    min-height: 6px;
    border-radius: 999px;
    background-color: alpha(@window_fg_color, 0.14);
}}
scale highlight {{
    min-height: 6px;
    border-radius: 999px;
    background-color: @accent_color;
}}
scale slider {{
    min-width: 14px;
    min-height: 14px;
    border-radius: 999px;
    background-color: @accent_color;
    border: 2px solid @accent_fg_color;
}}
notebook tab {{
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 700;
    color: alpha(@window_fg_color, 0.66);
}}
notebook tab:checked {{
    color: @accent_color;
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
    )
}

fn spawn_rpc(socket: PathBuf, method: &'static str, params: Value, ui_tx: std_mpsc::Sender<UiMsg>) {
    std::thread::spawn(move || {
        let result = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(ipc::rpc_call(&socket, method, params)),
            Err(e) => Err(format!("runtime: {e}")),
        };
        if let Err(e) = &result {
            eprintln!("{method}: {e}");
        }
        let _ = ui_tx.send(UiMsg::Refresh);
    });
}

fn refresh_async(socket: PathBuf, ui_tx: std_mpsc::Sender<UiMsg>) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = ui_tx.send(UiMsg::Offline(format!("runtime: {e}")));
                return;
            }
        };
        let result = rt.block_on(async {
            let status = ipc::rpc_call(&socket, "status.get", json!({})).await?;
            let devices = ipc::rpc_call(&socket, "devices.list", json!({})).await?;
            let streams = ipc::rpc_call(&socket, "streams.list", json!({})).await?;
            let scenes = ipc::rpc_call(&socket, "scene.list", json!({})).await?;
            Ok::<_, String>((status, devices, streams, scenes))
        });
        match result {
            Ok((status, devices, streams, scenes)) => {
                let _ = ui_tx.send(UiMsg::Data(status, devices, streams, scenes));
            }
            Err(e) => {
                let _ = ui_tx.send(UiMsg::Offline(e));
            }
        }
    });
}

fn schedule_refresh(weak: &Weak<RefCell<GuiState>>) {
    let Some(st) = weak.upgrade() else {
        return;
    };
    if st.borrow().refresh_scheduled.get() {
        return;
    }
    st.borrow().refresh_scheduled.set(true);
    let socket = st.borrow().socket.clone();
    let ui_tx = st.borrow().ui_tx.clone();
    let weak2 = weak.clone();
    glib::timeout_add_local_once(Duration::from_millis(80), move || {
        if let Some(st) = weak2.upgrade() {
            st.borrow().refresh_scheduled.set(false);
        }
        refresh_async(socket.clone(), ui_tx.clone());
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
    let socket = st.socket.clone();
    let ui_tx = st.ui_tx.clone();

    // Default sink dropdown
    let mut sink_labels: Vec<String> = Vec::new();
    let mut sink_names: Vec<String> = Vec::new();
    for (name, desc) in sinks {
        sink_names.push(name.clone());
        sink_labels.push(format!("{desc} — {name}"));
    }
    if sink_labels.is_empty() {
        sink_labels.push("(nenhuma saída)".to_string());
    }
    let selected_sink = default_sink
        .and_then(|n| sink_names.iter().position(|x| x == n))
        .map(|i| i as u32);
    let dd_sink = dropdown_from_labels(&sink_labels, selected_sink);
    dd_sink.set_tooltip_text(Some("Saída padrão (sink físico)"));
    {
        let updating = updating.clone();
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        let names = sink_names.clone();
        dd_sink.connect_selected_notify(move |dd| {
            if updating.get() {
                return;
            }
            if let Some(name) = names.get(dd.selected() as usize) {
                spawn_rpc(
                    socket.clone(),
                    "default.set",
                    json!({ "kind": "sink", "name": name }),
                    ui_tx.clone(),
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
        scene_labels.push(format!("{name} ({id})"));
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
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        let ids = scene_ids.clone();
        dd_scene.connect_selected_notify(move |dd| {
            if updating.get() {
                return;
            }
            if let Some(id) = ids.get(dd.selected() as usize) {
                spawn_rpc(
                    socket.clone(),
                    "scene.load",
                    json!({ "id": id }),
                    ui_tx.clone(),
                );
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
    let socket = st.socket.clone();
    let ui_tx = st.ui_tx.clone();
    clear_box(&st.channels_box);
    st.channel_rows.clear();

    let mut target_names: Vec<String> = vec!["auto".to_string()];
    let mut target_labels: Vec<String> = vec!["auto (sink padrão atual)".to_string()];
    for (name, desc) in sinks {
        target_names.push(name.clone());
        target_labels.push(format!("{desc} — {name}"));
    }

    let list = channels.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        let empty = Label::new(Some(
            "Nenhum canal nesta cena. Crie um abaixo (ex.: id `midia`, nome `Mídia`).",
        ));
        empty.set_xalign(0.0);
        empty.add_css_class("audio-meta");
        st.channels_box.append(&empty);
        return;
    }

    for c in &list {
        let id = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let target = c.get("target").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
        let resolved = c.get("resolved_target").and_then(|v| v.as_str());
        let routed = c.get("routed").and_then(|v| v.as_bool()).unwrap_or(false);
        let volume_pct = c.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = c.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        let node_id = c.get("node_id").and_then(|v| v.as_u64());

        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("audio-card");

        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_width_request(190);
        let title = Label::new(Some(&name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        let meta_text = match (resolved, routed) {
            (Some(r), true) => format!(
                "{id} · nó {} → {r}",
                node_id.map(|n| n.to_string()).unwrap_or_else(|| "—".to_string())
            ),
            (Some(r), false) => format!("{id} · SEM ROTA → {r}"),
            (None, _) => format!("{id} · sem sink alvo"),
        };
        let meta = Label::new(Some(&meta_text));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        info.append(&title);
        info.append(&meta);
        card.append(&info);

        let scale = Scale::with_range(Orientation::Horizontal, 0.0, 150.0, 1.0);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_size_request(220, -1);
        scale.set_value(volume_pct);
        scale.set_tooltip_text(Some("Volume do canal (0–150%)"));
        let value_label = Label::new(Some(&format!("{volume_pct:.0}%")));
        value_label.add_css_class("audio-value");
        value_label.set_width_chars(5);
        {
            let updating = updating.clone();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let id = id.clone();
            let value_label = value_label.clone();
            scale.connect_value_changed(move |s| {
                if updating.get() {
                    return;
                }
                let pct = s.value();
                value_label.set_text(&format!("{pct:.0}%"));
                let vol = (pct / 100.0).clamp(0.0, 1.5) as f32;
                spawn_rpc(
                    socket.clone(),
                    "channel.set_volume",
                    json!({ "id": id, "volume": vol }),
                    ui_tx.clone(),
                );
            });
        }
        card.append(&scale);
        card.append(&value_label);

        let mute_btn = ToggleButton::with_label("M");
        mute_btn.add_css_class("audio-btn");
        mute_btn.set_active(mute);
        mute_btn.set_tooltip_text(Some("Mudo do canal"));
        {
            let updating = updating.clone();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let id = id.clone();
            mute_btn.connect_toggled(move |b| {
                if updating.get() {
                    return;
                }
                spawn_rpc(
                    socket.clone(),
                    "channel.set_mute",
                    json!({ "id": id, "mute": b.is_active() }),
                    ui_tx.clone(),
                );
            });
        }
        card.append(&mute_btn);

        let target_idx = target_names.iter().position(|n| n == &target).unwrap_or(0) as u32;
        let target_dd = dropdown_from_labels(&target_labels, Some(target_idx));
        target_dd.set_tooltip_text(Some("Sink de destino do canal"));
        {
            let updating = updating.clone();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let id = id.clone();
            let names = target_names.clone();
            target_dd.connect_selected_notify(move |dd| {
                if updating.get() {
                    return;
                }
                if let Some(target) = names.get(dd.selected() as usize) {
                    spawn_rpc(
                        socket.clone(),
                        "channel.set_target",
                        json!({ "id": id, "target": target }),
                        ui_tx.clone(),
                    );
                }
            });
        }
        card.append(&target_dd);

        let remove_btn = Button::with_label("×");
        remove_btn.add_css_class("audio-btn");
        remove_btn.set_tooltip_text(Some("Remover canal"));
        {
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let id = id.clone();
            remove_btn.connect_clicked(move |_| {
                spawn_rpc(
                    socket.clone(),
                    "channel.remove",
                    json!({ "id": id }),
                    ui_tx.clone(),
                );
            });
        }
        card.append(&remove_btn);

        st.channels_box.append(&card);
        st.channel_rows.push(ChannelRow {
            id,
            scale,
            value_label,
            mute: mute_btn,
        });
    }
}

fn rebuild_apps(st: &mut GuiState, streams: &Value, channels: &[(String, String)]) {
    let updating = st.updating.clone();
    let socket = st.socket.clone();
    let ui_tx = st.ui_tx.clone();
    clear_box(&st.apps_box);
    st.app_rows.clear();

    let list: Vec<Value> = streams
        .get("streams")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    if list.is_empty() {
        let empty = Label::new(Some("Nenhum aplicativo tocando ou gravando agora."));
        empty.set_xalign(0.0);
        empty.add_css_class("audio-meta");
        st.apps_box.append(&empty);
        return;
    }

    let mut channel_ids: Vec<String> = vec![String::new()];
    let mut channel_labels: Vec<String> = vec!["Padrão (sem canal)".to_string()];
    for (id, name) in channels {
        channel_ids.push(id.clone());
        channel_labels.push(format!("{name} ({id})"));
    }

    for a in &list {
        let stream_id = a.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let app_name = a
            .get("app_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("(sem nome)");
        let binary = a.get("binary").and_then(|v| v.as_str()).unwrap_or("—");
        let is_input = a.get("is_input").and_then(|v| v.as_bool()).unwrap_or(false);
        let current_channel = a.get("channel").and_then(|v| v.as_str());
        let volume_pct = a.get("volume_percent").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let mute = a.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);

        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("audio-card");

        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_width_request(190);
        let title = Label::new(Some(app_name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        let meta = Label::new(Some(&format!(
            "stream {stream_id} · {binary}{}",
            if is_input { " · entrada" } else { "" }
        )));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        info.append(&title);
        info.append(&meta);
        card.append(&info);

        let scale = Scale::with_range(Orientation::Horizontal, 0.0, 150.0, 1.0);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_size_request(200, -1);
        scale.set_value(volume_pct);
        scale.set_tooltip_text(Some("Volume do aplicativo"));
        let value_label = Label::new(Some(&format!("{volume_pct:.0}%")));
        value_label.add_css_class("audio-value");
        value_label.set_width_chars(5);
        {
            let updating = updating.clone();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let value_label = value_label.clone();
            scale.connect_value_changed(move |s| {
                if updating.get() {
                    return;
                }
                let pct = s.value();
                value_label.set_text(&format!("{pct:.0}%"));
                let vol = (pct / 100.0).clamp(0.0, 1.5) as f32;
                spawn_rpc(
                    socket.clone(),
                    "app.set_volume",
                    json!({ "stream_id": stream_id, "volume": vol }),
                    ui_tx.clone(),
                );
            });
        }
        card.append(&scale);
        card.append(&value_label);

        let mute_btn = ToggleButton::with_label("M");
        mute_btn.add_css_class("audio-btn");
        mute_btn.set_active(mute);
        mute_btn.set_tooltip_text(Some("Mudo do aplicativo"));
        {
            let updating = updating.clone();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            mute_btn.connect_toggled(move |b| {
                if updating.get() {
                    return;
                }
                spawn_rpc(
                    socket.clone(),
                    "app.set_mute",
                    json!({ "stream_id": stream_id, "mute": b.is_active() }),
                    ui_tx.clone(),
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
                let socket = socket.clone();
                let ui_tx = ui_tx.clone();
                let ids = channel_ids.clone();
                dd.connect_selected_notify(move |dd| {
                    if updating.get() {
                        return;
                    }
                    let Some(channel_id) = ids.get(dd.selected() as usize).cloned() else {
                        return;
                    };
                    if channel_id.is_empty() {
                        spawn_rpc(
                            socket.clone(),
                            "app.unassign",
                            json!({ "stream_id": stream_id }),
                            ui_tx.clone(),
                        );
                    } else {
                        spawn_rpc(
                            socket.clone(),
                            "app.assign",
                            json!({ "stream_id": stream_id, "channel": channel_id }),
                            ui_tx.clone(),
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
        });
    }
}

fn rebuild_scenes(st: &mut GuiState, scenes: &Value) {
    let socket = st.socket.clone();
    let ui_tx = st.ui_tx.clone();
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

    for s in &list {
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let active = s.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
        let channels = s.get("channels").and_then(|v| v.as_u64()).unwrap_or(0);
        let apps = s.get("apps").and_then(|v| v.as_u64()).unwrap_or(0);
        let mode = s
            .get("default_sink_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("hardware");

        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("audio-card");
        let info = GtkBox::new(Orientation::Vertical, 1);
        info.set_hexpand(true);
        let title = Label::new(Some(&name));
        title.set_xalign(0.0);
        title.add_css_class("audio-name");
        let meta = Label::new(Some(&format!(
            "{id} · {channels} canal(is) · {apps} regra(s) · modo {mode}{}",
            if active { " · ATIVA" } else { "" }
        )));
        meta.set_xalign(0.0);
        meta.add_css_class("audio-meta");
        info.append(&title);
        info.append(&meta);
        card.append(&info);

        if !active {
            let load_btn = Button::with_label("Carregar");
            load_btn.add_css_class("audio-btn");
            {
                let socket = socket.clone();
                let ui_tx = ui_tx.clone();
                let id = id.clone();
                load_btn.connect_clicked(move |_| {
                    spawn_rpc(
                        socket.clone(),
                        "scene.load",
                        json!({ "id": id }),
                        ui_tx.clone(),
                    );
                });
            }
            card.append(&load_btn);
        }

        let dup_btn = Button::with_label("Duplicar");
        dup_btn.add_css_class("audio-btn");
        {
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            let id = id.clone();
            let all_ids = all_ids.clone();
            dup_btn.connect_clicked(move |_| {
                let base = format!("{id}-copy");
                let mut new_id = base.clone();
                let mut n = 2;
                while all_ids.contains(&new_id) {
                    new_id = format!("{base}-{n}");
                    n += 1;
                }
                spawn_rpc(
                    socket.clone(),
                    "scene.duplicate",
                    json!({ "id": id, "new_id": new_id, "name": new_id }),
                    ui_tx.clone(),
                );
            });
        }
        card.append(&dup_btn);

        if !active {
            let del_btn = Button::with_label("Remover");
            del_btn.add_css_class("audio-btn");
            {
                let socket = socket.clone();
                let ui_tx = ui_tx.clone();
                let id = id.clone();
                del_btn.connect_clicked(move |_| {
                    spawn_rpc(
                        socket.clone(),
                        "scene.delete",
                        json!({ "id": id }),
                        ui_tx.clone(),
                    );
                });
            }
            card.append(&del_btn);
        }

        st.scenes_box.append(&card);
    }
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
        if (row.scale.value() - pct).abs() > 0.05 {
            row.scale.set_value(pct);
        }
        row.value_label.set_text(&format!("{pct:.0}%"));
        let mute = c.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        if row.mute.is_active() != mute {
            row.mute.set_active(mute);
        }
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
        if (row.scale.value() - pct).abs() > 0.05 {
            row.scale.set_value(pct);
        }
        row.value_label.set_text(&format!("{pct:.0}%"));
        let mute = a.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        if row.mute.is_active() != mute {
            row.mute.set_active(mute);
        }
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
    let dirty = status.get("scene_dirty").and_then(|v| v.as_bool()).unwrap_or(false);

    let status_line = format!(
        "PipeWire {pw_version} · cena {scene_name} ({active_scene}){}",
        if dirty { " · alterações não salvas" } else { "" }
    );
    let header_sig = format!(
        "{}|{}|{}|{}|{}",
        default_sink.clone().unwrap_or_default(),
        sig_of(&devices),
        sig_of(&scenes),
        active_scene,
        status_line
    );
    let channels_sig = {
        let mut items: Vec<String> = Vec::new();
        if let Some(arr) = status.get("channels").and_then(|c| c.as_array()) {
            for c in arr {
                items.push(format!(
                    "{}|{}|{}|{}|{}",
                    c.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("target").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("resolved_target").and_then(|v| v.as_str()).unwrap_or(""),
                    c.get("routed").and_then(|v| v.as_bool()).unwrap_or(false),
                ));
            }
        }
        format!("{}|{}", sig_of(&devices), items.join(";"))
    };
    let apps_sig = {
        let mut items: Vec<String> = Vec::new();
        if let Some(arr) = streams.get("streams").and_then(|s| s.as_array()) {
            for a in arr {
                items.push(format!(
                    "{}|{}|{}|{}|{}",
                    a.get("id").and_then(|v| v.as_u64()).unwrap_or(0),
                    a.get("app_name").and_then(|v| v.as_str()).unwrap_or(""),
                    a.get("binary").and_then(|v| v.as_str()).unwrap_or(""),
                    a.get("channel").and_then(|v| v.as_str()).unwrap_or(""),
                    a.get("is_input").and_then(|v| v.as_bool()).unwrap_or(false),
                ));
            }
        }
        format!("{}|{}", channels_for_apps.len(), items.join(";"))
    };
    let scenes_sig = sig_of(&scenes);

    let mut st = state.borrow_mut();
    st.updating.set(true);
    st.status_dot.set_text("●");
    st.status_dot.remove_css_class("audio-dot-offline");
    st.status_label.set_text(&status_line);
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

fn apply_offline(state: &Rc<RefCell<GuiState>>, err: &str) {
    let st = state.borrow();
    st.status_dot.set_text("○");
    st.status_dot.add_css_class("audio-dot-offline");
    st.status_label.set_text(
        "daemon offline — inicie com `systemctl --user start soberano-audiod` ou pelo botão Iniciar",
    );
    eprintln!("soberano-audio: {err}");
}

fn spawn_event_watcher(socket: PathBuf, ui_tx: std_mpsc::Sender<UiMsg>) {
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
                            let _ = ui_tx.send(UiMsg::Refresh);
                        }
                    }
                    Err(_) => {
                        let _ = ui_tx.send(UiMsg::Refresh);
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    });
}

fn build_ui(app: &Application, socket: PathBuf) {
    let provider = CssProvider::new();
    provider.load_from_string(&build_css());
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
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
    let status_label = Label::new(Some("conectando ao daemon..."));
    status_label.set_xalign(0.0);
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
    header.append(&save_btn);

    let start_btn = Button::with_label("Iniciar daemon");
    start_btn.add_css_class("audio-btn");
    start_btn.set_tooltip_text(Some("systemctl --user start soberano-audiod.service"));
    header.append(&start_btn);

    shell.append(&header);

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
    let output_page = GtkBox::new(Orientation::Vertical, 8);
    output_page.set_margin_top(8);
    output_page.set_margin_bottom(8);
    output_page.set_margin_start(2);
    output_page.set_margin_end(2);

    let ch_title = Label::new(Some("CANAIS DE SAÍDA"));
    ch_title.set_xalign(0.0);
    ch_title.add_css_class("audio-section-title");
    output_page.append(&ch_title);
    let channels_box = GtkBox::new(Orientation::Vertical, 6);
    output_page.append(&channels_box);

    let create_row = GtkBox::new(Orientation::Horizontal, 6);
    let id_entry = Entry::new();
    id_entry.set_placeholder_text(Some("id do canal (ex.: midia)"));
    id_entry.set_width_chars(16);
    let name_entry = Entry::new();
    name_entry.set_placeholder_text(Some("nome (ex.: Mídia)"));
    name_entry.set_width_chars(16);
    let create_btn = Button::with_label("+ Canal");
    create_btn.add_css_class("audio-btn");
    create_row.append(&id_entry);
    create_row.append(&name_entry);
    create_row.append(&create_btn);
    output_page.append(&create_row);

    let app_title = Label::new(Some("APLICATIVOS"));
    app_title.set_xalign(0.0);
    app_title.add_css_class("audio-section-title");
    output_page.append(&app_title);
    let apps_box = GtkBox::new(Orientation::Vertical, 6);
    output_page.append(&apps_box);

    output_scroll.set_child(Some(&output_page));
    notebook.append_page(&output_scroll, Some(&Label::new(Some("Saída"))));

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
    new_scene_entry.set_placeholder_text(Some("id-da-nova-cena (ex.: jogos)"));
    new_scene_entry.set_width_chars(24);
    let save_as_btn = Button::with_label("Salvar cena atual como…");
    save_as_btn.add_css_class("audio-btn");
    save_as_row.append(&new_scene_entry);
    save_as_row.append(&save_as_btn);
    scenes_page.append(&save_as_row);
    let scenes_box = GtkBox::new(Orientation::Vertical, 6);
    scenes_page.append(&scenes_box);
    scenes_scroll.set_child(Some(&scenes_page));
    notebook.append_page(&scenes_scroll, Some(&Label::new(Some("Cenas"))));

    let (ui_tx, ui_rx) = std_mpsc::channel::<UiMsg>();

    let state = Rc::new(RefCell::new(GuiState {
        socket: socket.clone(),
        ui_tx: ui_tx.clone(),
        updating: Rc::new(Cell::new(false)),
        refresh_scheduled: Rc::new(Cell::new(false)),
        status_label: status_label.clone(),
        status_dot: status_dot.clone(),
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
    }));

    // Header actions
    {
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        save_btn.connect_clicked(move |_| {
            spawn_rpc(socket.clone(), "scene.save", json!({}), ui_tx.clone());
        });
    }
    {
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        start_btn.connect_clicked(move |_| {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "start", "soberano-audiod.service"])
                .spawn();
            let socket = socket.clone();
            let ui_tx = ui_tx.clone();
            glib::timeout_add_local_once(Duration::from_millis(1200), move || {
                refresh_async(socket.clone(), ui_tx.clone());
            });
        });
    }
    {
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        let id_entry = id_entry.clone();
        let name_entry = name_entry.clone();
        create_btn.connect_clicked(move |_| {
            let id = id_entry.text().trim().to_string();
            if id.is_empty() {
                return;
            }
            let name = name_entry.text().trim().to_string();
            let mut params = json!({ "id": id });
            if !name.is_empty() {
                params["name"] = json!(name);
            }
            id_entry.set_text("");
            name_entry.set_text("");
            spawn_rpc(socket.clone(), "channel.create", params, ui_tx.clone());
        });
    }
    {
        let socket = socket.clone();
        let ui_tx = ui_tx.clone();
        let new_scene_entry = new_scene_entry.clone();
        save_as_btn.connect_clicked(move |_| {
            let id = new_scene_entry.text().trim().to_string();
            if id.is_empty() {
                return;
            }
            new_scene_entry.set_text("");
            spawn_rpc(
                socket.clone(),
                "scene.save",
                json!({ "id": id, "name": id }),
                ui_tx.clone(),
            );
        });
    }

    // Background watcher feeds UiMsg::Refresh on every state.changed notification.
    spawn_event_watcher(socket.clone(), ui_tx.clone());

    // Main-thread pump: drains background messages and applies them to GTK widgets.
    {
        let weak = Rc::downgrade(&state);
        let state = state.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            while let Ok(msg) = ui_rx.try_recv() {
                match msg {
                    UiMsg::Refresh => schedule_refresh(&weak),
                    UiMsg::Data(status, devices, streams, scenes) => {
                        apply_data(&state, status, devices, streams, scenes);
                    }
                    UiMsg::Offline(e) => apply_offline(&state, &e),
                }
            }
            glib::ControlFlow::Continue
        });
    }

    refresh_async(socket, ui_tx);
    // *GTK4 does not map an ApplicationWindow automatically; without present() the
    //  process stays alive in the main loop with no visible window.*
    window.present();
}

pub fn run(socket: PathBuf) -> anyhow::Result<()> {
    let app = Application::builder().application_id(APP_ID).build();
    let sock = socket.clone();
    app.connect_activate(move |app| {
        build_ui(app, sock.clone());
    });
    // Ignore our own CLI arguments (`gui`, `--socket ...`): GApplication would otherwise
    // reject them as unknown options.
    app.run_with_args::<&str>(&[]);
    Ok(())
}
