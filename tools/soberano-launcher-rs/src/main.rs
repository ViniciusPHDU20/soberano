mod calc;
mod clipboard;
mod desktop;
mod style;

use calc::CalcResult;
use clipboard::{ClipEntry, ClipKind};
use desktop::{AppEntry, fuzzy_score};
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, Button, CssProvider, DrawingArea, Entry, EventControllerKey,
    FlowBox, FlowBoxChild, GestureClick, Image, Label, ListBox, ListBoxRow, Orientation, Overlay,
    Picture, PolicyType, ScrolledWindow, SelectionMode, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use soberano_theme_style::{
    read_launcher_sound_enabled, resolve_launcher_layout, resolve_launcher_material,
    LauncherLayout, LauncherMaterial,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.launcher";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Apps,
    Clipboard,
    Calc,
    Windows,
    Dmenu,
}

#[derive(Clone, Debug)]
struct CliOpts {
    mode: Mode,
    prompt: Option<String>,
    width_chars: Option<i32>,
    lines: Option<i32>,
    index_output: bool,
    layout_override: Option<LauncherLayout>,
    material_override: Option<LauncherMaterial>,
    dmenu_items: Vec<String>,
}

#[derive(Clone, Debug)]
struct HyprWindow {
    address: String,
    class: String,
    title: String,
    workspace_id: i32,
    workspace_name: String,
    focus_history_id: i32,
}

#[derive(Clone, Debug)]
enum RowAction {
    LaunchApp(AppEntry),
    CopyCalc(String),
    CopyClip(ClipEntry),
    FocusWindow(String),
    DmenuChoice { index: usize, text: String },
}

fn socket_path() -> PathBuf {
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime).join("soberano-launcher.sock")
}

fn try_toggle_existing() -> bool {
    let path = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = stream.write_all(b"CLOSE\n");
        let _ = stream.flush();
        return true;
    }
    false
}

fn spawn_toggle_listener(app: &Application) -> Option<PathBuf> {
    let path = socket_path();
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).ok()?;
    let _ = listener.set_nonblocking(true);
    let app_weak = app.downgrade();
    let path_clone = path.clone();
    glib::timeout_add_local(Duration::from_millis(45), move || {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut buf = [0u8; 32];
                let _ = stream.read(&mut buf);
                if let Some(a) = app_weak.upgrade() {
                    a.quit();
                }
                let _ = fs::remove_file(&path_clone);
                return glib::ControlFlow::Break;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => return glib::ControlFlow::Break,
        }
        if app_weak.upgrade().is_none() {
            let _ = fs::remove_file(&path_clone);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    Some(path)
}

fn play_launcher_sound(event: &'static str, enabled: bool) {
    if !enabled {
        return;
    }
    let home = env::var("HOME").unwrap_or_default();
    let bin = PathBuf::from(home).join("dotfiles/scripts/soberano-soundd-rs");
    if bin.is_file() {
        let _ = Command::new(bin)
            .args(["play", event])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn print_help() {
    println!(
        "soberano-launcher-rs {VERSION} — Soberano Menu nativo (20 Layouts + 11 Materiais + Apps/Clipboard/Calc/Janelas/dmenu)\n\
         \n\
         Uso:\n\
           soberano-launcher-rs                  Abre lançador de aplicativos (padrão)\n\
           soberano-launcher-rs --apps           Abre lançador de aplicativos + ações + calc inline\n\
           soberano-launcher-rs --clipboard      Abre histórico visual de clipboard (cliphist)\n\
           soberano-launcher-rs --calc           Abre calculadora científica com histórico\n\
           soberano-launcher-rs --windows        Abre seletor rápido de janelas abertas\n\
           soberano-launcher-rs --dmenu [opts]   Modo menu via stdin (compatível com fuzzel --dmenu)\n\
         \n\
         Opções de aparência:\n\
           --layout <slug>        spotlight | gnome-grid | start-tray | android-drawer |\n\
                                  split-inspector | dock-rail | command-bar | bento-deck |\n\
                                  terminal-deck | corner-pad | right-sheet | halo-search |\n\
                                  stage-hero | category-hub | dual-shelf | dynamic-island |\n\
                                  arcade-strip | radial-orbit | tactical-hud | bottom-strip\n\
           --material <slug>      glass | matte | brutalist | neon | paper | oled |\n\
                                  acrylic | wireframe | clay | phosphor\n\
         \n\
         Opções --dmenu:\n\
           -p, --prompt <TEXTO>   Prompt exibido na barra de busca\n\
           -w, --width <CHARS>    Largura aproximada em colunas\n\
           -l, --lines <N>        Quantidade máxima de linhas visíveis\n\
           --index                Imprime o índice 0-based da linha escolhida\n\
           -h, --help             Exibe esta ajuda\n\
           -V, --version          Exibe a versão"
    );
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<CliOpts>, String> {
    let mut mode = Mode::Apps;
    let mut prompt = None;
    let mut width_chars = None;
    let mut lines = None;
    let mut index_output = false;
    let mut layout_override = None;
    let mut material_override = None;

    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("soberano-launcher-rs {VERSION}");
                return Ok(None);
            }
            "--apps" | "--launcher" => mode = Mode::Apps,
            "--clipboard" | "--clip" => mode = Mode::Clipboard,
            "--calc" | "--calculator" => mode = Mode::Calc,
            "--windows" | "--win" => mode = Mode::Windows,
            "--dmenu" | "-d" => mode = Mode::Dmenu,
            "--index" => index_output = true,
            "--layout" => {
                if let Some(v) = it.next() {
                    layout_override = LauncherLayout::from_slug(&v);
                }
            }
            s if s.starts_with("--layout=") => {
                layout_override = LauncherLayout::from_slug(s.trim_start_matches("--layout="));
            }
            "--material" => {
                if let Some(v) = it.next() {
                    material_override = LauncherMaterial::from_slug(&v);
                }
            }
            s if s.starts_with("--material=") => {
                material_override =
                    LauncherMaterial::from_slug(s.trim_start_matches("--material="));
            }
            "-p" | "--prompt" => {
                prompt = it.next();
            }
            s if s.starts_with("--prompt=") => {
                prompt = Some(s.trim_start_matches("--prompt=").to_string());
            }
            "-w" | "--width" => {
                width_chars = it.next().and_then(|v| v.parse::<i32>().ok());
            }
            s if s.starts_with("--width=") => {
                width_chars = s.trim_start_matches("--width=").parse::<i32>().ok();
            }
            "-l" | "--lines" => {
                lines = it.next().and_then(|v| v.parse::<i32>().ok());
            }
            s if s.starts_with("--lines=") => {
                lines = s.trim_start_matches("--lines=").parse::<i32>().ok();
            }
            "--no-icons" | "--minimal-lines" | "--match-mode=fzf" | "--match-mode=exact" => {}
            _ => {}
        }
    }

    Ok(Some(CliOpts {
        mode,
        prompt,
        width_chars,
        lines,
        index_output,
        layout_override,
        material_override,
        dmenu_items: Vec::new(),
    }))
}

fn read_dmenu_stdin() -> Vec<String> {
    let mut items = Vec::new();
    let stdin = io::stdin();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if !line.is_empty() {
            items.push(line);
        }
    }
    items
}

