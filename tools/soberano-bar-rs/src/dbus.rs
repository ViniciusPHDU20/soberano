//! Headless GIO D-Bus services & clients (0 GTK4, 0 GPU FDs):
//! - `org.freedesktop.Notifications` server (toasts + history + DND)
//! - `org.kde.StatusNotifierWatcher` server + `StatusNotifierItem` + `DBusMenu` client (Systray)
//! - `org.mpris.MediaPlayer2.*` client (Media playback info & controls)
//! - `org.freedesktop.NetworkManager` system-bus status probe.

use crate::backends::{hypr_find_tray_window, hypr_focus_window_addr, TrayWindowMatch};
use crate::state::{ActivePopup, NotificationItem, ShellState, TrayItem, TrayMenuEntry, TrayPixmap};
use chrono::Local;
use gio::prelude::*;
use glib::variant::{DictEntry, FromVariant, ToVariant, Variant};
use smithay_client_toolkit::reexports::calloop::ping::Ping;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum DbusCmd {
    TrayActivate { key: String, x: i32, y: i32, mon: String },
    TrayFetchMenu { key: String, x: i32, mon: String },
    TrayMenuClick { key: String, menu_id: i32 },
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    CloseNotification { id: u32, reason: u32 },
}

/// Thread-safe handle that queues `DbusCmd` and immediately wakes the GLib D-Bus loop
/// (0 ms polling latency, zero idle timer wakeups).
#[derive(Clone)]
pub struct DbusHandle {
    queue: Arc<Mutex<VecDeque<DbusCmd>>>,
    drain_cb: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>,
}

impl DbusHandle {
    pub fn send(&self, cmd: DbusCmd) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(cmd);
        }
        if let Ok(guard) = self.drain_cb.lock() {
            if let Some(ref wake) = *guard {
                wake();
            }
        }
    }
}

const NOTIF_INTROSPECTION_XML: &str = r#"
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities">
      <arg type="as" name="capabilities" direction="out"/>
    </method>
    <method name="Notify">
      <arg type="s" name="app_name" direction="in"/>
      <arg type="u" name="replaces_id" direction="in"/>
      <arg type="s" name="app_icon" direction="in"/>
      <arg type="s" name="summary" direction="in"/>
      <arg type="s" name="body" direction="in"/>
      <arg type="as" name="actions" direction="in"/>
      <arg type="a{sv}" name="hints" direction="in"/>
      <arg type="i" name="expire_timeout" direction="in"/>
      <arg type="u" name="id" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg type="u" name="id" direction="in"/>
    </method>
    <method name="GetServerInformation">
      <arg type="s" name="name" direction="out"/>
      <arg type="s" name="vendor" direction="out"/>
      <arg type="s" name="version" direction="out"/>
      <arg type="s" name="spec_version" direction="out"/>
    </method>
    <signal name="NotificationClosed">
      <arg type="u" name="id"/>
      <arg type="u" name="reason"/>
    </signal>
    <signal name="ActionInvoked">
      <arg type="u" name="id"/>
      <arg type="s" name="action_key"/>
    </signal>
  </interface>
</node>
"#;

const SNW_INTROSPECTION_XML: &str = r#"
<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem">
      <arg type="s" name="service" direction="in"/>
    </method>
    <method name="RegisterStatusNotifierHost">
      <arg type="s" name="service" direction="in"/>
    </method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierItemUnregistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierHostRegistered"/>
  </interface>
</node>
"#;

/// Converts network-byte-order ARGB32 pixmap bytes (SNI `IconPixmap`) into
/// Cairo native-endian premultiplied `Format::ARgb32`.
pub fn argb_network_to_cairo_premul(width: i32, height: i32, raw: &[u8]) -> Option<TrayPixmap> {
    if width <= 0 || height <= 0 || width > 256 || height > 256 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if raw.len() != expected {
        return None;
    }
    let mut out = vec![0u8; expected];
    for (src, dst) in raw.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let a = src[0] as u32;
        let r = (src[1] as u32 * a + 127) / 255;
        let g = (src[2] as u32 * a + 127) / 255;
        let b = (src[3] as u32 * a + 127) / 255;
        let pixel: u32 = (a << 24) | (r << 16) | (g << 8) | b;
        dst.copy_from_slice(&pixel.to_ne_bytes());
    }
    Some(TrayPixmap {
        width,
        height,
        data: out,
    })
}

