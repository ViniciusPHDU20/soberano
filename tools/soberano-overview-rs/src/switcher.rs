//! Visual Alt+Tab Window Switcher overlay for `soberano-overview-rs --switcher`.
//! Sorted by Hyprland MRU (`focusHistoryID`), rendered with live `ext-image-copy-capture`
//! thumbnails and full 48-theme morphing via `soberano-theme-style`.

use crate::capture::{Capturer, Preview};
use crate::{focus_window, hypr_json, icon_for};
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, CssProvider, EventControllerKey, GestureClick, Label,
    Orientation, Picture, PolicyType, ScrolledWindow, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use soberano_theme_style::{load_matugen_gtk_css, ThemeUiStyle};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const SWITCHER_APP_ID: &str = "org.soberano.switcher";

#[derive(Clone, Debug)]
struct SwitchWindow {
    address: String,
    class: String,
    title: String,
    workspace_name: String,
    focus_history_id: i64,
}

fn switcher_socket_path() -> PathBuf {
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime).join("soberano-switcher.sock")
}

fn send_step_if_running(reverse: bool) -> bool {
    if let Ok(mut stream) = UnixStream::connect(switcher_socket_path()) {
        let msg = if reverse { b"prev\n" } else { b"next\n" };
        let _ = stream.write_all(msg);
        let _ = stream.flush();
        return true;
    }
    false
}

fn query_mru_windows() -> Vec<SwitchWindow> {
    let Some(val) = hypr_json("j/clients") else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut wins: Vec<SwitchWindow> = arr
        .iter()
        .filter_map(|c| {
            let mapped = c.get("mapped").and_then(|v| v.as_bool()).unwrap_or(true);
            let ws_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            if !mapped || ws_id <= 0 {
                return None;
            }
            let address = c.get("address")?.as_str()?.to_string();
            let class = c
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = c
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let ws_name = c
                .get("workspace")
                .and_then(|w| w.get("name"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| ws_id.to_string());
            let focus_history_id = c
                .get("focusHistoryID")
                .and_then(|v| v.as_i64())
                .unwrap_or(999);
            Some(SwitchWindow {
                address,
                class,
                title,
                workspace_name: ws_name,
                focus_history_id,
            })
        })
        .collect();

    wins.sort_by(|a, b| {
        a.focus_history_id
            .cmp(&b.focus_history_id)
            .then_with(|| a.address.cmp(&b.address))
    });
    wins
}

fn build_css() -> String {
    let st = ThemeUiStyle::active();
    let colors = load_matugen_gtk_css();
    let texture = st.texture_css(".switcher-shell", ".switcher-card");
    let resets = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");

    let border_col = if st.neutral_shell_border {
        format!("alpha(@window_fg_color, {:.2})", st.shell_border_alpha)
    } else {
        format!("alpha(@accent_color, {:.2})", st.shell_border_alpha)
    };
    let shell_bg = format!("alpha(@window_bg_color, {:.2})", st.shell_bg_alpha);
    let bw = st.shell_bw;
    let shell_r = st.shell_radius;
    let card_r = st.card_radius;
    let pill_r = st.pill_radius;
    let thumb_r = st.thumb_radius;
    let font = st.font_family;
    let ls = st.letter_spacing;

    format!(
        "{colors}\n\
        window, window.background {{ background-color: transparent; }}\n\
        .switcher-backdrop {{ background-color: rgba(0, 0, 0, 0.34); }}\n\
        .switcher-shell {{\n\
            background-color: {shell_bg};\n\
            border: {bw}px solid {border_col};\n\
            border-radius: {shell_r}px;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            padding: 16px 18px;\n\
        }}\n\
        .switcher-card {{\n\
            background-color: alpha(@card_bg_color, 0.56);\n\
            border: 2px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: 8px;\n\
            min-width: 214px;\n\
        }}\n\
        .switcher-card:hover {{\n\
            background-color: alpha(@accent_color, 0.14);\n\
            border-color: alpha(@accent_color, 0.48);\n\
        }}\n\
        .switcher-card.selected {{\n\
            background-color: alpha(@accent_color, 0.24);\n\
            border: 2px solid @accent_color;\n\
        }}\n\
        .switcher-thumb-box {{\n\
            background-color: alpha(@window_bg_color, 0.72);\n\
            border-radius: {thumb_r}px;\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            min-width: 196px;\n\
            min-height: 112px;\n\
        }}\n\
        .switcher-card-title {{\n\
            color: @window_fg_color;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        .switcher-ws-badge {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.42);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 1px 7px;\n\
            font-size: 10px;\n\
            font-weight: 800;\n\
        }}\n\
        .switcher-active-title {{\n\
            color: @window_fg_color;\n\
            font-size: 14px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .switcher-hint {{\n\
            color: alpha(@window_fg_color, 0.60);\n\
            font-size: 11px;\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

fn spawn_preview_thread(
    windows: Vec<SwitchWindow>,
) -> mpsc::Receiver<(String, Preview)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(mut capturer) = Capturer::new() else {
            return;
        };
        let toplevels = capturer.toplevels();
        for w in windows {
            let matched = toplevels.iter().find(|t| {
                (!w.title.is_empty() && t.title == w.title)
                    || (!w.class.is_empty() && t.app_id.eq_ignore_ascii_case(&w.class))
            });
            if let Some(tl) = matched {
                if let Some(prev) = capturer.capture(&tl.identifier, 196, 112) {
                    if tx.send((w.address.clone(), prev)).is_err() {
                        break;
                    }
                }
            }
        }
    });
    rx
}