fn query_hypr_windows() -> Vec<HyprWindow> {
    let Ok(out) = Command::new("hyprctl").args(["clients", "-j"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut wins: Vec<HyprWindow> = arr
        .iter()
        .filter_map(|v| {
            let mapped = v.get("mapped").and_then(|b| b.as_bool()).unwrap_or(true);
            let ws_id = v
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|i| i.as_i64())
                .unwrap_or(0) as i32;
            if !mapped || ws_id <= 0 {
                return None;
            }
            let ws_name = v
                .get("workspace")
                .and_then(|w| w.get("name"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let address = v.get("address")?.as_str()?.to_string();
            let class = v
                .get("class")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let title = v
                .get("title")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let focus_history_id = v
                .get("focusHistoryID")
                .and_then(|i| i.as_i64())
                .unwrap_or(999) as i32;
            Some(HyprWindow {
                address,
                class,
                title,
                workspace_id: ws_id,
                workspace_name: ws_name,
                focus_history_id,
            })
        })
        .collect();
    wins.sort_by_key(|w| w.focus_history_id);
    wins
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Soberano Launcher", "-t", "1800", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn spawn_detached_cmd(cmdline: &str) {
    let _ = Command::new("setsid")
        .args(["-f", "sh", "-c", cmdline])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(128) as f64 / 255.0;
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(128) as f64 / 255.0;
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(128) as f64 / 255.0;
        (r, g, b)
    } else {
        (0.5, 0.5, 0.5)
    }
}

fn parse_matugen_accent_rgb() -> (f64, f64, f64) {
    let css = soberano_theme_style::load_matugen_gtk_css();
    for line in css.lines() {
        if let Some(rest) = line.trim().strip_prefix("@define-color accent_color ") {
            let hex = rest.trim().trim_end_matches(';').trim();
            if hex.starts_with('#') && hex.len() >= 7 {
                return parse_hex_rgb(hex);
            }
        }
    }
    (0.55, 0.75, 0.95)
}

fn read_tactical_telemetry() -> (String, String, String) {
    let load = fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(|v| format!("LOAD {v}")))
        .unwrap_or_else(|| "LOAD --".to_string());

    let ram = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|raw| {
            let mut total_kb = 0u64;
            let mut avail_kb = 0u64;
            for line in raw.lines() {
                if let Some(r) = line.strip_prefix("MemTotal:") {
                    total_kb = r.split_whitespace().next()?.parse().ok()?;
                } else if let Some(r) = line.strip_prefix("MemAvailable:") {
                    avail_kb = r.split_whitespace().next()?.parse().ok()?;
                }
            }
            if total_kb > 0 {
                let used_gb = total_kb.saturating_sub(avail_kb) as f64 / 1_048_576.0;
                let tot_gb = total_kb as f64 / 1_048_576.0;
                Some(format!("RAM {used_gb:.1}/{tot_gb:.0}G"))
            } else {
                None
            }
        })
        .unwrap_or_else(|| "RAM --".to_string());

    let clock = glib::DateTime::now_local()
        .ok()
        .and_then(|dt| dt.format("%H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "--:--".to_string());

    (load, ram, clock)
}

fn main() {
    // Eliminate NVIDIA Vulkan/EGL driver bloat, AT-SPI overhead, and librsvg Rayon thread storms.
    if env::var_os("GSK_RENDERER").is_none() {
        env::set_var("GSK_RENDERER", "cairo");
    }
    if env::var_os("GDK_DISABLE").is_none() {
        env::set_var("GDK_DISABLE", "vulkan,gl,dmabuf");
    }
    if env::var_os("GTK_A11Y").is_none() {
        env::set_var("GTK_A11Y", "none");
    }
    if env::var_os("RAYON_NUM_THREADS").is_none() {
        env::set_var("RAYON_NUM_THREADS", "2");
    }
    env::remove_var("__GLX_VENDOR_LIBRARY_NAME");

    let mut opts = match parse_args(env::args()) {
        Ok(Some(o)) => o,
        Ok(None) => return,
        Err(e) => {
            eprintln!("Erro: {e}");
            std::process::exit(2);
        }
    };

    if opts.mode == Mode::Dmenu {
        opts.dmenu_items = read_dmenu_stdin();
    } else if opts.layout_override.is_none()
        && opts.material_override.is_none()
        && try_toggle_existing()
    {
        return;
    }

    let dmenu_result: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let dmenu_result_out = Rc::clone(&dmenu_result);
    let is_dmenu = opts.mode == Mode::Dmenu;

    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let opts_rc = Rc::new(opts);
    let sock_guard: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let sock_guard_act = Rc::clone(&sock_guard);

    app.connect_activate(move |app| {
        if !is_dmenu {
            *sock_guard_act.borrow_mut() = spawn_toggle_listener(app);
        }
        build_ui(app, Rc::clone(&opts_rc), Rc::clone(&dmenu_result));
    });

    app.run_with_args::<&str>(&[]);

    if let Some(p) = sock_guard.borrow_mut().take() {
        let _ = fs::remove_file(p);
    }

    if is_dmenu {
        if let Some(out) = dmenu_result_out.borrow().as_ref() {
            println!("{out}");
            std::process::exit(0);
        } else {
            std::process::exit(1);
        }
    }
}

fn layout_css_class(layout: LauncherLayout) -> &'static str {
    match layout {
        LauncherLayout::Spotlight => "layout-spotlight",
        LauncherLayout::GnomeGrid => "layout-gnome-grid",
        LauncherLayout::StartTray => "layout-start-tray",
        LauncherLayout::AndroidDrawer => "layout-android-drawer",
        LauncherLayout::SplitInspector => "layout-split-inspector",
        LauncherLayout::DockRail => "layout-dock-rail",
        LauncherLayout::CommandBar => "layout-command-bar",
        LauncherLayout::BentoDeck => "layout-bento-deck",
        LauncherLayout::TerminalDeck => "layout-terminal-deck",
        LauncherLayout::CornerPad => "layout-corner-pad",
        LauncherLayout::RightSheet => "layout-right-sheet",
        LauncherLayout::HaloSearch => "layout-halo-search",
        LauncherLayout::StageHero => "layout-stage-hero",
        LauncherLayout::CategoryHub => "layout-category-hub",
        LauncherLayout::DualShelf => "layout-dual-shelf",
        LauncherLayout::DynamicIsland => "layout-dynamic-island",
        LauncherLayout::ArcadeStrip => "layout-arcade-strip",
        LauncherLayout::RadialOrbit => "layout-radial-orbit",
        LauncherLayout::TacticalHud => "layout-tactical-hud",
        LauncherLayout::BottomStrip => "layout-bottom-strip",
    }
}

fn grid_columns_for_layout(layout: LauncherLayout, mode: Mode) -> i32 {
    if mode != Mode::Apps {
        return 0;
    }
    match layout {
        LauncherLayout::GnomeGrid => 6,
        LauncherLayout::AndroidDrawer
        | LauncherLayout::DynamicIsland
        | LauncherLayout::ArcadeStrip => 5,
        LauncherLayout::CategoryHub | LauncherLayout::RadialOrbit => 4,
        LauncherLayout::StartTray
        | LauncherLayout::BentoDeck
        | LauncherLayout::CornerPad
        | LauncherLayout::StageHero
        | LauncherLayout::DualShelf
        | LauncherLayout::TacticalHud => 2,
        LauncherLayout::CommandBar | LauncherLayout::BottomStrip => 6,
        LauncherLayout::Spotlight
        | LauncherLayout::SplitInspector
        | LauncherLayout::DockRail
        | LauncherLayout::TerminalDeck
        | LauncherLayout::RightSheet
        | LauncherLayout::HaloSearch => 0,
    }
}

fn max_apps_for_layout(layout: LauncherLayout) -> usize {
    match layout {
        LauncherLayout::GnomeGrid => 36,
        LauncherLayout::CategoryHub => 32,
        LauncherLayout::AndroidDrawer | LauncherLayout::DockRail => 30,
        LauncherLayout::RightSheet => 26,
        LauncherLayout::StartTray
        | LauncherLayout::BentoDeck
        | LauncherLayout::StageHero
        | LauncherLayout::DualShelf => 24,
        LauncherLayout::TacticalHud => 20,
        LauncherLayout::TerminalDeck => 18,
        LauncherLayout::DynamicIsland | LauncherLayout::ArcadeStrip => 15,
        LauncherLayout::CommandBar
        | LauncherLayout::CornerPad
        | LauncherLayout::HaloSearch
        | LauncherLayout::RadialOrbit
        | LauncherLayout::BottomStrip => 12,
        LauncherLayout::Spotlight | LauncherLayout::SplitInspector => 25,
    }
}

fn build_ui(app: &Application, opts: Rc<CliOpts>, dmenu_result: Rc<RefCell<Option<String>>>) {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
    let layout = if opts.mode == Mode::Dmenu {
        LauncherLayout::Spotlight
    } else {
        opts.layout_override.unwrap_or_else(resolve_launcher_layout)
    };
    let material = opts.material_override.or_else(resolve_launcher_material);
    let sound_enabled = opts.mode != Mode::Dmenu && read_launcher_sound_enabled();

    let css = style::build_css(layout, material);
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
        .title("Soberano Launcher")
        .decorated(false)
        .resizable(true)
        .build();

    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-launcher"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);
    win.set_exclusive_zone(-1);

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("launcher-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);
    backdrop.set_halign(Align::Fill);
    backdrop.set_valign(Align::Fill);

    let dmenu_width = opts
        .width_chars
        .map(|c| (c * 10 + 72).clamp(380, 820))
        .unwrap_or(580);
    let list_max_height = if opts.mode == Mode::Dmenu {
        opts.lines.map(|l| (l * 46).clamp(180, 560)).unwrap_or(440)
    } else {
        match layout {
            LauncherLayout::GnomeGrid => 620,
            LauncherLayout::StartTray => 420,
            LauncherLayout::CategoryHub => 420,
            LauncherLayout::AndroidDrawer => 340,
            LauncherLayout::DualShelf => 270,
            LauncherLayout::DynamicIsland => 235,
            LauncherLayout::ArcadeStrip => 315,
            LauncherLayout::RadialOrbit => 390,
            LauncherLayout::TacticalHud => 370,
            LauncherLayout::SplitInspector => 430,
            LauncherLayout::DockRail => 820,
            LauncherLayout::CommandBar | LauncherLayout::BottomStrip => 112,
            LauncherLayout::BentoDeck => 400,
            LauncherLayout::TerminalDeck => 420,
            LauncherLayout::CornerPad => 330,
            LauncherLayout::RightSheet => 820,
            LauncherLayout::HaloSearch => 460,
            LauncherLayout::StageHero => 360,
            LauncherLayout::Spotlight => 440,
        }
    };

    let shell = GtkBox::new(
        if matches!(layout, LauncherLayout::StartTray | LauncherLayout::CategoryHub) {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        0,
    );
    shell.add_css_class("launcher-shell");
    shell.add_css_class(layout_css_class(layout));

    match layout {
        LauncherLayout::Spotlight => {
            let w = if opts.mode == Mode::Dmenu {
                dmenu_width
            } else {
                660
            };
            shell.set_width_request(w);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(105);
        }
        LauncherLayout::GnomeGrid => {
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_halign(Align::Fill);
            shell.set_valign(Align::Fill);
        }
        LauncherLayout::StartTray => {
            let left_bar = fs::read_to_string(
                PathBuf::from(env::var("HOME").unwrap_or_default())
                    .join(".config/wayle/config.toml"),
            )
            .map(|s| s.contains("location = \"left\""))
            .unwrap_or(false);
            shell.set_width_request(780);
            shell.set_height_request(540);
            shell.set_vexpand(true);
            shell.set_halign(Align::Start);
            shell.set_valign(Align::End);
            shell.set_margin_start(if left_bar { 56 } else { 18 });
            shell.set_margin_bottom(54);
        }
        LauncherLayout::AndroidDrawer => {
            shell.set_width_request(880);
            shell.set_vexpand(true);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::End);
            shell.set_margin_bottom(0);
        }
        LauncherLayout::SplitInspector => {
            shell.set_width_request(880);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(92);
        }
        LauncherLayout::DockRail => {
            shell.set_width_request(430);
            shell.set_vexpand(true);
            shell.set_halign(Align::Start);
            shell.set_valign(Align::Fill);
        }
        LauncherLayout::CommandBar => {
            shell.set_hexpand(true);
            shell.set_halign(Align::Fill);
            shell.set_valign(Align::Start);
        }
        LauncherLayout::BentoDeck => {
            shell.set_width_request(820);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(76);
        }
        LauncherLayout::TerminalDeck => {
            shell.set_width_request(760);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(104);
        }
        LauncherLayout::CornerPad => {
            shell.set_width_request(440);
            shell.set_halign(Align::End);
            shell.set_valign(Align::Start);
            shell.set_margin_top(54);
            shell.set_margin_end(18);
        }
        LauncherLayout::RightSheet => {
            shell.set_width_request(410);
            shell.set_vexpand(true);
            shell.set_halign(Align::End);
            shell.set_valign(Align::Fill);
            shell.set_margin_top(48);
            shell.set_margin_bottom(28);
        }
        LauncherLayout::HaloSearch => {
            shell.set_width_request(860);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(116);
        }
        LauncherLayout::StageHero => {
            shell.set_width_request(900);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(70);
        }
        LauncherLayout::CategoryHub => {
            shell.set_width_request(920);
            shell.set_height_request(560);
            shell.set_vexpand(true);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
        }
        LauncherLayout::DualShelf => {
            shell.set_width_request(860);
            shell.set_vexpand(true);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::End);
            shell.set_margin_bottom(68);
        }
        LauncherLayout::DynamicIsland => {
            shell.set_width_request(820);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(54);
        }
        LauncherLayout::ArcadeStrip => {
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_halign(Align::Fill);
            shell.set_valign(Align::Center);
        }
        LauncherLayout::RadialOrbit => {
            shell.set_width_request(860);
            shell.set_vexpand(true);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
        }
        LauncherLayout::TacticalHud => {
            shell.set_width_request(860);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(76);
        }
        LauncherLayout::BottomStrip => {
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_halign(Align::Fill);
            shell.set_valign(Align::End);
        }
    }

    // Search bar
    let search_box = GtkBox::new(Orientation::Horizontal, 6);
    search_box.add_css_class("launcher-search-box");
    search_box.add_css_class("launcher-header");

    let prompt_lbl = Label::new(None);
    prompt_lbl.add_css_class("launcher-prompt");

    let entry = Entry::new();
    entry.add_css_class("launcher-entry");
    entry.set_hexpand(true);
    entry.set_has_frame(false);

    search_box.append(&prompt_lbl);
    search_box.append(&entry);

    // Mode tabs bar (horizontal pills or vertical Kickoff sidebar buttons)
    let btn_apps = Button::with_label("󰀻 Apps");
    let btn_clip = Button::with_label("󰅌 Clipboard");
    let btn_calc = Button::with_label("󰃬 Calc");
    let btn_wins = Button::with_label("󰖲 Janelas");
    let btn_wipe = Button::with_label("󰩹 Limpar");
    btn_wipe.add_css_class("danger-pill");
    btn_wipe.set_focusable(false);
    btn_wipe.set_visible(false);

    let tabs_bar = GtkBox::new(Orientation::Horizontal, 6);
    tabs_bar.add_css_class("launcher-tabs");
    if layout == LauncherLayout::StartTray {
        for b in [&btn_apps, &btn_clip, &btn_calc, &btn_wins] {
            b.add_css_class("start-nav-btn");
            b.set_focusable(false);
            b.set_halign(Align::Fill);
        }
    } else {
        for b in [&btn_apps, &btn_clip, &btn_calc, &btn_wins] {
            b.add_css_class("mode-pill");
            b.set_focusable(false);
            tabs_bar.append(b);
        }
        let tabs_spacer = GtkBox::new(Orientation::Horizontal, 0);
        tabs_spacer.set_hexpand(true);
        tabs_bar.append(&tabs_spacer);
        tabs_bar.append(&btn_wipe);
    }

    // Calculator live banner
    let calc_banner = GtkBox::new(Orientation::Vertical, 4);
    calc_banner.add_css_class("calc-banner");
    calc_banner.set_visible(false);

    let calc_top = GtkBox::new(Orientation::Horizontal, 8);
    let calc_value_lbl = Label::new(None);
    calc_value_lbl.set_halign(Align::Start);
    calc_value_lbl.set_hexpand(true);
    calc_value_lbl.set_selectable(false);

    let calc_hint_lbl = Label::new(Some("Enter para copiar"));
    calc_hint_lbl.add_css_class("row-badge");
    calc_top.append(&calc_value_lbl);
    calc_top.append(&calc_hint_lbl);
    calc_banner.append(&calc_top);

    let calc_bases_box = GtkBox::new(Orientation::Horizontal, 6);
    calc_banner.append(&calc_bases_box);

    // Primary results containers: ListBox (for list layouts & non-app modes) + FlowBox (for grid layouts)
    let list_box = ListBox::new();
    list_box.add_css_class("launcher-list");
    list_box.set_selection_mode(SelectionMode::Single);
    list_box.set_activate_on_single_click(true);

    let grid_box = FlowBox::new();
    grid_box.add_css_class("launcher-grid");
    grid_box.set_selection_mode(SelectionMode::Single);
    grid_box.set_activate_on_single_click(true);
    grid_box.set_valign(Align::Start);
    grid_box.set_homogeneous(!matches!(
        layout,
        LauncherLayout::CommandBar | LauncherLayout::BottomStrip
    ));
    match layout {
        LauncherLayout::GnomeGrid => {
            grid_box.set_min_children_per_line(6);
            grid_box.set_max_children_per_line(6);
            grid_box.set_column_spacing(14);
            grid_box.set_row_spacing(14);
        }
        LauncherLayout::AndroidDrawer => {
            grid_box.set_min_children_per_line(5);
            grid_box.set_max_children_per_line(5);
            grid_box.set_column_spacing(10);
            grid_box.set_row_spacing(10);
        }
        LauncherLayout::DynamicIsland => {
            grid_box.set_min_children_per_line(5);
            grid_box.set_max_children_per_line(5);
            grid_box.set_column_spacing(10);
            grid_box.set_row_spacing(10);
        }
        LauncherLayout::ArcadeStrip => {
            grid_box.set_min_children_per_line(5);
            grid_box.set_max_children_per_line(5);
            grid_box.set_column_spacing(14);
            grid_box.set_row_spacing(12);
        }
        LauncherLayout::CategoryHub => {
            grid_box.set_min_children_per_line(4);
            grid_box.set_max_children_per_line(4);
            grid_box.set_column_spacing(10);
            grid_box.set_row_spacing(10);
        }
        LauncherLayout::RadialOrbit => {
            grid_box.set_min_children_per_line(4);
            grid_box.set_max_children_per_line(4);
            grid_box.set_column_spacing(12);
            grid_box.set_row_spacing(12);
        }
        LauncherLayout::StartTray
        | LauncherLayout::BentoDeck
        | LauncherLayout::CornerPad
        | LauncherLayout::StageHero
        | LauncherLayout::DualShelf
        | LauncherLayout::TacticalHud => {
            grid_box.set_min_children_per_line(2);
            grid_box.set_max_children_per_line(2);
            grid_box.set_column_spacing(10);
            grid_box.set_row_spacing(10);
        }
        LauncherLayout::CommandBar | LauncherLayout::BottomStrip => {
            grid_box.set_min_children_per_line(2);
            grid_box.set_max_children_per_line(12);
            grid_box.set_column_spacing(8);
            grid_box.set_row_spacing(6);
        }
        _ => {}
    }

    let results_holder = GtkBox::new(Orientation::Vertical, 0);
    results_holder.append(&list_box);
    results_holder.append(&grid_box);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .max_content_height(list_max_height)
        .propagate_natural_height(
            layout != LauncherLayout::DockRail && layout != LauncherLayout::GnomeGrid,
        )
        .child(&results_holder)
        .build();
    if layout == LauncherLayout::DockRail
        || layout == LauncherLayout::GnomeGrid
        || layout == LauncherLayout::StartTray
        || layout == LauncherLayout::CategoryHub
        || layout == LauncherLayout::SplitInspector
        || layout == LauncherLayout::RightSheet
        || layout == LauncherLayout::RadialOrbit
    {
        scroll.set_vexpand(true);
    }
    if layout == LauncherLayout::RadialOrbit {
        scroll.set_min_content_height(330);
    } else if layout == LauncherLayout::ArcadeStrip {
        scroll.set_min_content_height(275);
    }

    // Bento Deck frecency top hero strip
    let bento_hero_wrap = GtkBox::new(Orientation::Vertical, 6);
    bento_hero_wrap.set_visible(false);
    let bento_hero_lbl = Label::new(Some("MAIS USADOS"));
    bento_hero_lbl.add_css_class("bento-section-lbl");
    bento_hero_lbl.set_halign(Align::Start);
    let bento_hero_row = GtkBox::new(Orientation::Horizontal, 8);
    bento_hero_row.set_homogeneous(true);
    bento_hero_wrap.append(&bento_hero_lbl);
    bento_hero_wrap.append(&bento_hero_row);

    // Split Inspector right details pane
    let inspector_icon_slot = GtkBox::new(Orientation::Vertical, 0);
    inspector_icon_slot.add_css_class("inspector-icon-box");
    inspector_icon_slot.set_halign(Align::Center);

    let inspector_badge = Label::new(Some("APP"));
    inspector_badge.add_css_class("row-badge");
    inspector_badge.set_halign(Align::Center);

    let inspector_title = Label::new(Some("Soberano Launcher"));
    inspector_title.add_css_class("inspector-title");
    inspector_title.set_halign(Align::Center);
    inspector_title.set_wrap(true);
    inspector_title.set_justify(gtk4::Justification::Center);

    let inspector_desc = Label::new(Some("Selecione um item para inspecionar."));
    inspector_desc.add_css_class("inspector-desc");
    inspector_desc.set_halign(Align::Center);
    inspector_desc.set_wrap(true);
    inspector_desc.set_justify(gtk4::Justification::Center);

    let inspector_meta = Label::new(Some(""));
    inspector_meta.add_css_class("inspector-meta");
    inspector_meta.set_halign(Align::Fill);
    inspector_meta.set_wrap(true);
    inspector_meta.set_xalign(0.0);

    let inspector_launch_btn = Button::with_label("Abrir / Executar (Enter)");
    inspector_launch_btn.add_css_class("inspector-launch-btn");
    inspector_launch_btn.set_focusable(false);

    let inspector_pane = GtkBox::new(Orientation::Vertical, 10);
    inspector_pane.add_css_class("inspector-pane");
    inspector_pane.set_width_request(320);
    inspector_pane.set_vexpand(true);

    let stage_hero_pane = GtkBox::new(Orientation::Horizontal, 14);
    stage_hero_pane.add_css_class("stage-hero-pane");

    if matches!(layout, LauncherLayout::StageHero | LauncherLayout::ArcadeStrip) {
        inspector_icon_slot.set_halign(Align::Start);
        inspector_badge.set_halign(Align::Start);
        inspector_title.set_halign(Align::Start);
        inspector_title.set_justify(gtk4::Justification::Left);
        inspector_desc.set_halign(Align::Start);
        inspector_desc.set_justify(gtk4::Justification::Left);
        let hero_text = GtkBox::new(Orientation::Vertical, 3);
        hero_text.set_hexpand(true);
        hero_text.set_valign(Align::Center);
        hero_text.append(&inspector_badge);
        hero_text.append(&inspector_title);
        hero_text.append(&inspector_desc);
        hero_text.append(&inspector_meta);
        inspector_launch_btn.set_valign(Align::Center);
        stage_hero_pane.append(&inspector_icon_slot);
        stage_hero_pane.append(&hero_text);
        stage_hero_pane.append(&inspector_launch_btn);
    } else {
        inspector_pane.append(&inspector_icon_slot);
        inspector_pane.append(&inspector_badge);
        inspector_pane.append(&inspector_title);
        inspector_pane.append(&inspector_desc);
        inspector_pane.append(&inspector_meta);
        let insp_spacer = GtkBox::new(Orientation::Vertical, 0);
        insp_spacer.set_vexpand(true);
        inspector_pane.append(&insp_spacer);
        inspector_pane.append(&inspector_launch_btn);
    }

    // Footer hints
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.add_css_class("launcher-footer");
    let footer_left = Label::new(None);
    footer_left.set_halign(Align::Start);
    footer_left.set_hexpand(true);
    let footer_right = Label::new(None);
    footer_right.set_halign(Align::End);
    footer.append(&footer_left);
    footer.append(&footer_right);

    // Category filter state for CategoryHub layout
    let active_category: Rc<RefCell<&'static str>> = Rc::new(RefCell::new("Todos"));
    let cat_buttons: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    // Assemble structural layout geometry
    let click_target_container: GtkBox;
    match layout {
        LauncherLayout::Spotlight => {
            shell.append(&search_box);
            if opts.mode != Mode::Dmenu {
                shell.append(&tabs_bar);
            }
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::GnomeGrid => {
            let inner = GtkBox::new(Orientation::Vertical, 12);
            inner.set_width_request(1080);
            inner.set_halign(Align::Center);
            inner.set_vexpand(true);

            let top_row = GtkBox::new(Orientation::Horizontal, 10);
            let spacer_l = GtkBox::new(Orientation::Horizontal, 0);
            spacer_l.set_hexpand(true);
            search_box.set_width_request(520);
            search_box.set_halign(Align::Center);
            let spacer_r = GtkBox::new(Orientation::Horizontal, 0);
            spacer_r.set_hexpand(true);
            let close_btn = Button::with_label("✕");
            close_btn.add_css_class("gnome-close-btn");
            close_btn.set_focusable(false);
            let app_close = app.clone();
            close_btn.connect_clicked(move |_| app_close.quit());
            top_row.append(&spacer_l);
            top_row.append(&search_box);
            top_row.append(&spacer_r);
            top_row.append(&close_btn);

            tabs_bar.set_halign(Align::Center);
            inner.append(&top_row);
            inner.append(&tabs_bar);
            inner.append(&calc_banner);
            inner.append(&scroll);
            inner.append(&footer);
            shell.append(&inner);
            click_target_container = inner;
        }
        LauncherLayout::StartTray => {
            let sidebar = GtkBox::new(Orientation::Vertical, 6);
            sidebar.add_css_class("start-sidebar");
            sidebar.set_width_request(186);

            let brand = Label::new(Some("SOBERANO MENU"));
            brand.add_css_class("start-brand");
            brand.set_halign(Align::Start);
            sidebar.append(&brand);

            for b in [&btn_apps, &btn_clip, &btn_calc, &btn_wins] {
                sidebar.append(b);
            }
            sidebar.append(&btn_wipe);

            let sb_spacer = GtkBox::new(Orientation::Vertical, 0);
            sb_spacer.set_vexpand(true);
            sidebar.append(&sb_spacer);

            let home = env::var("HOME").unwrap_or_default();
            let scripts = format!("{home}/dotfiles/scripts");
            for (lbl, cmd) in [
                ("󰏘 Studio Temas", format!("{scripts}/soberano-theme.sh")),
                ("󰕾 Mixer Áudio", format!("{scripts}/soberano-audiod-rs gui")),
                ("󰌾 Bloquear Tela", format!("{scripts}/soberano-lock-rs")),
                ("󰐥 Sessão & Energia", format!("{scripts}/soberano-session-rs")),
            ] {
                let ab = Button::with_label(lbl);
                ab.add_css_class("start-action-btn");
                ab.set_focusable(false);
                ab.set_halign(Align::Fill);
                let app_a = app.clone();
                let win_a = win.clone();
                ab.connect_clicked(move |_| {
                    win_a.set_visible(false);
                    spawn_detached_cmd(&cmd);
                    app_a.quit();
                });
                sidebar.append(&ab);
            }

            let main_pane = GtkBox::new(Orientation::Vertical, 6);
            main_pane.add_css_class("start-main-pane");
            main_pane.set_hexpand(true);
            main_pane.append(&search_box);
            main_pane.append(&calc_banner);
            main_pane.append(&scroll);
            main_pane.append(&footer);

            shell.append(&sidebar);
            shell.append(&main_pane);
            click_target_container = shell.clone();
        }
        LauncherLayout::AndroidDrawer => {
            let handle = GtkBox::new(Orientation::Horizontal, 0);
            handle.add_css_class("drawer-handle");
            handle.set_halign(Align::Center);

            shell.append(&handle);
            shell.append(&scroll);
            shell.append(&calc_banner);
            shell.append(&tabs_bar);
            // Bottom-positioned search bar for ergonomic thumb/pointer reach
            search_box.remove_css_class("launcher-header");
            search_box.set_margin_top(4);
            shell.append(&search_box);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::SplitInspector => {
            shell.append(&search_box);
            shell.append(&tabs_bar);
            let split = GtkBox::new(Orientation::Horizontal, 0);
            split.set_height_request(430);
            let left_col = GtkBox::new(Orientation::Vertical, 4);
            left_col.set_hexpand(true);
            left_col.append(&calc_banner);
            left_col.append(&scroll);
            split.append(&left_col);
            split.append(&inspector_pane);
            shell.append(&split);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::DockRail => {
            let brand = Label::new(Some("SOBERANO RAIL"));
            brand.add_css_class("start-brand");
            brand.set_halign(Align::Start);
            shell.append(&brand);
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::CommandBar => {
            let top_strip = GtkBox::new(Orientation::Horizontal, 12);
            search_box.remove_css_class("launcher-header");
            search_box.set_hexpand(true);
            tabs_bar.set_margin_top(0);
            tabs_bar.set_margin_bottom(0);
            top_strip.append(&search_box);
            top_strip.append(&tabs_bar);
            shell.append(&top_strip);
            shell.append(&calc_banner);
            scroll.set_margin_top(8);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::BentoDeck => {
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&bento_hero_wrap);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::TerminalDeck => {
            let titlebar = GtkBox::new(Orientation::Horizontal, 8);
            titlebar.add_css_class("term-titlebar");
            for active in [true, false, false] {
                let dot = GtkBox::new(Orientation::Vertical, 0);
                dot.add_css_class("term-dot");
                if active {
                    dot.add_css_class("term-dot-active");
                }
                titlebar.append(&dot);
            }
            let spacer_l = GtkBox::new(Orientation::Horizontal, 0);
            spacer_l.set_hexpand(true);
            let term_title = Label::new(Some("soberano@shell: ~/launcher"));
            term_title.add_css_class("term-title");
            let spacer_r = GtkBox::new(Orientation::Horizontal, 0);
            spacer_r.set_hexpand(true);
            titlebar.append(&spacer_l);
            titlebar.append(&term_title);
            titlebar.append(&spacer_r);
            shell.append(&titlebar);
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::CornerPad => {
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::RightSheet => {
            let brand = Label::new(Some("SOBERANO CENTER"));
            brand.add_css_class("start-brand");
            brand.set_halign(Align::Start);
            shell.append(&brand);
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::HaloSearch => {
            tabs_bar.set_halign(Align::Center);
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::StageHero => {
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&stage_hero_pane);
            shell.append(&calc_banner);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::CategoryHub => {
            let cat_sidebar = GtkBox::new(Orientation::Vertical, 4);
            cat_sidebar.add_css_class("cat-sidebar");
            cat_sidebar.set_width_request(192);

            let brand = Label::new(Some("CATEGORIAS"));
            brand.add_css_class("start-brand");
            brand.set_halign(Align::Start);
            cat_sidebar.append(&brand);

            for (cat_key, label) in [
                ("Todos", "󰀻  Todos"),
                ("Jogos", "󰊴  Jogos"),
                ("Internet", "󰖟  Internet"),
                ("Dev", "󰅩  Dev"),
                ("Mídia", "󰎈  Mídia"),
                ("Escritório", "󰈙  Escritório"),
                ("Sistema", "󰒓  Sistema"),
                ("Utilitários", "󰁨  Utilitários"),
            ] {
                let cb = Button::with_label(label);
                cb.add_css_class("cat-nav-btn");
                if cat_key == "Todos" {
                    cb.add_css_class("active");
                }
                cb.set_focusable(false);
                cb.set_halign(Align::Fill);
                cat_sidebar.append(&cb);
                cat_buttons.borrow_mut().push((cat_key, cb));
            }

            let main_pane = GtkBox::new(Orientation::Vertical, 6);
            main_pane.add_css_class("start-main-pane");
            main_pane.set_hexpand(true);
            main_pane.append(&search_box);
            main_pane.append(&tabs_bar);
            main_pane.append(&calc_banner);
            main_pane.append(&scroll);
            main_pane.append(&footer);

            shell.append(&cat_sidebar);
            shell.append(&main_pane);
            click_target_container = shell.clone();
        }
        LauncherLayout::DualShelf => {
            shell.append(&search_box);
            shell.append(&tabs_bar);
            shell.append(&calc_banner);
            bento_hero_lbl.set_text("FIXADOS & MAIS USADOS");
            shell.append(&bento_hero_wrap);
            shell.append(&scroll);

            let bottom_bar = GtkBox::new(Orientation::Horizontal, 8);
            bottom_bar.add_css_class("shelf-bottom-bar");
            let user_name = env::var("USER").unwrap_or_else(|_| "soberano".to_string());
            let user_chip = Label::new(Some(&format!("󰀄  {user_name}")));
            user_chip.add_css_class("shelf-user-chip");
            bottom_bar.append(&user_chip);

            let sp = GtkBox::new(Orientation::Horizontal, 0);
            sp.set_hexpand(true);
            bottom_bar.append(&sp);

            let home = env::var("HOME").unwrap_or_default();
            let scripts = format!("{home}/dotfiles/scripts");
            for (ico, cmd) in [
                ("󰏘 Temas", format!("{scripts}/soberano-theme.sh")),
                ("󰕾 Áudio", format!("{scripts}/soberano-audiod-rs gui")),
                ("󰌾 Lock", format!("{scripts}/soberano-lock-rs")),
                ("󰐥 Energia", format!("{scripts}/soberano-session-rs")),
            ] {
                let ab = Button::with_label(ico);
                ab.add_css_class("shelf-icon-btn");
                ab.set_focusable(false);
                let app_a = app.clone();
                let win_a = win.clone();
                ab.connect_clicked(move |_| {
                    win_a.set_visible(false);
                    spawn_detached_cmd(&cmd);
                    app_a.quit();
                });
                bottom_bar.append(&ab);
            }
            shell.append(&bottom_bar);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::DynamicIsland => {
            let dot = GtkBox::new(Orientation::Vertical, 0);
            dot.add_css_class("island-pulse-dot");
            dot.set_valign(Align::Center);
            search_box.prepend(&dot);

            let top_row = GtkBox::new(Orientation::Horizontal, 10);
            search_box.remove_css_class("launcher-header");
            search_box.set_hexpand(true);
            tabs_bar.set_margin_top(0);
            tabs_bar.set_margin_bottom(0);
            top_row.append(&search_box);
            top_row.append(&tabs_bar);

            shell.append(&top_row);
            shell.append(&calc_banner);
            scroll.set_margin_top(10);
            shell.append(&scroll);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
        LauncherLayout::ArcadeStrip => {
            let inner = GtkBox::new(Orientation::Vertical, 8);
            inner.set_width_request(1160);
            inner.set_halign(Align::Center);

            let top_row = GtkBox::new(Orientation::Horizontal, 12);
            search_box.remove_css_class("launcher-header");
            search_box.set_hexpand(true);
            tabs_bar.set_margin_top(0);
            tabs_bar.set_margin_bottom(0);
            top_row.append(&search_box);
            top_row.append(&tabs_bar);

            inner.append(&top_row);
            inner.append(&stage_hero_pane);
            inner.append(&calc_banner);
            inner.append(&scroll);
            inner.append(&footer);
            shell.append(&inner);
            click_target_container = shell.clone();
        }
        LauncherLayout::RadialOrbit => {
            let overlay = Overlay::new();
            overlay.set_hexpand(true);
            overlay.set_vexpand(true);

            let orbit_bg = DrawingArea::new();
            orbit_bg.set_can_target(false);
            orbit_bg.set_can_focus(false);
            orbit_bg.set_content_width(812);
            orbit_bg.set_content_height(520);
            orbit_bg.set_hexpand(true);
            orbit_bg.set_vexpand(true);
            let (ar, ag, ab) = parse_matugen_accent_rgb();
            orbit_bg.set_draw_func(move |_, cr, w, h| {
                let cx = w as f64 * 0.5;
                let cy = h as f64 * 0.54;
                let max_r = (w.min(h) as f64) * 0.48;
                // Concentric orbital rings
                for (scale, alpha, lw) in [
                    (0.98, 0.42, 1.8),
                    (0.74, 0.30, 1.3),
                    (0.48, 0.24, 1.1),
                    (0.24, 0.20, 1.0),
                ] {
                    cr.set_source_rgba(ar, ag, ab, alpha);
                    cr.set_line_width(lw);
                    cr.new_path();
                    cr.arc(cx, cy, max_r * scale, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                }
                // 8 precision orbital reticle spokes + outer compass nodes
                cr.set_source_rgba(ar, ag, ab, 0.26);
                cr.set_line_width(1.1);
                for k in 0..8 {
                    let ang = (k as f64) * std::f64::consts::FRAC_PI_4;
                    let r0 = max_r * 0.24;
                    let r1 = max_r * 1.02;
                    cr.new_path();
                    cr.move_to(cx + ang.cos() * r0, cy + ang.sin() * r0);
                    cr.line_to(cx + ang.cos() * r1, cy + ang.sin() * r1);
                    let _ = cr.stroke();
                    cr.new_path();
                    cr.arc(cx + ang.cos() * (max_r * 0.98), cy + ang.sin() * (max_r * 0.98), 3.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            });

            let fg_col = GtkBox::new(Orientation::Vertical, 8);
            fg_col.set_hexpand(true);
            fg_col.set_vexpand(true);
            search_box.set_width_request(540);
            search_box.set_halign(Align::Center);
            tabs_bar.set_halign(Align::Center);
            fg_col.append(&search_box);
            fg_col.append(&tabs_bar);
            fg_col.append(&calc_banner);
            fg_col.append(&scroll);
            fg_col.append(&footer);

            overlay.set_child(Some(&orbit_bg));
            overlay.add_overlay(&fg_col);
            overlay.set_measure_overlay(&fg_col, true);
            shell.append(&overlay);
            click_target_container = shell.clone();
        }
        LauncherLayout::TacticalHud => {
            let (load_str, ram_str, clock_str) = read_tactical_telemetry();
            let tac_hdr = GtkBox::new(Orientation::Horizontal, 8);
            tac_hdr.add_css_class("tac-header");

            let brand = Label::new(Some("SOBERANO // TAC-MENU"));
            brand.add_css_class("tac-brand");
            brand.set_halign(Align::Start);
            brand.set_hexpand(true);
            tac_hdr.append(&brand);

            for txt in [&load_str, &ram_str, &clock_str] {
                let chip = Label::new(Some(txt));
                chip.add_css_class("tac-chip");
                tac_hdr.append(&chip);
            }

            let body = GtkBox::new(Orientation::Vertical, 4);
            body.add_css_class("tac-body");
            body.append(&search_box);
            body.append(&tabs_bar);
            body.append(&calc_banner);
            body.append(&scroll);
            body.append(&footer);

            shell.append(&tac_hdr);
            shell.append(&body);
            click_target_container = shell.clone();
        }
        LauncherLayout::BottomStrip => {
            scroll.set_margin_bottom(8);
            shell.append(&calc_banner);
            shell.append(&scroll);

            let bot_strip = GtkBox::new(Orientation::Horizontal, 12);
            search_box.remove_css_class("launcher-header");
            search_box.set_hexpand(true);
            tabs_bar.set_margin_top(0);
            tabs_bar.set_margin_bottom(0);
            bot_strip.append(&search_box);
            bot_strip.append(&tabs_bar);
            shell.append(&bot_strip);
            shell.append(&footer);
            click_target_container = shell.clone();
        }
    }

    // Backdrop click dismissal: ONLY dismiss when the click lands strictly OUTSIDE the active card
    let bg_click = GestureClick::new();
    let app_bg = app.clone();
    let target_ref = click_target_container;
    let backdrop_ref = backdrop.clone();
    bg_click.connect_released(move |_, _, x, y| {
        let inside = target_ref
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

    backdrop.append(&shell);
    win.set_child(Some(&backdrop));

    // Application state
    let active_mode = Rc::new(Cell::new(opts.mode));
    let active_grid_cols = Rc::new(Cell::new(grid_columns_for_layout(layout, opts.mode)));
    let apps_data: Rc<RefCell<Vec<AppEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let actions_data: Rc<Vec<AppEntry>> = Rc::new(desktop::builtin_actions());
    let frecency: Rc<HashMap<String, u32>> = Rc::new(if opts.mode != Mode::Dmenu {
        desktop::load_frecency()
    } else {
        HashMap::new()
    });
    let clip_data: Rc<RefCell<Vec<ClipEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let clip_loaded = Rc::new(Cell::new(false));
    let clip_thumbs: Rc<RefCell<HashMap<String, gdk::Texture>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let clip_thumb_widgets: Rc<RefCell<HashMap<String, Picture>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let windows_data: Rc<RefCell<Vec<HyprWindow>>> = Rc::new(RefCell::new(Vec::new()));
    let windows_loaded = Rc::new(Cell::new(false));
    let calc_history: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let current_actions: Rc<RefCell<Vec<RowAction>>> = Rc::new(RefCell::new(Vec::new()));
    let current_calc: Rc<RefCell<Option<CalcResult>>> = Rc::new(RefCell::new(None));
    let last_ui_mode: Rc<Cell<Option<Mode>>> = Rc::new(Cell::new(None));
    let icon_theme = gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
    let icon_cache: Rc<RefCell<HashMap<String, Option<gdk::Texture>>>> =
        Rc::new(RefCell::new(HashMap::new()));

    // Safe rasterizing icon loader (never passes GtkIconPaintable into GTK 4.24's gtk_svg_load_from_bytes)
    let resolve_icon_widget: Rc<dyn Fn(&str, i32) -> Image> = {
        let icon_cache = Rc::clone(&icon_cache);
        let icon_theme = icon_theme.clone();
        Rc::new(move |icon_name: &str, size: i32| {
            let key = format!("{icon_name}@{size}");
            if let Some(cached) = icon_cache.borrow().get(&key) {
                let img = match cached {
                    Some(tex) => Image::from_paintable(Some(tex)),
                    None => Image::new(),
                };
                img.set_pixel_size(size);
                return img;
            }
            let path: Option<PathBuf> = if !icon_name.is_empty()
                && icon_name.contains('/')
                && PathBuf::from(icon_name).is_file()
            {
                Some(PathBuf::from(icon_name))
            } else {
                let name = if icon_name.is_empty() {
                    "application-x-executable"
                } else {
                    icon_name
                };
                icon_theme.as_ref().and_then(|theme| {
                    // Two-step lookup with empty fallback slice so GTK searches inherited themes
                    // (e.g. hicolor for Firefox/Kitty/Flatpaks) before falling back to generic icon.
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
                        gtk4::TextDirection::None,
                        gtk4::IconLookupFlags::empty(),
                    );
                    paintable.file().and_then(|f| f.path())
                })
            };
            let px = (size * 2).max(size);
            let tex: Option<gdk::Texture> = path.and_then(|p| {
                gdk_pixbuf::Pixbuf::from_file_at_scale(&p, px, px, true)
                    .ok()
                    .map(|pb| gdk::Texture::for_pixbuf(&pb))
            });
            let img = match &tex {
                Some(t) => Image::from_paintable(Some(t)),
                None => Image::new(),
            };
            img.set_pixel_size(size);
            icon_cache.borrow_mut().insert(key, tex);
            img
        })
    };

    if opts.mode != Mode::Dmenu {
        *apps_data.borrow_mut() = desktop::scan_applications();
        if opts.mode == Mode::Windows {
            *windows_data.borrow_mut() = query_hypr_windows();
            windows_loaded.set(true);
        }
    }

    // Async cliphist thumbnail worker channel
    let (thumb_tx, thumb_rx) = mpsc::channel::<(String, Vec<u8>)>();
    let thumb_tx = Rc::new(thumb_tx);
    let clip_thumbs_poll = Rc::clone(&clip_thumbs);
    let clip_widgets_poll = Rc::clone(&clip_thumb_widgets);
    let win_weak = win.downgrade();
    glib::timeout_add_local(Duration::from_millis(30), move || {
        if win_weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        let mut decoded = 0;
        while decoded < 4 {
            match thumb_rx.try_recv() {
                Ok((id, bytes)) => {
                    let stream =
                        gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
                    if let Ok(pixbuf) = gdk_pixbuf::Pixbuf::from_stream_at_scale(
                        &stream,
                        72,
                        46,
                        true,
                        gio::Cancellable::NONE,
                    ) {
                        let tex = gdk::Texture::for_pixbuf(&pixbuf);
                        if let Some(pic) = clip_widgets_poll.borrow().get(&id) {
                            pic.set_paintable(Some(&tex));
                        }
                        clip_thumbs_poll.borrow_mut().insert(id, tex);
                    }
                    decoded += 1;
                }
                Err(_) => break,
            }
        }
        glib::ControlFlow::Continue
    });

    let ensure_clipboard_loaded: Rc<dyn Fn(bool)> = {
        let clip_data = Rc::clone(&clip_data);
        let clip_loaded = Rc::clone(&clip_loaded);
        let thumb_tx = Rc::clone(&thumb_tx);
        Rc::new(move |force: bool| {
            if !force && clip_loaded.get() {
                return;
            }
            clip_loaded.set(true);
            let entries = clipboard::list_entries(120).unwrap_or_default();
            let img_ids: Vec<String> = entries
                .iter()
                .filter(|e| matches!(e.kind, ClipKind::Image { .. }))
                .take(32)
                .map(|e| e.id.clone())
                .collect();
            *clip_data.borrow_mut() = entries;

            if !img_ids.is_empty() {
                let tx = (*thumb_tx).clone();
                std::thread::spawn(move || {
                    for id in img_ids {
                        if let Some(bytes) = clipboard::decode_entry_bytes(&id) {
                            if tx.send((id, bytes)).is_err() {
                                break;
                            }
                        }
                    }
                });
            }
        })
    };

    // SplitInspector / StageHero / ArcadeStrip live details updater
    let update_inspector: Rc<dyn Fn(usize)> = {
        let is_split = matches!(
            layout,
            LauncherLayout::SplitInspector
                | LauncherLayout::StageHero
                | LauncherLayout::ArcadeStrip
        );
        let current_actions = Rc::clone(&current_actions);
        let clip_thumbs = Rc::clone(&clip_thumbs);
        let resolve_icon = Rc::clone(&resolve_icon_widget);
        let icon_slot = inspector_icon_slot.clone();
        let badge_lbl = inspector_badge.clone();
        let title_lbl = inspector_title.clone();
        let desc_lbl = inspector_desc.clone();
        let meta_lbl = inspector_meta.clone();
        Rc::new(move |idx: usize| {
            if !is_split {
                return;
            }
            while let Some(c) = icon_slot.first_child() {
                icon_slot.remove(&c);
            }
            let act = current_actions.borrow().get(idx).cloned();
            match act {
                Some(RowAction::LaunchApp(a)) => {
                    let ico = resolve_icon(&a.icon, 64);
                    icon_slot.append(&ico);
                    badge_lbl.set_text(if a.is_action { "AÇÃO SOBERANO" } else { "APLICATIVO" });
                    title_lbl.set_text(&a.name);
                    desc_lbl.set_text(a.subtitle());
                    let cmd_preview: String = a.exec.chars().take(72).collect();
                    meta_lbl.set_text(&format!("ID: {}\nExec: {cmd_preview}", a.id));
                }
                Some(RowAction::CopyClip(c)) => {
                    match &c.kind {
                        ClipKind::Image { meta } => {
                            let pic = Picture::new();
                            pic.set_size_request(180, 108);
                            pic.set_can_shrink(true);
                            if let Some(tex) = clip_thumbs.borrow().get(&c.id) {
                                pic.set_paintable(Some(tex));
                            }
                            icon_slot.append(&pic);
                            badge_lbl.set_text("IMAGEM CLIPBOARD");
                            title_lbl.set_text("Imagem Capturada");
                            desc_lbl.set_text(meta);
                            meta_lbl.set_text(&format!("Registro cliphist #{}", c.id));
                        }
                        ClipKind::Color { hex } => {
                            let sw = DrawingArea::new();
                            sw.set_content_width(72);
                            sw.set_content_height(72);
                            let (r, g, b) = parse_hex_rgb(hex);
                            sw.set_draw_func(move |_, cr, w, h| {
                                cr.set_source_rgb(r, g, b);
                                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                                let _ = cr.fill();
                            });
                            icon_slot.append(&sw);
                            badge_lbl.set_text("COR DETECTADA");
                            title_lbl.set_text(hex);
                            desc_lbl.set_text(&c.preview);
                            meta_lbl.set_text("Enter para copiar esta cor");
                        }
                        ClipKind::Text => {
                            let ico = resolve_icon("edit-paste-symbolic", 48);
                            icon_slot.append(&ico);
                            badge_lbl.set_text("TEXTO CLIPBOARD");
                            let head: String = c.preview.chars().take(48).collect();
                            title_lbl.set_text(&head);
                            let body: String = c.preview.chars().take(200).collect();
                            desc_lbl.set_text(&body);
                            meta_lbl.set_text(&format!("{} caracteres", c.preview.chars().count()));
                        }
                    }
                }
                Some(RowAction::CopyCalc(val)) => {
                    let ico = resolve_icon("org.gnome.Calculator", 56);
                    icon_slot.append(&ico);
                    badge_lbl.set_text("CALCULADORA");
                    title_lbl.set_text(&format!("= {val}"));
                    desc_lbl.set_text("Resultado salvo no histórico desta sessão");
                    meta_lbl.set_text("Enter copia o valor para o clipboard");
                }
                Some(RowAction::FocusWindow(addr)) => {
                    let ico = resolve_icon("video-display", 56);
                    icon_slot.append(&ico);
                    badge_lbl.set_text("JANELA HYPRLAND");
                    title_lbl.set_text("Focar Janela");
                    desc_lbl.set_text("Alterna imediatamente para o workspace da janela.");
                    meta_lbl.set_text(&format!("Endereço: {addr}"));
                }
                Some(RowAction::DmenuChoice { index, text }) => {
                    badge_lbl.set_text("OPÇÃO");
                    title_lbl.set_text(&text);
                    desc_lbl.set_text("");
                    meta_lbl.set_text(&format!("Índice: {index}"));
                }
                None => {
                    let ico = resolve_icon("preferences-desktop-theme", 52);
                    icon_slot.append(&ico);
                    badge_lbl.set_text("SOBERANO");
                    title_lbl.set_text("Nenhum resultado");
                    desc_lbl.set_text("Digite para buscar apps, contas (=), clipboard (v:) ou janelas (w:).");
                    meta_lbl.set_text("");
                }
            }
        })
    };

    // Execute selected action (or inline calc when active)
    let execute_action: Rc<RefCell<Option<Rc<dyn Fn(Option<usize>)>>>> =
        Rc::new(RefCell::new(None));

    // Populate list / grid according to active mode + search query + active layout
    let rebuild_list: Rc<dyn Fn()> = {
        let active_mode = Rc::clone(&active_mode);
        let active_grid_cols = Rc::clone(&active_grid_cols);
        let opts = Rc::clone(&opts);
        let entry = entry.clone();
        let prompt_lbl = prompt_lbl.clone();
        let btn_apps = btn_apps.clone();
        let btn_clip = btn_clip.clone();
        let btn_calc = btn_calc.clone();
        let btn_wins = btn_wins.clone();
        let btn_wipe = btn_wipe.clone();
        let calc_banner = calc_banner.clone();
        let calc_value_lbl = calc_value_lbl.clone();
        let calc_bases_box = calc_bases_box.clone();
        let list_box = list_box.clone();
        let grid_box = grid_box.clone();
        let bento_hero_wrap = bento_hero_wrap.clone();
        let bento_hero_row = bento_hero_row.clone();
        let footer_left = footer_left.clone();
        let footer_right = footer_right.clone();
        let apps_data = Rc::clone(&apps_data);
        let actions_data = Rc::clone(&actions_data);
        let frecency = Rc::clone(&frecency);
        let clip_data = Rc::clone(&clip_data);
        let clip_thumbs = Rc::clone(&clip_thumbs);
        let clip_thumb_widgets = Rc::clone(&clip_thumb_widgets);
        let windows_data = Rc::clone(&windows_data);
        let windows_loaded = Rc::clone(&windows_loaded);
        let calc_history = Rc::clone(&calc_history);
        let current_actions = Rc::clone(&current_actions);
        let current_calc = Rc::clone(&current_calc);
        let last_ui_mode = Rc::clone(&last_ui_mode);
        let ensure_clipboard_loaded = Rc::clone(&ensure_clipboard_loaded);
        let resolve_icon_widget = Rc::clone(&resolve_icon_widget);
        let update_inspector = Rc::clone(&update_inspector);
        let active_category = Rc::clone(&active_category);
        let app_bento = app.clone();
        let win_bento = win.clone();

        Rc::new(move || {
            let mut mode = active_mode.get();
            let raw_query = entry.text().to_string();

            let effective_query: &str = if mode == Mode::Apps {
                if let Some(q) = raw_query.strip_prefix("v:") {
                    mode = Mode::Clipboard;
                    q.trim()
                } else if let Some(q) = raw_query.strip_prefix("w:") {
                    mode = Mode::Windows;
                    q.trim()
                } else {
                    raw_query.trim()
                }
            } else {
                raw_query.trim()
            };

            let cols = grid_columns_for_layout(layout, mode);
            active_grid_cols.set(cols);
            let use_grid = cols > 0;
            list_box.set_visible(!use_grid);
            grid_box.set_visible(use_grid);

            for (b, m) in [
                (&btn_apps, Mode::Apps),
                (&btn_clip, Mode::Clipboard),
                (&btn_calc, Mode::Calc),
                (&btn_wins, Mode::Windows),
            ] {
                if active_mode.get() == m {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            btn_wipe.set_visible(mode == Mode::Clipboard);

            if last_ui_mode.get() != Some(mode) {
                last_ui_mode.set(Some(mode));
                match mode {
                    Mode::Apps => {
                        prompt_lbl.set_text("󰀻  ❯");
                        entry.set_placeholder_text(Some(
                            "Buscar apps, > ações, = cálculo, v: clipboard, w: janelas...",
                        ));
                        footer_left.set_text(if use_grid {
                            "Setas navegar  •  Enter/Clique abrir  •  Tab modo  •  Esc sair"
                        } else {
                            "↑↓ navegar  •  Enter/Clique abrir  •  Tab alternar modo"
                        });
                    }
                    Mode::Clipboard => {
                        prompt_lbl.set_text("󰅌  ❯");
                        entry.set_placeholder_text(Some("Filtrar histórico de clipboard..."));
                        footer_left.set_text("Enter copiar  •  Delete remover item  •  Esc fechar");
                    }
                    Mode::Calc => {
                        prompt_lbl.set_text("󰃬  ❯");
                        entry.set_placeholder_text(Some(
                            "Ex: (1920-64)/2, sqrt(144), 15% of 240, 0xff + 16...",
                        ));
                        footer_left.set_text("Enter copiar e salvar no histórico  •  Esc fechar");
                    }
                    Mode::Windows => {
                        prompt_lbl.set_text("󰖲  ❯");
                        entry.set_placeholder_text(Some("Filtrar janelas abertas no Hyprland..."));
                        footer_left
                            .set_text("Enter focar janela  •  Tab alternar modo  •  Esc fechar");
                    }
                    Mode::Dmenu => {
                        let p = opts.prompt.as_deref().unwrap_or("❯");
                        prompt_lbl.set_text(p);
                        entry.set_placeholder_text(Some("Filtrar opções..."));
                        footer_left.set_text("↑↓ navegar  •  Enter selecionar  •  Esc cancelar");
                    }
                }
                if layout == LauncherLayout::TerminalDeck {
                    prompt_lbl.set_text(match mode {
                        Mode::Clipboard => "clip$",
                        Mode::Calc => "calc$",
                        Mode::Windows => "win$",
                        _ => "$",
                    });
                }
            }

            // Clear previous items from both containers
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
            while let Some(child) = grid_box.first_child() {
                grid_box.remove(&child);
            }
            clip_thumb_widgets.borrow_mut().clear();
            current_actions.borrow_mut().clear();
            bento_hero_wrap.set_visible(false);

            // Evaluate calculator when in Apps or Calc mode
            let calc_res = match mode {
                Mode::Calc => calc::evaluate_query(effective_query, true),
                Mode::Apps => calc::evaluate_query(effective_query, false),
                _ => None,
            };
            if let Some(res) = &calc_res {
                calc_banner.set_visible(true);
                calc_value_lbl.set_text(&format!("= {}", res.formatted));
                if mode == Mode::Calc {
                    calc_value_lbl.remove_css_class("calc-inline-value");
                    calc_value_lbl.add_css_class("calc-big-value");
                } else {
                    calc_value_lbl.remove_css_class("calc-big-value");
                    calc_value_lbl.add_css_class("calc-inline-value");
                }
                while let Some(c) = calc_bases_box.first_child() {
                    calc_bases_box.remove(&c);
                }
                if let Some(h) = &res.hex {
                    let lbl = Label::new(Some(&format!("HEX {h}")));
                    lbl.add_css_class("calc-base-pill");
                    calc_bases_box.append(&lbl);
                }
                if let Some(b) = &res.bin {
                    let lbl = Label::new(Some(&format!("BIN {b}")));
                    lbl.add_css_class("calc-base-pill");
                    calc_bases_box.append(&lbl);
                }
                calc_bases_box.set_visible(res.hex.is_some() || res.bin.is_some());
            } else {
                calc_banner.set_visible(false);
            }
            *current_calc.borrow_mut() = calc_res.clone();

            match mode {
                Mode::Apps => {
                    let only_actions = effective_query.starts_with('>');
                    let q = effective_query.trim_start_matches('>').trim();
                    let cat_filter = *active_category.borrow();
                    let mut scored: Vec<(i32, AppEntry)> = Vec::new();

                    if !only_actions {
                        for app in apps_data.borrow().iter() {
                            if layout == LauncherLayout::CategoryHub
                                && cat_filter != "Todos"
                                && app.primary_category() != cat_filter
                            {
                                continue;
                            }
                            let best = [
                                fuzzy_score(q, &app.name),
                                fuzzy_score(q, &app.generic_name).map(|s| s - 200),
                                fuzzy_score(q, &app.keywords).map(|s| s - 350),
                                fuzzy_score(q, &app.id).map(|s| s - 450),
                            ]
                            .into_iter()
                            .flatten()
                            .max();
                            if let Some(mut sc) = best {
                                let uses = frecency.get(&app.id).copied().unwrap_or(0) as i32;
                                sc += (uses.min(50)) * 45;
                                scored.push((sc, app.clone()));
                            }
                        }
                    }

                    if only_actions || !q.is_empty() {
                        for act in actions_data.iter() {
                            let best = [
                                fuzzy_score(q, &act.name),
                                fuzzy_score(q, &act.keywords).map(|s| s - 150),
                                fuzzy_score(q, &act.comment).map(|s| s - 300),
                            ]
                            .into_iter()
                            .flatten()
                            .max();
                            if let Some(mut sc) = best {
                                if only_actions {
                                    sc += 1_000;
                                }
                                scored.push((sc, act.clone()));
                            }
                        }
                    }

                    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));

                    // Bento Deck & Dual Shelf top hero strip for most-used apps when search is empty
                    let mut bento_hero_skip = 0usize;
                    let hero_take = match layout {
                        LauncherLayout::BentoDeck => 4,
                        LauncherLayout::DualShelf => 5,
                        _ => 0,
                    };
                    if hero_take > 0 && q.is_empty() && scored.len() > hero_take {
                        while let Some(c) = bento_hero_row.first_child() {
                            bento_hero_row.remove(&c);
                        }
                        for (_, hero_app) in scored.iter().take(hero_take) {
                            let btn = Button::new();
                            btn.set_focusable(false);
                            if layout == LauncherLayout::DualShelf {
                                btn.add_css_class("shelf-pin-card");
                                let vbox = GtkBox::new(Orientation::Vertical, 5);
                                let ico = resolve_icon_widget(&hero_app.icon, 38);
                                ico.set_halign(Align::Center);
                                let lbl = Label::new(Some(&hero_app.name));
                                lbl.add_css_class("grid-tile-title");
                                lbl.set_halign(Align::Center);
                                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                lbl.set_max_width_chars(13);
                                vbox.append(&ico);
                                vbox.append(&lbl);
                                btn.set_child(Some(&vbox));
                            } else {
                                btn.add_css_class("bento-hero-card");
                                let hbox = GtkBox::new(Orientation::Horizontal, 8);
                                let ico = resolve_icon_widget(&hero_app.icon, 28);
                                let lbl = Label::new(Some(&hero_app.name));
                                lbl.add_css_class("grid-tile-title");
                                lbl.set_halign(Align::Start);
                                lbl.set_hexpand(true);
                                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                hbox.append(&ico);
                                hbox.append(&lbl);
                                btn.set_child(Some(&hbox));
                            }

                            let app_clone = hero_app.clone();
                            let win_c = win_bento.clone();
                            let app_c = app_bento.clone();
                            btn.connect_clicked(move |_| {
                                win_c.set_visible(false);
                                desktop::record_launch(&app_clone.id);
                                desktop::launch_app(&app_clone);
                                app_c.quit();
                            });
                            bento_hero_row.append(&btn);
                        }
                        bento_hero_wrap.set_visible(true);
                        bento_hero_skip = hero_take;
                    }

                    let total = scored.len();
                    let limit = max_apps_for_layout(layout);
                    for (row_pos, (_, app_entry)) in scored
                        .into_iter()
                        .skip(bento_hero_skip)
                        .take(limit)
                        .enumerate()
                    {
                        if use_grid {
                            let tile = match layout {
                                LauncherLayout::GnomeGrid => {
                                    let bx = GtkBox::new(Orientation::Vertical, 8);
                                    bx.add_css_class("grid-tile");
                                    bx.set_halign(Align::Fill);
                                    let ico = resolve_icon_widget(&app_entry.icon, 52);
                                    ico.set_halign(Align::Center);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(15);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx
                                }
                                LauncherLayout::AndroidDrawer => {
                                    let bx = GtkBox::new(Orientation::Vertical, 6);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("compact-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 42);
                                    ico.set_halign(Align::Center);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(14);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx
                                }
                                LauncherLayout::CommandBar | LauncherLayout::BottomStrip => {
                                    let bx = GtkBox::new(Orientation::Horizontal, 6);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("cmd-pill-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 20);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(18);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx
                                }
                                LauncherLayout::DynamicIsland | LauncherLayout::CategoryHub => {
                                    let bx = GtkBox::new(Orientation::Vertical, 6);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("compact-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 44);
                                    ico.set_halign(Align::Center);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(14);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx
                                }
                                LauncherLayout::ArcadeStrip => {
                                    let bx = GtkBox::new(Orientation::Vertical, 8);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("arcade-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 52);
                                    ico.set_halign(Align::Center);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(16);
                                    let cat_lbl = Label::new(Some(app_entry.primary_category()));
                                    cat_lbl.add_css_class("row-badge");
                                    cat_lbl.set_halign(Align::Center);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx.append(&cat_lbl);
                                    bx
                                }
                                LauncherLayout::RadialOrbit => {
                                    let bx = GtkBox::new(Orientation::Vertical, 6);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("radial-tile");
                                    let ring = GtkBox::new(Orientation::Vertical, 0);
                                    ring.add_css_class("radial-icon-ring");
                                    ring.set_halign(Align::Center);
                                    let ico = resolve_icon_widget(&app_entry.icon, 36);
                                    ring.append(&ico);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(14);
                                    bx.append(&ring);
                                    bx.append(&lbl);
                                    bx
                                }
                                LauncherLayout::TacticalHud => {
                                    let bx = GtkBox::new(Orientation::Horizontal, 8);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("compact-tile");
                                    let idx_lbl = Label::new(Some(&format!("{:02}", row_pos + 1)));
                                    idx_lbl.add_css_class("term-index");
                                    idx_lbl.set_valign(Align::Center);
                                    let ico = resolve_icon_widget(&app_entry.icon, 28);
                                    let col = GtkBox::new(Orientation::Vertical, 1);
                                    col.set_hexpand(true);
                                    let title = Label::new(Some(&app_entry.name));
                                    title.add_css_class("row-title");
                                    title.set_halign(Align::Start);
                                    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    let sub = Label::new(Some(app_entry.subtitle()));
                                    sub.add_css_class("row-sub");
                                    sub.set_halign(Align::Start);
                                    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    col.append(&title);
                                    col.append(&sub);
                                    let badge = Label::new(Some(app_entry.primary_category()));
                                    badge.add_css_class("row-badge");
                                    badge.set_valign(Align::Center);
                                    bx.append(&idx_lbl);
                                    bx.append(&ico);
                                    bx.append(&col);
                                    bx.append(&badge);
                                    bx
                                }
                                LauncherLayout::CornerPad => {
                                    let bx = GtkBox::new(Orientation::Vertical, 4);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("compact-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 34);
                                    ico.set_halign(Align::Center);
                                    let lbl = Label::new(Some(&app_entry.name));
                                    lbl.add_css_class("grid-tile-title");
                                    lbl.set_halign(Align::Center);
                                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    lbl.set_max_width_chars(13);
                                    bx.append(&ico);
                                    bx.append(&lbl);
                                    bx
                                }
                                _ => {
                                    // StartTray & BentoDeck 2-column rich cards
                                    let bx = GtkBox::new(Orientation::Horizontal, 10);
                                    bx.add_css_class("grid-tile");
                                    bx.add_css_class("compact-tile");
                                    let ico = resolve_icon_widget(&app_entry.icon, 32);
                                    let col = GtkBox::new(Orientation::Vertical, 1);
                                    col.set_hexpand(true);
                                    let title = Label::new(Some(&app_entry.name));
                                    title.add_css_class("row-title");
                                    title.set_halign(Align::Start);
                                    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    let sub = Label::new(Some(app_entry.subtitle()));
                                    sub.add_css_class("row-sub");
                                    sub.set_halign(Align::Start);
                                    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                    col.append(&title);
                                    col.append(&sub);
                                    bx.append(&ico);
                                    bx.append(&col);
                                    if app_entry.is_action {
                                        let badge = Label::new(Some("SOBERANO"));
                                        badge.add_css_class("row-badge");
                                        badge.set_valign(Align::Center);
                                        bx.append(&badge);
                                    }
                                    bx
                                }
                            };
                            let child = FlowBoxChild::new();
                            child.set_child(Some(&tile));
                            grid_box.insert(&child, -1);
                        } else {
                            let row_box = GtkBox::new(Orientation::Horizontal, 10);
                            row_box.add_css_class("launcher-row");

                            if layout == LauncherLayout::TerminalDeck {
                                let idx_lbl = Label::new(Some(&format!("{:02}", row_pos + 1)));
                                idx_lbl.add_css_class("term-index");
                                idx_lbl.set_valign(Align::Center);
                                row_box.append(&idx_lbl);
                            }

                            let icon = resolve_icon_widget(&app_entry.icon, 28);
                            row_box.append(&icon);

                            let text_col = GtkBox::new(Orientation::Vertical, 1);
                            text_col.set_hexpand(true);
                            let title = Label::new(Some(&app_entry.name));
                            title.add_css_class("row-title");
                            title.set_halign(Align::Start);
                            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                            let sub = Label::new(Some(app_entry.subtitle()));
                            sub.add_css_class("row-sub");
                            sub.set_halign(Align::Start);
                            sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                            text_col.append(&title);
                            text_col.append(&sub);
                            row_box.append(&text_col);

                            if app_entry.is_action {
                                let badge = Label::new(Some("SOBERANO"));
                                badge.add_css_class("row-badge");
                                badge.set_valign(Align::Center);
                                row_box.append(&badge);
                            }

                            let row = ListBoxRow::new();
                            row.set_child(Some(&row_box));
                            list_box.append(&row);
                        }
                        current_actions
                            .borrow_mut()
                            .push(RowAction::LaunchApp(app_entry));
                    }
                    footer_right.set_text(&format!(
                        "{total} itens  •  {}",
                        layout.meta().title
                    ));
                }
                Mode::Clipboard => {
                    ensure_clipboard_loaded(false);
                    let entries = clip_data.borrow();
                    let mut count = 0usize;
                    let thumbs_map = clip_thumbs.borrow();
                    for item in entries.iter() {
                        if !effective_query.is_empty()
                            && fuzzy_score(effective_query, &item.preview).is_none()
                        {
                            continue;
                        }
                        if count >= 50 {
                            break;
                        }
                        let row_box = GtkBox::new(Orientation::Horizontal, 10);
                        row_box.add_css_class("launcher-row");

                        match &item.kind {
                            ClipKind::Image { meta } => {
                                let pic = Picture::new();
                                pic.add_css_class("clip-thumb");
                                pic.set_size_request(72, 46);
                                pic.set_can_shrink(true);
                                if let Some(tex) = thumbs_map.get(&item.id) {
                                    pic.set_paintable(Some(tex));
                                }
                                clip_thumb_widgets
                                    .borrow_mut()
                                    .insert(item.id.clone(), pic.clone());
                                row_box.append(&pic);

                                let col = GtkBox::new(Orientation::Vertical, 2);
                                col.set_hexpand(true);
                                let title = Label::new(Some("Imagem capturada"));
                                title.add_css_class("row-title");
                                title.set_halign(Align::Start);
                                let sub = Label::new(Some(meta));
                                sub.add_css_class("row-sub");
                                sub.set_halign(Align::Start);
                                col.append(&title);
                                col.append(&sub);
                                row_box.append(&col);

                                let badge = Label::new(Some("IMG"));
                                badge.add_css_class("row-badge");
                                badge.set_valign(Align::Center);
                                row_box.append(&badge);
                            }
                            ClipKind::Color { hex } => {
                                let swatch = DrawingArea::new();
                                swatch.add_css_class("clip-swatch");
                                swatch.set_content_width(28);
                                swatch.set_content_height(28);
                                let (r, g, b) = parse_hex_rgb(hex);
                                swatch.set_draw_func(move |_, cr, w, h| {
                                    cr.set_source_rgb(r, g, b);
                                    cr.rectangle(0.0, 0.0, w as f64, h as f64);
                                    let _ = cr.fill();
                                });
                                row_box.append(&swatch);

                                let col = GtkBox::new(Orientation::Vertical, 2);
                                col.set_hexpand(true);
                                let title = Label::new(Some(&item.preview));
                                title.add_css_class("row-title");
                                title.set_halign(Align::Start);
                                let sub = Label::new(Some(&format!("Cor detectada • {hex}")));
                                sub.add_css_class("row-sub");
                                sub.set_halign(Align::Start);
                                col.append(&title);
                                col.append(&sub);
                                row_box.append(&col);
                            }
                            ClipKind::Text => {
                                let icon = resolve_icon_widget("edit-paste-symbolic", 18);
                                row_box.append(&icon);

                                let single_line = item
                                    .preview
                                    .replace('\n', " ↵ ")
                                    .chars()
                                    .take(120)
                                    .collect::<String>();
                                let title = Label::new(Some(&single_line));
                                title.add_css_class("row-title");
                                title.set_halign(Align::Start);
                                title.set_hexpand(true);
                                title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                row_box.append(&title);
                            }
                        }

                        let row = ListBoxRow::new();
                        row.set_child(Some(&row_box));
                        list_box.append(&row);
                        current_actions
                            .borrow_mut()
                            .push(RowAction::CopyClip(item.clone()));
                        count += 1;
                    }
                    if count == 0 {
                        let empty = Label::new(Some(
                            "Histórico vazio ou nenhum item corresponde ao filtro.",
                        ));
                        empty.add_css_class("empty-hint");
                        list_box.append(&empty);
                    }
                    footer_right.set_text(&format!("{count} entradas"));
                }
                Mode::Calc => {
                    let hist = calc_history.borrow();
                    if hist.is_empty() {
                        let help = Label::new(Some(
                            "Funções: sqrt, sin, cos, tan, abs, ln, log10, log2, pow, min, max, pi, e, 0xFF, 15% of 240",
                        ));
                        help.add_css_class("empty-hint");
                        help.set_wrap(true);
                        list_box.append(&help);
                    } else {
                        for (expr, res) in hist.iter().rev() {
                            let row_box = GtkBox::new(Orientation::Horizontal, 10);
                            row_box.add_css_class("launcher-row");
                            let left = Label::new(Some(expr));
                            left.add_css_class("row-sub");
                            left.set_halign(Align::Start);
                            left.set_hexpand(true);
                            let right = Label::new(Some(&format!("= {res}")));
                            right.add_css_class("row-title");
                            right.set_halign(Align::End);
                            row_box.append(&left);
                            row_box.append(&right);

                            let row = ListBoxRow::new();
                            row.set_child(Some(&row_box));
                            list_box.append(&row);
                            current_actions
                                .borrow_mut()
                                .push(RowAction::CopyCalc(res.clone()));
                        }
                    }
                    footer_right.set_text(&format!("{} no histórico", hist.len()));
                }
                Mode::Windows => {
                    if !windows_loaded.get() {
                        *windows_data.borrow_mut() = query_hypr_windows();
                        windows_loaded.set(true);
                    }
                    let wins = windows_data.borrow();
                    let mut count = 0usize;
                    for w in wins.iter() {
                        let hay = format!("{} {} ws{}", w.title, w.class, w.workspace_id);
                        if !effective_query.is_empty()
                            && fuzzy_score(effective_query, &hay).is_none()
                        {
                            continue;
                        }
                        let row_box = GtkBox::new(Orientation::Horizontal, 10);
                        row_box.add_css_class("launcher-row");

                        let icon = resolve_icon_widget(&w.class.to_lowercase(), 24);
                        row_box.append(&icon);

                        let col = GtkBox::new(Orientation::Vertical, 1);
                        col.set_hexpand(true);
                        let title = Label::new(Some(if w.title.is_empty() {
                            &w.class
                        } else {
                            &w.title
                        }));
                        title.add_css_class("row-title");
                        title.set_halign(Align::Start);
                        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                        let sub = Label::new(Some(&w.class));
                        sub.add_css_class("row-sub");
                        sub.set_halign(Align::Start);

                        col.append(&title);
                        col.append(&sub);
                        row_box.append(&col);

                        let ws_lbl = if w.workspace_name.is_empty() {
                            format!("WS {}", w.workspace_id)
                        } else {
                            format!("WS {}", w.workspace_name)
                        };
                        let badge = Label::new(Some(&ws_lbl));
                        badge.add_css_class("row-badge");
                        badge.set_valign(Align::Center);
                        row_box.append(&badge);

                        let row = ListBoxRow::new();
                        row.set_child(Some(&row_box));
                        list_box.append(&row);
                        current_actions
                            .borrow_mut()
                            .push(RowAction::FocusWindow(w.address.clone()));
                        count += 1;
                    }
                    if count == 0 {
                        let empty = Label::new(Some("Nenhuma janela corresponde ao filtro."));
                        empty.add_css_class("empty-hint");
                        list_box.append(&empty);
                    }
                    footer_right.set_text(&format!("{count} janelas"));
                }
                Mode::Dmenu => {
                    let mut scored: Vec<(i32, usize, &String)> = Vec::new();
                    for (idx, line) in opts.dmenu_items.iter().enumerate() {
                        if let Some(sc) = fuzzy_score(effective_query, line) {
                            scored.push((sc, idx, line));
                        }
                    }
                    if !effective_query.is_empty() {
                        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                    }
                    let count = scored.len();
                    for (_, idx, line) in scored.into_iter().take(60) {
                        let row_box = GtkBox::new(Orientation::Horizontal, 8);
                        row_box.add_css_class("launcher-row");
                        let lbl = Label::new(Some(line));
                        lbl.add_css_class("row-title");
                        lbl.set_halign(Align::Start);
                        lbl.set_hexpand(true);
                        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                        row_box.append(&lbl);

                        let row = ListBoxRow::new();
                        row.set_child(Some(&row_box));
                        list_box.append(&row);
                        current_actions.borrow_mut().push(RowAction::DmenuChoice {
                            index: idx,
                            text: line.clone(),
                        });
                    }
                    footer_right.set_text(&format!("{count} opções"));
                }
            }

            if !current_actions.borrow().is_empty() {
                if use_grid {
                    if let Some(first) = grid_box.child_at_index(0) {
                        grid_box.select_child(&first);
                    }
                } else if let Some(first) = list_box.row_at_index(0) {
                    list_box.select_row(Some(&first));
                }
                update_inspector(0);
            } else {
                update_inspector(usize::MAX);
            }
        })
    };

    // Populate execute_action closure
    {
        let app = app.clone();
        let win = win.clone();
        let entry = entry.clone();
        let active_mode = Rc::clone(&active_mode);
        let opts = Rc::clone(&opts);
        let current_actions = Rc::clone(&current_actions);
        let current_calc = Rc::clone(&current_calc);
        let calc_history = Rc::clone(&calc_history);
        let dmenu_result = Rc::clone(&dmenu_result);
        let rebuild_list = Rc::clone(&rebuild_list);

        *execute_action.borrow_mut() = Some(Rc::new(move |idx_opt: Option<usize>| {
            let mode = active_mode.get();

            if mode == Mode::Calc && idx_opt.is_none() {
                if let Some(res) = current_calc.borrow().clone() {
                    let expr = entry.text().trim().to_string();
                    clipboard::copy_text_async(res.formatted.clone());
                    notify(
                        "Calculadora Soberano",
                        &format!("{expr} = {} (copiado)", res.formatted),
                    );
                    calc_history.borrow_mut().push((expr, res.formatted));
                    entry.set_text("");
                    rebuild_list();
                    return;
                }
            }

            if mode == Mode::Apps {
                let raw = entry.text();
                let explicit_eq = raw.trim().starts_with('=');
                if (explicit_eq || current_actions.borrow().is_empty())
                    && current_calc.borrow().is_some()
                {
                    if let Some(res) = current_calc.borrow().clone() {
                        win.set_visible(false);
                        clipboard::copy_text_async(res.formatted.clone());
                        notify(
                            "Calculadora Soberano",
                            &format!("Resultado {} copiado!", res.formatted),
                        );
                        app.quit();
                        return;
                    }
                }
            }

            let idx = idx_opt.unwrap_or(0);
            let act = current_actions.borrow().get(idx).cloned();
            match act {
                Some(RowAction::LaunchApp(a)) => {
                    win.set_visible(false);
                    desktop::record_launch(&a.id);
                    desktop::launch_app(&a);
                    app.quit();
                }
                Some(RowAction::CopyCalc(val)) => {
                    clipboard::copy_text_async(val.clone());
                    notify("Calculadora Soberano", &format!("{val} copiado!"));
                    if mode != Mode::Calc {
                        win.set_visible(false);
                        app.quit();
                    }
                }
                Some(RowAction::CopyClip(entry_item)) => {
                    win.set_visible(false);
                    clipboard::copy_entry_async(entry_item);
                    app.quit();
                }
                Some(RowAction::FocusWindow(addr)) => {
                    win.set_visible(false);
                    if !addr.is_empty()
                        && addr
                            .chars()
                            .all(|c| c.is_ascii_hexdigit() || c == 'x' || c == 'X')
                    {
                        let lua = format!(
                            "for _, w in ipairs(hl.get_windows()) do if tostring(w.address) == \"{addr}\" then hl.dispatch(hl.dsp.focus({{ window = w }})) break end end"
                        );
                        let script = format!(
                            "hyprctl eval '{lua}' >/dev/null 2>&1 || hyprctl dispatch focuswindow 'address:{addr}' >/dev/null 2>&1"
                        );
                        let _ = Command::new("sh")
                            .args(["-c", &script])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn();
                    }
                    app.quit();
                }
                Some(RowAction::DmenuChoice { index, text }) => {
                    let out = if opts.index_output {
                        index.to_string()
                    } else {
                        text
                    };
                    *dmenu_result.borrow_mut() = Some(out);
                    win.set_visible(false);
                    app.quit();
                }
                None => {}
            }
        }));
    }

    let invoke_action: Rc<dyn Fn(Option<usize>)> = {
        let exec_rc = Rc::clone(&execute_action);
        Rc::new(move |idx| {
            if let Some(f) = exec_rc.borrow().as_ref() {
                f(idx);
            }
        })
    };

    // Wire mode tab buttons
    for (btn, target) in [
        (&btn_apps, Mode::Apps),
        (&btn_clip, Mode::Clipboard),
        (&btn_calc, Mode::Calc),
        (&btn_wins, Mode::Windows),
    ] {
        let active_mode = Rc::clone(&active_mode);
        let rebuild = Rc::clone(&rebuild_list);
        let entry = entry.clone();
        btn.connect_clicked(move |_| {
            active_mode.set(target);
            play_launcher_sound("workspace", sound_enabled);
            entry.grab_focus();
            rebuild();
        });
    }

    // Wire CategoryHub sidebar filter buttons
    if layout == LauncherLayout::CategoryHub {
        let btns_snapshot = cat_buttons.borrow().clone();
        for (cat_key, btn) in btns_snapshot {
            let active_cat = Rc::clone(&active_category);
            let active_mode = Rc::clone(&active_mode);
            let all_btns = Rc::clone(&cat_buttons);
            let rebuild = Rc::clone(&rebuild_list);
            let entry = entry.clone();
            btn.connect_clicked(move |_| {
                *active_cat.borrow_mut() = cat_key;
                active_mode.set(Mode::Apps);
                for (k, b) in all_btns.borrow().iter() {
                    if *k == cat_key {
                        b.add_css_class("active");
                    } else {
                        b.remove_css_class("active");
                    }
                }
                play_launcher_sound("workspace", sound_enabled);
                entry.grab_focus();
                rebuild();
            });
        }
    }

    // Wire Wipe button in Clipboard mode
    {
        let ensure_clip = Rc::clone(&ensure_clipboard_loaded);
        let rebuild = Rc::clone(&rebuild_list);
        let thumbs = Rc::clone(&clip_thumbs);
        btn_wipe.connect_clicked(move |_| {
            if clipboard::wipe_history() {
                thumbs.borrow_mut().clear();
                ensure_clip(true);
                rebuild();
                notify("Clipboard Soberano", "Histórico limpo com sucesso.");
            }
        });
    }

    // Wire search entry updates & Enter activation
    {
        let rebuild = Rc::clone(&rebuild_list);
        entry.connect_changed(move |_| {
            rebuild();
        });
    }
    {
        let invoke = Rc::clone(&invoke_action);
        let list_box = list_box.clone();
        let grid_box = grid_box.clone();
        let active_mode = Rc::clone(&active_mode);
        let active_grid_cols = Rc::clone(&active_grid_cols);
        entry.connect_activate(move |_| {
            if active_mode.get() == Mode::Calc {
                invoke(None);
            } else if active_grid_cols.get() > 0 {
                let idx = grid_box
                    .selected_children()
                    .first()
                    .map(|c| c.index().max(0) as usize);
                invoke(idx);
            } else {
                let idx = list_box
                    .selected_row()
                    .map(|r| r.index().max(0) as usize);
                invoke(idx);
            }
        });
    }

    // Wire mouse clicks on list rows, grid tiles, and SplitInspector launch button
    {
        let invoke = Rc::clone(&invoke_action);
        list_box.connect_row_activated(move |_, row| {
            invoke(Some(row.index().max(0) as usize));
        });
    }
    {
        let upd = Rc::clone(&update_inspector);
        list_box.connect_row_selected(move |_, row_opt| {
            if let Some(row) = row_opt {
                upd(row.index().max(0) as usize);
            }
        });
    }
    {
        let invoke = Rc::clone(&invoke_action);
        grid_box.connect_child_activated(move |_, child| {
            invoke(Some(child.index().max(0) as usize));
        });
    }
    {
        let invoke = Rc::clone(&invoke_action);
        let list_box = list_box.clone();
        let grid_box = grid_box.clone();
        let active_grid_cols = Rc::clone(&active_grid_cols);
        inspector_launch_btn.connect_clicked(move |_| {
            let idx = if active_grid_cols.get() > 0 {
                grid_box
                    .selected_children()
                    .first()
                    .map(|c| c.index().max(0) as usize)
            } else {
                list_box
                    .selected_row()
                    .map(|r| r.index().max(0) as usize)
            };
            invoke(idx);
        });
    }
    {
        let upd = Rc::clone(&update_inspector);
        grid_box.connect_selected_children_changed(move |gb| {
            if let Some(child) = gb.selected_children().first() {
                upd(child.index().max(0) as usize);
            }
        });
    }

    // Keyboard navigation controller (capture phase)
    let key_ctl = EventControllerKey::new();
    key_ctl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let app = app.clone();
        let list_box = list_box.clone();
        let grid_box = grid_box.clone();
        let scroll = scroll.clone();
        let entry = entry.clone();
        let active_mode = Rc::clone(&active_mode);
        let active_grid_cols = Rc::clone(&active_grid_cols);
        let current_actions = Rc::clone(&current_actions);
        let clip_data = Rc::clone(&clip_data);
        let rebuild = Rc::clone(&rebuild_list);
        let is_dmenu = opts.mode == Mode::Dmenu;

        key_ctl.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let cols = active_grid_cols.get();
            let step_grid = |delta: i32| {
                move_grid_selection(&grid_box, &scroll, delta);
            };
            match key {
                gdk::Key::Escape => {
                    app.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down | gdk::Key::KP_Down => {
                    if cols > 0 {
                        step_grid(cols);
                    } else {
                        move_list_selection(&list_box, &scroll, 1);
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::Up | gdk::Key::KP_Up => {
                    if cols > 0 {
                        step_grid(-cols);
                    } else {
                        move_list_selection(&list_box, &scroll, -1);
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::Right | gdk::Key::KP_Right if cols > 0 && entry.text().is_empty() => {
                    step_grid(1);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Left | gdk::Key::KP_Left if cols > 0 && entry.text().is_empty() => {
                    step_grid(-1);
                    return glib::Propagation::Stop;
                }
                gdk::Key::n if ctrl => {
                    if cols > 0 {
                        step_grid(1);
                    } else {
                        move_list_selection(&list_box, &scroll, 1);
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::p if ctrl => {
                    if cols > 0 {
                        step_grid(-1);
                    } else {
                        move_list_selection(&list_box, &scroll, -1);
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::Tab if !is_dmenu => {
                    let next = match active_mode.get() {
                        Mode::Apps => Mode::Clipboard,
                        Mode::Clipboard => Mode::Calc,
                        Mode::Calc => Mode::Windows,
                        Mode::Windows => Mode::Apps,
                        Mode::Dmenu => Mode::Dmenu,
                    };
                    active_mode.set(next);
                    play_launcher_sound("workspace", sound_enabled);
                    entry.grab_focus();
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::ISO_Left_Tab if !is_dmenu => {
                    let prev = match active_mode.get() {
                        Mode::Apps => Mode::Windows,
                        Mode::Clipboard => Mode::Apps,
                        Mode::Calc => Mode::Clipboard,
                        Mode::Windows => Mode::Calc,
                        Mode::Dmenu => Mode::Dmenu,
                    };
                    active_mode.set(prev);
                    play_launcher_sound("workspace", sound_enabled);
                    entry.grab_focus();
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::_1 if ctrl && !is_dmenu => {
                    active_mode.set(Mode::Apps);
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::_2 if ctrl && !is_dmenu => {
                    active_mode.set(Mode::Clipboard);
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::_3 if ctrl && !is_dmenu => {
                    active_mode.set(Mode::Calc);
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::_4 if ctrl && !is_dmenu => {
                    active_mode.set(Mode::Windows);
                    rebuild();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Delete if active_mode.get() == Mode::Clipboard => {
                    if let Some(row) = list_box.selected_row() {
                        let idx = row.index().max(0) as usize;
                        let target_id = match current_actions.borrow().get(idx) {
                            Some(RowAction::CopyClip(c)) => Some(c.id.clone()),
                            _ => None,
                        };
                        if let Some(id) = target_id {
                            if clipboard::delete_entry(&id) {
                                clip_data.borrow_mut().retain(|c| c.id != id);
                                rebuild();
                            }
                            return glib::Propagation::Stop;
                        }
                    }
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(key_ctl);

    rebuild_list();
    play_launcher_sound("open", sound_enabled);
    win.present();
    entry.grab_focus();
}

fn move_list_selection(list_box: &ListBox, scroll: &ScrolledWindow, delta: i32) {
    let mut total = 0i32;
    while list_box.row_at_index(total).is_some() {
        total += 1;
    }
    if total == 0 {
        return;
    }
    let cur = list_box.selected_row().map(|r| r.index()).unwrap_or(0);
    let next = (cur + delta).rem_euclid(total);
    if let Some(row) = list_box.row_at_index(next) {
        list_box.select_row(Some(&row));
        if let Some(bounds) = row.compute_bounds(list_box) {
            let vadj = scroll.vadjustment();
            let top = bounds.y() as f64;
            let bottom = top + bounds.height() as f64;
            let cur_val = vadj.value();
            let page = vadj.page_size();
            if top < cur_val {
                vadj.set_value(top);
            } else if bottom > cur_val + page {
                vadj.set_value((bottom - page).max(0.0));
            }
        }
    }
}

fn move_grid_selection(grid_box: &FlowBox, scroll: &ScrolledWindow, delta: i32) {
    let mut total = 0i32;
    while grid_box.child_at_index(total).is_some() {
        total += 1;
    }
    if total == 0 {
        return;
    }
    let cur = grid_box
        .selected_children()
        .first()
        .map(|c| c.index())
        .unwrap_or(0);
    let next = (cur + delta).rem_euclid(total);
    if let Some(child) = grid_box.child_at_index(next) {
        grid_box.select_child(&child);
        if let Some(bounds) = child.compute_bounds(grid_box) {
            let vadj = scroll.vadjustment();
            let top = bounds.y() as f64;
            let bottom = top + bounds.height() as f64;
            let cur_val = vadj.value();
            let page = vadj.page_size();
            if top < cur_val {
                vadj.set_value(top);
            } else if bottom > cur_val + page {
                vadj.set_value((bottom - page).max(0.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dmenu_and_layout_flags() {
        let opts = parse_args([
            "soberano-launcher-rs".into(),
            "--dmenu".into(),
            "-p".into(),
            "Tema ❯ ".into(),
            "-w".into(),
            "54".into(),
            "-l".into(),
            "12".into(),
            "--index".into(),
            "--layout".into(),
            "gnome-grid".into(),
            "--material=neon".into(),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(opts.mode, Mode::Dmenu);
        assert_eq!(opts.prompt.as_deref(), Some("Tema ❯ "));
        assert_eq!(opts.width_chars, Some(54));
        assert_eq!(opts.lines, Some(12));
        assert!(opts.index_output);
        assert_eq!(opts.layout_override, Some(LauncherLayout::GnomeGrid));
        assert_eq!(opts.material_override, Some(LauncherMaterial::Neon));
    }

    #[test]
    fn builds_css_for_all_layouts_and_materials() {
        for lm in soberano_theme_style::LAUNCHER_LAYOUTS {
            let css = style::build_css(lm.layout, None);
            assert!(css.contains(layout_css_class(lm.layout)));
            for mm in soberano_theme_style::LAUNCHER_MATERIALS {
                let css_m = style::build_css(lm.layout, Some(mm.material));
                assert!(css_m.contains(".launcher-shell"));
            }
        }
    }
}