fn dbus_get_prop(
    conn: &gio::DBusConnection,
    bus: &str,
    path: &str,
    iface: &str,
    prop: &str,
) -> Option<Variant> {
    let res = conn
        .call_sync(
            Some(bus),
            path,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(iface, prop).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            400,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let inner = res.child_value(0);
    // Unwrap variant wrapper `(v)`
    inner.as_variant()
}

fn fetch_sni_item(conn: &gio::DBusConnection, bus: &str, path: &str) -> TrayItem {
    let iface = "org.kde.StatusNotifierItem";
    let id = dbus_get_prop(conn, bus, path, iface, "Id")
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_else(|| bus.to_string());
    let title = dbus_get_prop(conn, bus, path, iface, "Title")
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_else(|| id.clone());
    let icon_name = dbus_get_prop(conn, bus, path, iface, "IconName")
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_default();
    let icon_theme_path = dbus_get_prop(conn, bus, path, iface, "IconThemePath")
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_default();
    let menu_path = dbus_get_prop(conn, bus, path, iface, "Menu")
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_default();
    let item_is_menu = dbus_get_prop(conn, bus, path, iface, "ItemIsMenu")
        .and_then(|v| v.get::<bool>())
        .unwrap_or(false);

    let mut best_pixmap: Option<TrayPixmap> = None;
    if let Some(arr) = dbus_get_prop(conn, bus, path, iface, "IconPixmap") {
        let n = arr.n_children();
        let mut best_score = i32::MAX;
        for i in 0..n {
            let elem = arr.child_value(i);
            if elem.n_children() >= 3 {
                let w = elem.child_value(0).get::<i32>().unwrap_or(0);
                let h = elem.child_value(1).get::<i32>().unwrap_or(0);
                if let Some(bytes) = elem.child_value(2).fixed_array::<u8>().ok() {
                    let score = (w - 22).abs();
                    if score < best_score {
                        if let Some(px) = argb_network_to_cairo_premul(w, h, bytes) {
                            best_score = score;
                            best_pixmap = Some(px);
                        }
                    }
                }
            }
        }
    }

    TrayItem {
        key: format!("{bus}{path}"),
        bus_name: bus.to_string(),
        object_path: path.to_string(),
        id,
        title,
        icon_name,
        icon_theme_path,
        pixmap: best_pixmap,
        menu_path,
        item_is_menu,
    }
}

fn parse_dbusmenu_children(children: &Variant, depth: u8) -> Vec<TrayMenuEntry> {
    let mut out = Vec::new();
    let count = children.n_children().min(28);
    for i in 0..count {
        let Some(wrapped) = children.try_child_value(i) else {
            continue;
        };
        let Some(node) = wrapped.as_variant() else {
            continue;
        };
        if node.n_children() < 2 {
            continue;
        }
        let id = node.child_value(0).get::<i32>().unwrap_or(0);
        let props = node.child_value(1);
        let mut label = String::new();
        let mut enabled = true;
        let mut visible = true;
        let mut separator = false;
        let mut toggle_state = -1i32;

        for j in 0..props.n_children() {
            let Some(entry) = props.try_child_value(j) else {
                continue;
            };
            if entry.n_children() < 2 {
                continue;
            }
            let key = entry.child_value(0).get::<String>().unwrap_or_default();
            let Some(val) = entry.child_value(1).as_variant() else {
                continue;
            };
            match key.as_str() {
                "label" => {
                    label = val
                        .str()
                        .unwrap_or("")
                        .replace('_', "")
                        .trim()
                        .to_string();
                }
                "enabled" => enabled = val.get::<bool>().unwrap_or(true),
                "visible" => visible = val.get::<bool>().unwrap_or(true),
                "type" => separator = val.str() == Some("separator"),
                "toggle-state" => toggle_state = val.get::<i32>().unwrap_or(-1),
                _ => {}
            }
        }
        if !visible {
            continue;
        }
        let sub_children = if depth > 0 && node.n_children() >= 3 {
            parse_dbusmenu_children(&node.child_value(2), depth - 1)
        } else {
            Vec::new()
        };
        if separator || !label.is_empty() {
            out.push(TrayMenuEntry {
                id,
                label,
                enabled,
                separator,
                toggle_state,
                children: sub_children,
            });
        }
    }
    out
}

fn fetch_dbusmenu_entries(
    conn: &gio::DBusConnection,
    bus: &str,
    menu_path: &str,
) -> Vec<TrayMenuEntry> {
    // Notify Ayatana/Electron/Qt apps before querying layout so dynamic items populate
    let _ = conn.call_sync(
        Some(bus),
        menu_path,
        "com.canonical.dbusmenu",
        "AboutToShow",
        Some(&(0i32,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        350,
        gio::Cancellable::NONE,
    );
    let empty_props: Vec<&str> = Vec::new();
    let res = match conn.call_sync(
        Some(bus),
        menu_path,
        "com.canonical.dbusmenu",
        "GetLayout",
        Some(&(0i32, 2i32, empty_props).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        800,
        gio::Cancellable::NONE,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("soberano-bar-rs: GetLayout falhou em {bus}{menu_path}: {e}");
            return Vec::new();
        }
    };
    if res.n_children() < 2 {
        return Vec::new();
    }
    let root = res.child_value(1); // (ia{sv}av)
    if root.n_children() < 3 {
        return Vec::new();
    }
    parse_dbusmenu_children(&root.child_value(2), 1)
}

fn poll_mpris_once(conn: &gio::DBusConnection, state: &Arc<Mutex<ShellState>>, ping: &Ping) {
    let Ok(names_res) = conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "ListNames",
        None,
        None,
        gio::DBusCallFlags::NONE,
        400,
        gio::Cancellable::NONE,
    ) else {
        return;
    };
    let names: Vec<String> = Vec::<String>::from_variant(&names_res.child_value(0)).unwrap_or_default();
    let players: Vec<String> = names
        .into_iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect();

    let mut chosen: Option<(String, bool, String, String)> = None;
    for bus in players {
        let status = dbus_get_prop(
            conn,
            &bus,
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
            "PlaybackStatus",
        )
        .and_then(|v| v.str().map(|s| s.to_string()))
        .unwrap_or_default();
        let playing = status == "Playing";
        let mut title = String::new();
        let mut artist = String::new();
        if let Some(meta) = dbus_get_prop(
            conn,
            &bus,
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
            "Metadata",
        ) {
            for i in 0..meta.n_children() {
                let kv = meta.child_value(i);
                if kv.n_children() < 2 {
                    continue;
                }
                let k = kv.child_value(0).get::<String>().unwrap_or_default();
                let Some(val) = kv.child_value(1).as_variant() else {
                    continue;
                };
                if k == "xesam:title" {
                    title = val.str().unwrap_or("").to_string();
                } else if k == "xesam:artist" {
                    if let Some(arr) = Vec::<String>::from_variant(&val) {
                        artist = arr.join(", ");
                    } else if let Some(s) = val.str() {
                        artist = s.to_string();
                    }
                }
            }
        }
        if !title.is_empty() {
            if playing {
                chosen = Some((bus, true, title, artist));
                break;
            } else if chosen.is_none() {
                chosen = Some((bus, false, title, artist));
            }
        }
    }

    if let Ok(mut st) = state.lock() {
        let prev = (
            st.media.active,
            st.media.playing,
            st.media.title.clone(),
            st.media.artist.clone(),
        );
        if let Some((bus, playing, title, artist)) = chosen {
            st.media.active = true;
            st.media.playing = playing;
            st.media.title = title;
            st.media.artist = artist;
            st.media.player_bus = bus;
        } else {
            st.media.active = false;
            st.media.playing = false;
            st.media.title.clear();
            st.media.artist.clear();
            st.media.player_bus.clear();
        }
        let next = (
            st.media.active,
            st.media.playing,
            st.media.title.clone(),
            st.media.artist.clone(),
        );
        if prev != next {
            st.bump();
            drop(st);
            ping.ping();
        }
    }
}

pub fn spawn_dbus_runtime(state: Arc<Mutex<ShellState>>, ping: Ping) -> DbusHandle {
    let queue: Arc<Mutex<VecDeque<DbusCmd>>> = Arc::new(Mutex::new(VecDeque::new()));
    let drain_cb: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = Arc::new(Mutex::new(None));
    let handle = DbusHandle {
        queue: Arc::clone(&queue),
        drain_cb: Arc::clone(&drain_cb),
    };

    thread::spawn(move || {
        // Use the process default GLib MainContext since this thread owns the sole GLib loop;
        // ensures glib::idle_add_local_once / glib::timeout_add_local ALWAYS dispatch here!
        let ctx = glib::MainContext::default();
        let _ = ctx.with_thread_default(|| {
        let main_loop = glib::MainLoop::new(Some(&ctx), false);

        let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
            return;
        };

        // 1. Register org.freedesktop.Notifications server
        if let Ok(node) = gio::DBusNodeInfo::for_xml(NOTIF_INTROSPECTION_XML) {
            if let Some(iface) = node.lookup_interface("org.freedesktop.Notifications") {
                let st_n = Arc::clone(&state);
                let ping_n = ping.clone();
                let _ = conn.register_object("/org/freedesktop/Notifications", &iface)
                    .method_call(move |_conn, _sender, _path, _iface, method, params, inv| {
                        match method {
                            "GetCapabilities" => {
                                let caps: Vec<&str> = vec!["body", "actions", "persistence", "icon-static"];
                                inv.return_value(Some(&(caps,).to_variant()));
                            }
                            "GetServerInformation" => {
                                inv.return_value(Some(
                                    &("Soberano Shell", "Soberano", env!("CARGO_PKG_VERSION"), "1.2")
                                        .to_variant(),
                                ));
                            }
                            "CloseNotification" => {
                                let id = params.child_value(0).get::<u32>().unwrap_or(0);
                                if let Ok(mut st) = st_n.lock() {
                                    for n in &mut st.notifications {
                                        if n.id == id {
                                            n.toast_visible = false;
                                        }
                                    }
                                    st.bump();
                                }
                                ping_n.ping();
                                inv.return_value(None);
                            }
                            "Notify" => {
                                let app_name = params.child_value(0).get::<String>().unwrap_or_default();
                                let replaces_id = params.child_value(1).get::<u32>().unwrap_or(0);
                                let app_icon = params.child_value(2).get::<String>().unwrap_or_default();
                                let summary = params.child_value(3).get::<String>().unwrap_or_default();
                                let body = params.child_value(4).get::<String>().unwrap_or_default();
                                let raw_actions = Vec::<String>::from_variant(&params.child_value(5)).unwrap_or_default();
                                let mut actions = Vec::new();
                                for pair in raw_actions.chunks_exact(2) {
                                    actions.push((pair[0].clone(), pair[1].clone()));
                                }
                                let hints_v = params.child_value(6);
                                let mut urgency = 1u8;
                                for i in 0..hints_v.n_children() {
                                    let kv = hints_v.child_value(i);
                                    if kv.n_children() >= 2 && kv.child_value(0).get::<String>().as_deref() == Some("urgency") {
                                        if let Some(u) = kv.child_value(1).as_variant().and_then(|v| v.get::<u8>()) {
                                            urgency = u;
                                        }
                                    }
                                }
                                let timeout_ms = params.child_value(7).get::<i32>().unwrap_or(-1);

                                let assigned_id = if let Ok(mut st) = st_n.lock() {
                                    let id = if replaces_id > 0 {
                                        replaces_id
                                    } else {
                                        let next = st.next_notif_id;
                                        st.next_notif_id = st.next_notif_id.wrapping_add(1).max(1);
                                        next
                                    };
                                    let exp = if timeout_ms == 0 {
                                        0
                                    } else if timeout_ms > 0 {
                                        (timeout_ms as u64).clamp(1200, 15000)
                                    } else {
                                        st.config.notif.popup_duration_ms
                                    };
                                    let toast_visible = !st.dnd;
                                    st.notifications.retain(|n| n.id != id);
                                    st.notifications.push_front(NotificationItem {
                                        id,
                                        app_name,
                                        app_icon,
                                        summary,
                                        body,
                                        urgency,
                                        actions,
                                        created_at: Instant::now(),
                                        timestamp_hm: Local::now().format("%H:%M").to_string(),
                                        expire_ms: exp,
                                        toast_visible,
                                        read: false,
                                    });
                                    while st.notifications.len() > 40 {
                                        st.notifications.pop_back();
                                    }
                                    st.bump();
                                    id
                                } else {
                                    1
                                };
                                ping_n.ping();
                                inv.return_value(Some(&(assigned_id,).to_variant()));
                            }
                            _ => inv.return_value(None),
                        }
                    })
                    .build();

                let _ = gio::bus_own_name_on_connection(
                    &conn,
                    "org.freedesktop.Notifications",
                    gio::BusNameOwnerFlags::ALLOW_REPLACEMENT | gio::BusNameOwnerFlags::REPLACE,
                    |_, _| {},
                    |_, _| {},
                );
            }
        }

        // 2. Register org.kde.StatusNotifierWatcher server (Systray)
        let tray_registry: Arc<Mutex<HashMap<String, (String, String)>>> =
            Arc::new(Mutex::new(HashMap::new()));

        if let Ok(node) = gio::DBusNodeInfo::for_xml(SNW_INTROSPECTION_XML) {
            if let Some(iface) = node.lookup_interface("org.kde.StatusNotifierWatcher") {
                let reg_m = Arc::clone(&tray_registry);
                let reg_p = Arc::clone(&tray_registry);
                let st_t = Arc::clone(&state);
                let ping_t = ping.clone();
                let conn_t = conn.clone();

                let _ = conn.register_object("/StatusNotifierWatcher", &iface)
                    .method_call(move |_c, sender, _path, _iface, method, params, inv| {
                        match method {
                            "RegisterStatusNotifierItem" => {
                                let svc = params.child_value(0).get::<String>().unwrap_or_default();
                                let (bus, obj_path) = if svc.starts_with('/') {
                                    (sender.map(|s| s.to_string()).unwrap_or_default(), svc)
                                } else {
                                    (svc, "/StatusNotifierItem".to_string())
                                };
                                // CRITICAL: reply BEFORE querying the peer's Properties so synchronous
                                // Ayatana/Electron/Qt/Discord registrants never deadlock on D-Bus!
                                inv.return_value(None);
                                if !bus.is_empty() {
                                    let key = format!("{bus}{obj_path}");
                                    if let Ok(mut reg) = reg_m.lock() {
                                        reg.insert(key.clone(), (bus.clone(), obj_path.clone()));
                                    }
                                    let _ = conn_t.emit_signal(
                                        None,
                                        "/StatusNotifierWatcher",
                                        "org.kde.StatusNotifierWatcher",
                                        "StatusNotifierItemRegistered",
                                        Some(&(key,).to_variant()),
                                    );
                                    let conn_f = conn_t.clone();
                                    let st_f = Arc::clone(&st_t);
                                    let ping_f = ping_t.clone();
                                    glib::MainContext::default().invoke(move || {
                                        let item = fetch_sni_item(&conn_f, &bus, &obj_path);
                                        if let Ok(mut st) = st_f.lock() {
                                            st.tray_items.retain(|i| i.key != item.key);
                                            st.tray_items.push(item);
                                            st.bump();
                                        }
                                        ping_f.ping();
                                    });
                                }
                            }
                            "RegisterStatusNotifierHost" => {
                                inv.return_value(None);
                            }
                            _ => inv.return_value(None),
                        }
                    })
                    .property(move |_c, _sender, _path, _iface, prop| match prop {
                        "RegisteredStatusNotifierItems" => {
                            let items: Vec<String> = reg_p
                                .lock()
                                .map(|r| r.keys().cloned().collect())
                                .unwrap_or_default();
                            items.to_variant()
                        }
                        "IsStatusNotifierHostRegistered" => true.to_variant(),
                        "ProtocolVersion" => 0i32.to_variant(),
                        _ => "".to_variant(),
                    })
                    .build();

                let _ = gio::bus_own_name_on_connection(
                    &conn,
                    "org.kde.StatusNotifierWatcher",
                    gio::BusNameOwnerFlags::ALLOW_REPLACEMENT | gio::BusNameOwnerFlags::REPLACE,
                    |_, _| {},
                    |_, _| {},
                );
            }
        }

        // Live SNI updates (NewIcon / NewTitle / NewAttentionIcon / NewStatus)
        {
            let reg_u = Arc::clone(&tray_registry);
            let st_u = Arc::clone(&state);
            let ping_u = ping.clone();
            let conn_u = conn.clone();
            #[allow(deprecated)]
            let _ = conn.signal_subscribe(
                None,
                Some("org.kde.StatusNotifierItem"),
                None,
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_c, sender, path, _iface, sig, _params| {
                    if !matches!(
                        sig,
                        "NewIcon" | "NewTitle" | "NewAttentionIcon" | "NewStatus" | "NewToolTip"
                    ) {
                        return;
                    }
                    let snd = sender;
                    if snd.is_empty() {
                        return;
                    }
                    let target = reg_u.lock().ok().and_then(|r| {
                        r.values()
                            .find(|(b, p)| (b == snd || p == path) && p == path)
                            .cloned()
                    });
                    if let Some((bus, obj_path)) = target {
                        let conn_f = conn_u.clone();
                        let st_f = Arc::clone(&st_u);
                        let ping_f = ping_u.clone();
                        glib::MainContext::default().invoke(move || {
                            let item = fetch_sni_item(&conn_f, &bus, &obj_path);
                            if let Ok(mut st) = st_f.lock() {
                                if let Some(slot) = st.tray_items.iter_mut().find(|i| i.key == item.key) {
                                    *slot = item;
                                    st.bump();
                                }
                            }
                            ping_f.ping();
                        });
                    }
                },
            );
        }

        // Remove tray items automatically when their owner disconnects from D-Bus
        {
            let reg_d = Arc::clone(&tray_registry);
            let st_d = Arc::clone(&state);
            let ping_d = ping.clone();
            #[allow(deprecated)]
            let _ = conn.signal_subscribe(
                Some("org.freedesktop.DBus"),
                Some("org.freedesktop.DBus"),
                Some("NameOwnerChanged"),
                Some("/org/freedesktop/DBus"),
                None,
                gio::DBusSignalFlags::NONE,
                move |_c, _sender, _path, _iface, _sig, params| {
                    let name = params.child_value(0).get::<String>().unwrap_or_default();
                    let new_owner = params.child_value(2).get::<String>().unwrap_or_default();
                    if new_owner.is_empty() && !name.is_empty() {
                        let mut removed = false;
                        if let Ok(mut reg) = reg_d.lock() {
                            let before = reg.len();
                            reg.retain(|_, (b, _)| b != &name);
                            removed = reg.len() != before;
                        }
                        if removed {
                            if let Ok(mut st) = st_d.lock() {
                                st.tray_items.retain(|i| i.bus_name != name);
                                st.bump();
                            }
                            ping_d.ping();
                        }
                    }
                },
            );
        }

        // Instant event-driven command drainer on the D-Bus GLib loop (0 ms wake latency)
        let conn_cmd = conn.clone();
        let st_cmd = Arc::clone(&state);
        let ping_cmd = ping.clone();
        let queue_cmd = Arc::clone(&queue);
        let drain_fn = move || {
            let mut cmds = Vec::new();
            if let Ok(mut q) = queue_cmd.lock() {
                while let Some(c) = q.pop_front() {
                    cmds.push(c);
                }
            }
            for cmd in cmds {
                handle_dbus_cmd(&conn_cmd, &st_cmd, &ping_cmd, cmd);
            }
        };
        let drain_rc = std::rc::Rc::new(drain_fn);
        let wake_conn = conn.clone();
        let wake_st = Arc::clone(&state);
        let wake_ping = ping.clone();
        let wake_q = Arc::clone(&queue);
        if let Ok(mut cb_slot) = drain_cb.lock() {
            *cb_slot = Some(Box::new(move || {
                let c = wake_conn.clone();
                let s = Arc::clone(&wake_st);
                let p = wake_ping.clone();
                let q = Arc::clone(&wake_q);
                glib::MainContext::default().invoke(move || {
                    let mut cmds = Vec::new();
                    if let Ok(mut g) = q.lock() {
                        while let Some(cmd) = g.pop_front() {
                            cmds.push(cmd);
                        }
                    }
                    for cmd in cmds {
                        handle_dbus_cmd(&c, &s, &p, cmd);
                    }
                });
            }));
        }
        // Drain any commands queued before the GLib loop finished starting
        drain_rc();

        // Low-overhead periodic MPRIS2 poll (1.5 s)
        let conn_loop = conn.clone();
        let st_loop = Arc::clone(&state);
        let ping_loop = ping.clone();
        glib::timeout_add_local(Duration::from_millis(1500), move || {
            poll_mpris_once(&conn_loop, &st_loop, &ping_loop);
            glib::ControlFlow::Continue
        });

        let _ = DictEntry::<String, Variant>::static_variant_type();
        main_loop.run();
        });
    });

    handle
}

fn open_tray_menu_atomic(
    conn: &gio::DBusConnection,
    state: &Arc<Mutex<ShellState>>,
    ping: &Ping,
    it: &TrayItem,
    x: i32,
    mon: String,
    allow_context_fallback: bool,
) {
    let entries = if !it.menu_path.is_empty() {
        fetch_dbusmenu_entries(conn, &it.bus_name, &it.menu_path)
    } else {
        Vec::new()
    };
    if !entries.is_empty() {
        if let Ok(mut st) = state.lock() {
            st.tray_menu_entries = entries;
            st.popup_anchor_x = x;
            if !mon.is_empty() {
                st.popup_monitor = mon;
            }
            st.hover_popup_action = None;
            st.popup = ActivePopup::TrayMenu {
                item_key: it.key.clone(),
                x,
                submenu_id: None,
            };
            st.bump();
        }
        ping.ping();
    } else if allow_context_fallback {
        let _ = conn.call_sync(
            Some(&it.bus_name),
            &it.object_path,
            "org.kde.StatusNotifierItem",
            "ContextMenu",
            Some(&(x, 0i32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            400,
            gio::Cancellable::NONE,
        );
    }
}

fn handle_dbus_cmd(
    conn: &gio::DBusConnection,
    state: &Arc<Mutex<ShellState>>,
    ping: &Ping,
    cmd: DbusCmd,
) {
    match cmd {
        DbusCmd::TrayActivate { key, x, y, mon } => {
            let target = state
                .lock()
                .ok()
                .and_then(|s| s.tray_items.iter().find(|i| i.key == key).cloned());
            let Some(it) = target else { return };

            // Ayatana / menu-only indicators (Warp, Sunbird, nm-applet) open their DBusMenu on left-click
            let is_ayatana_menu = it.item_is_menu
                || (it.object_path.contains("/org/ayatana/") && !it.menu_path.is_empty());
            if is_ayatana_menu {
                let already_same = state.lock().ok().is_some_and(|st| {
                    matches!(&st.popup, ActivePopup::TrayMenu { item_key, .. } if item_key == &key)
                });
                if already_same {
                    if let Ok(mut st) = state.lock() {
                        st.popup = ActivePopup::None;
                        st.hover_popup_action = None;
                        st.bump();
                    }
                    ping.ping();
                } else {
                    open_tray_menu_atomic(conn, state, ping, &it, x, mon, false);
                }
                return;
            }

            // Standard SNI app (Discord, Steam, Telegram, OBS): inspect Hyprland window first so
            // left-clicking an unfocused window on another workspace reliably jumps & focuses it.
            let win_match = hypr_find_tray_window(&it.id, &it.title);
            let res = conn.call_sync(
                Some(&it.bus_name),
                &it.object_path,
                "org.kde.StatusNotifierItem",
                "Activate",
                Some(&(x, y).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                400,
                gio::Cancellable::NONE,
            );
            if res.is_err() && !it.menu_path.is_empty() {
                open_tray_menu_atomic(conn, state, ping, &it, x, mon, false);
            } else if let TrayWindowMatch::Unfocused(addr) = win_match {
                hypr_focus_window_addr(&addr);
            }
        }
        DbusCmd::TrayFetchMenu { key, x, mon } => {
            let target = state
                .lock()
                .ok()
                .and_then(|s| s.tray_items.iter().find(|i| i.key == key).cloned());
            if let Some(it) = target {
                open_tray_menu_atomic(conn, state, ping, &it, x, mon, true);
            }
        }
        DbusCmd::TrayMenuClick { key, menu_id } => {
            let target = state
                .lock()
                .ok()
                .and_then(|s| s.tray_items.iter().find(|i| i.key == key).cloned());
            if let Some(it) = target {
                if !it.menu_path.is_empty() {
                    let dummy_data = "".to_variant();
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| (d.as_secs() & 0xFFFF_FFFF) as u32)
                        .unwrap_or(0);
                    let res = conn.call_sync(
                        Some(&it.bus_name),
                        &it.menu_path,
                        "com.canonical.dbusmenu",
                        "Event",
                        Some(&(menu_id, "clicked", dummy_data, ts).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        500,
                        gio::Cancellable::NONE,
                    );
                    if let Err(e) = res {
                        eprintln!(
                            "soberano-bar-rs: DBusMenu Event({menu_id}) falhou em {}{}: {e}",
                            it.bus_name, it.menu_path
                        );
                    }
                }
            }
        }
        DbusCmd::MediaPlayPause | DbusCmd::MediaNext | DbusCmd::MediaPrev => {
            let bus = state
                .lock()
                .ok()
                .map(|s| s.media.player_bus.clone())
                .unwrap_or_default();
            if !bus.is_empty() {
                let m = match cmd {
                    DbusCmd::MediaPlayPause => "PlayPause",
                    DbusCmd::MediaNext => "Next",
                    _ => "Previous",
                };
                let _ = conn.call_sync(
                    Some(&bus),
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                    m,
                    None,
                    None,
                    gio::DBusCallFlags::NONE,
                    400,
                    gio::Cancellable::NONE,
                );
                poll_mpris_once(conn, state, ping);
            }
        }
        DbusCmd::CloseNotification { id, reason } => {
            let _ = conn.emit_signal(
                None,
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                "NotificationClosed",
                Some(&(id, reason).to_variant()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_sni_argb_network_to_premultiplied_cairo() {
        // 1x1 pixel: A=0x80 (128), R=0xFF, G=0x00, B=0x80
        let raw = [0x80u8, 0xFF, 0x00, 0x80];
        let px = argb_network_to_cairo_premul(1, 1, &raw).unwrap();
        let word = u32::from_ne_bytes([px.data[0], px.data[1], px.data[2], px.data[3]]);
        assert_eq!((word >> 24) & 0xFF, 0x80);
        assert_eq!((word >> 16) & 0xFF, 0x80); // 255 * 128 / 255 = 128
        assert_eq!((word >> 8) & 0xFF, 0x00);
        assert_eq!(word & 0xFF, 0x40); // 128 * 128 / 255 = 64
        assert!(argb_network_to_cairo_premul(0, 1, &[]).is_none());
    }

    #[test]
    fn dbusmenu_wire_signatures_match_canonical_spec() {
        let empty_props: Vec<&str> = Vec::new();
        let gl_params = (0i32, 2i32, empty_props).to_variant();
        assert_eq!(gl_params.type_().as_str(), "(iias)");

        let ev_params = (441i32, "clicked", "".to_variant(), 0u32).to_variant();
        assert_eq!(ev_params.type_().as_str(), "(isvu)");
    }
}