pub fn run(reverse: bool) {
    if env::var_os("GSK_RENDERER").is_none() {
        env::set_var("GSK_RENDERER", "cairo");
    }
    if env::var_os("GDK_DISABLE").is_none() {
        env::set_var("GDK_DISABLE", "vulkan,gl,dmabuf");
    }
    if env::var_os("GTK_A11Y").is_none() {
        env::set_var("GTK_A11Y", "none");
    }
    env::remove_var("__GLX_VENDOR_LIBRARY_NAME");

    if send_step_if_running(reverse) {
        return;
    }

    let windows = query_mru_windows();
    if windows.is_empty() {
        return;
    }
    if windows.len() == 1 {
        focus_window(&windows[0].address);
        return;
    }

    let windows_rc = Rc::new(windows);
    let app = Application::builder()
        .application_id(SWITCHER_APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let sock_guard: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let sock_act = Rc::clone(&sock_guard);

    app.connect_activate(move |app| {
        build_switcher_ui(app, Rc::clone(&windows_rc), reverse, Rc::clone(&sock_act));
    });
    app.run_with_args::<&str>(&[]);

    let p = sock_guard.borrow_mut().take();
    if let Some(p) = p {
        let _ = fs::remove_file(p);
    }
}

fn build_switcher_ui(
    app: &Application,
    windows: Rc<Vec<SwitchWindow>>,
    reverse: bool,
    sock_guard: Rc<RefCell<Option<PathBuf>>>,
) {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
    let css = build_css();
    let provider = CssProvider::new();
    provider.load_from_string(&css);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let win = Window::builder()
        .application(app)
        .title("Soberano Switcher")
        .decorated(false)
        .resizable(true)
        .build();
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-switcher"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("switcher-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);

    let shell = GtkBox::new(Orientation::Vertical, 12);
    shell.add_css_class("switcher-shell");
    shell.set_halign(Align::Center);
    shell.set_valign(Align::Center);
    shell.set_vexpand(true);

    let bg_click = GestureClick::new();
    let app_bg = app.clone();
    let shell_ref = shell.clone();
    let backdrop_ref = backdrop.clone();
    bg_click.connect_released(move |_, _, x, y| {
        let inside = shell_ref
            .compute_bounds(&backdrop_ref)
            .map(|b| {
                x >= b.x() as f64
                    && y >= b.y() as f64
                    && x <= (b.x() + b.width()) as f64
                    && y <= (b.y() + b.height()) as f64
            })
            .unwrap_or(false);
        if !inside {
            app_bg.quit();
        }
    });
    backdrop.add_controller(bg_click);

    let strip = GtkBox::new(Orientation::Horizontal, 10);
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Automatic)
        .vscrollbar_policy(PolicyType::Never)
        .max_content_width(1260)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .child(&strip)
        .build();

    let active_title_lbl = Label::new(None);
    active_title_lbl.add_css_class("switcher-active-title");
    active_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    active_title_lbl.set_max_width_chars(76);

    let hint_lbl = Label::new(Some(
        "Solte Alt ou pressione Enter para alternar  •  Tab / Setas navegam  •  Esc cancela",
    ));
    hint_lbl.add_css_class("switcher-hint");

    let initial_idx = if reverse {
        windows.len() - 1
    } else {
        1.min(windows.len() - 1)
    };
    let selected = Rc::new(Cell::new(initial_idx));
    let card_boxes: Rc<RefCell<Vec<GtkBox>>> = Rc::new(RefCell::new(Vec::new()));
    let thumb_slots: Rc<RefCell<HashMap<String, GtkBox>>> = Rc::new(RefCell::new(HashMap::new()));

    for (idx, w) in windows.iter().enumerate() {
        let card = GtkBox::new(Orientation::Vertical, 6);
        card.add_css_class("switcher-card");

        // Header row: icon + ws badge
        let top = GtkBox::new(Orientation::Horizontal, 6);
        let ico = icon_for(&w.class.to_lowercase(), 18);
        let cls_lbl = Label::new(Some(if w.class.is_empty() { "Janela" } else { &w.class }));
        cls_lbl.add_css_class("switcher-card-title");
        cls_lbl.set_halign(Align::Start);
        cls_lbl.set_hexpand(true);
        cls_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        cls_lbl.set_max_width_chars(18);

        let ws_badge = Label::new(Some(&format!("WS {}", w.workspace_name)));
        ws_badge.add_css_class("switcher-ws-badge");
        top.append(&ico);
        top.append(&cls_lbl);
        top.append(&ws_badge);
        card.append(&top);

        // Live preview slot (shows big app icon until capture frame arrives)
        let thumb_box = GtkBox::new(Orientation::Vertical, 0);
        thumb_box.add_css_class("switcher-thumb-box");
        thumb_box.set_halign(Align::Center);
        thumb_box.set_valign(Align::Center);
        let fallback_ico = icon_for(&w.class.to_lowercase(), 48);
        fallback_ico.set_vexpand(true);
        fallback_ico.set_halign(Align::Center);
        fallback_ico.set_valign(Align::Center);
        thumb_box.append(&fallback_ico);
        card.append(&thumb_box);
        thumb_slots
            .borrow_mut()
            .insert(w.address.clone(), thumb_box);

        let title_lbl = Label::new(Some(if w.title.is_empty() { &w.class } else { &w.title }));
        title_lbl.add_css_class("switcher-hint");
        title_lbl.set_halign(Align::Start);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.set_max_width_chars(24);
        card.append(&title_lbl);

        // Click to commit immediately
        let click = GestureClick::new();
        let addr = w.address.clone();
        let app_c = app.clone();
        click.connect_released(move |_, _, _, _| {
            focus_window(&addr);
            app_c.quit();
        });
        card.add_controller(click);

        strip.append(&card);
        card_boxes.borrow_mut().push(card);
        let _ = idx;
    }

    shell.append(&scroll);
    shell.append(&active_title_lbl);
    shell.append(&hint_lbl);
    backdrop.append(&shell);
    win.set_child(Some(&backdrop));

    let refresh_selection: Rc<dyn Fn()> = {
        let selected = Rc::clone(&selected);
        let card_boxes = Rc::clone(&card_boxes);
        let windows = Rc::clone(&windows);
        let active_title_lbl = active_title_lbl.clone();
        Rc::new(move || {
            let idx = selected.get();
            for (i, card) in card_boxes.borrow().iter().enumerate() {
                if i == idx {
                    card.add_css_class("selected");
                } else {
                    card.remove_css_class("selected");
                }
            }
            if let Some(w) = windows.get(idx) {
                let t = if w.title.is_empty() {
                    w.class.clone()
                } else {
                    format!("{}  —  {}", w.title, w.class)
                };
                active_title_lbl.set_text(&t);
            }
        })
    };
    refresh_selection();

    let step_sel: Rc<dyn Fn(isize)> = {
        let selected = Rc::clone(&selected);
        let len = windows.len() as isize;
        let refresh = Rc::clone(&refresh_selection);
        Rc::new(move |delta: isize| {
            let cur = selected.get() as isize;
            let next = (cur + delta).rem_euclid(len) as usize;
            selected.set(next);
            refresh();
        })
    };

    let commit_and_quit: Rc<dyn Fn()> = {
        let selected = Rc::clone(&selected);
        let windows = Rc::clone(&windows);
        let app = app.clone();
        Rc::new(move || {
            if let Some(w) = windows.get(selected.get()) {
                focus_window(&w.address);
            }
            app.quit();
        })
    };

    // Listen on Unix socket for repeated Alt+Tab calls from Hyprland
    let path = switcher_socket_path();
    let _ = fs::remove_file(&path);
    if let Ok(listener) = UnixListener::bind(&path) {
        let _ = listener.set_nonblocking(true);
        *sock_guard.borrow_mut() = Some(path.clone());
        let step_sock = Rc::clone(&step_sel);
        let win_weak = win.downgrade();
        glib::timeout_add_local(Duration::from_millis(20), move || {
            if win_weak.upgrade().is_none() {
                let _ = fs::remove_file(&path);
                return glib::ControlFlow::Break;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut buf = [0u8; 32];
                    if let Ok(n) = stream.read(&mut buf) {
                        let cmd = String::from_utf8_lossy(&buf[..n]);
                        if cmd.trim() == "prev" {
                            step_sock(-1);
                        } else {
                            step_sock(1);
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return glib::ControlFlow::Break,
            }
            glib::ControlFlow::Continue
        });
    }

    // Async live window capture thumbnails
    let prev_rx = spawn_preview_thread((*windows).clone());
    {
        let thumb_slots = Rc::clone(&thumb_slots);
        let win_weak = win.downgrade();
        glib::timeout_add_local(Duration::from_millis(25), move || {
            if win_weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            while let Ok((addr, prev)) = prev_rx.try_recv() {
                if let Some(slot) = thumb_slots.borrow().get(&addr) {
                    let bytes = glib::Bytes::from_owned(prev.bytes);
                    let tex = gdk::MemoryTexture::new(
                        prev.width,
                        prev.height,
                        gdk::MemoryFormat::B8g8r8a8Premultiplied,
                        &bytes,
                        (prev.width * 4) as usize,
                    );
                    let pic = Picture::for_paintable(&tex);
                    pic.set_size_request(196, 112);
                    pic.set_can_shrink(true);
                    while let Some(ch) = slot.first_child() {
                        slot.remove(&ch);
                    }
                    slot.append(&pic);
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Keyboard controller: Tab/Arrows navigate, Alt release or Enter commits, Esc cancels
    let keys = EventControllerKey::new();
    {
        let step = Rc::clone(&step_sel);
        let commit = Rc::clone(&commit_and_quit);
        let app = app.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                gdk::Key::Escape => {
                    app.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    commit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Tab => {
                    step(if shift { -1 } else { 1 });
                    return glib::Propagation::Stop;
                }
                gdk::Key::ISO_Left_Tab | gdk::Key::Left | gdk::Key::Up => {
                    step(-1);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Right | gdk::Key::Down => {
                    step(1);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    {
        let commit = Rc::clone(&commit_and_quit);
        keys.connect_key_released(move |_, key, _, _| {
            if matches!(
                key,
                gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::Meta_L | gdk::Key::Meta_R
            ) {
                commit();
            }
        });
    }
    win.add_controller(keys);

    win.present();
}
