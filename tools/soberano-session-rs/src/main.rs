//! Soberano Session — native visual Session & Power Overlay (Lock / Suspend / Hibernate S4 /
//! Reboot / Poweroff / Logout) adapted to all 48 themes via `soberano-theme-style`.

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, Button, CssProvider, EventControllerKey, GestureClick,
    Grid, Label, Orientation, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use soberano_theme_style::{load_matugen_gtk_css, ThemeUiStyle};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.session";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EAC_HELPER_INSTALL_PATH: &str = "/usr/local/lib/soberano-eac-sandbox/soberano-eac-helper";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionAction {
    Lock,
    Suspend,
    Hibernate,
    Reboot,
    Poweroff,
    Logout,
    BootEac,
}

impl SessionAction {
    fn key_hint(self) -> &'static str {
        match self {
            Self::Lock => "L",
            Self::Suspend => "S",
            Self::Hibernate => "H",
            Self::Reboot => "R",
            Self::Poweroff => "P",
            Self::Logout => "E",
            Self::BootEac => "K",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Lock => "󰌾",
            Self::Suspend => "󰤄",
            Self::Hibernate => "󰋊",
            Self::Reboot => "󰜉",
            Self::Poweroff => "󰐥",
            Self::Logout => "󰍃",
            Self::BootEac => "󰒘",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Lock => "Bloquear",
            Self::Suspend => "Suspender",
            Self::Hibernate => "Hibernar S4",
            Self::Reboot => "Reiniciar",
            Self::Poweroff => "Desligar",
            Self::Logout => "Encerrar Sessão",
            Self::BootEac => "Kernel EAC",
        }
    }

    fn needs_confirm(self) -> bool {
        matches!(
            self,
            Self::Reboot | Self::Poweroff | Self::Logout | Self::BootEac
        )
    }

    fn is_destructive(self) -> bool {
        matches!(self, Self::Reboot | Self::Poweroff)
    }
}

/// Interpreta a chave SOBERANO_EAC_SANDBOX em `features.conf` (opt-in da opção Fortnite).
fn eac_feature_enabled_in(contents: &str) -> bool {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            if key.trim() == "SOBERANO_EAC_SANDBOX" {
                let val = val
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_ascii_lowercase();
                return matches!(val.as_str(), "enabled" | "true" | "1" | "on");
            }
        }
    }
    false
}

fn features_conf_path() -> PathBuf {
    let base = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config")
        });
    base.join("soberano").join("features.conf")
}

fn eac_feature_enabled() -> bool {
    fs::read_to_string(features_conf_path())
        .map(|s| eac_feature_enabled_in(&s))
        .unwrap_or(false)
}

fn resolve_eac_helper_path() -> Option<PathBuf> {
    let installed = PathBuf::from(EAC_HELPER_INSTALL_PATH);
    if installed.is_file() {
        return Some(installed);
    }
    let home = env::var("HOME").ok()?;
    [
        PathBuf::from(&home).join("dotfiles/scripts/soberano-eac-helper"),
        PathBuf::from(&home).join(".local/bin/soberano-eac-helper"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Botão "Kernel EAC" só aparece para quem ativou o opt-in da sandbox EAC/Fortnite
/// e tem o eac-setup instalado (CachyOS EAC Linux v2).
fn eac_boot_available() -> bool {
    eac_feature_enabled()
        && Path::new("/usr/bin/eac-setup").is_file()
        && resolve_eac_helper_path().is_some()
}

fn socket_path() -> PathBuf {
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime).join("soberano-session.sock")
}

fn try_toggle_existing() -> bool {
    if let Ok(mut stream) = UnixStream::connect(socket_path()) {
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
    glib::timeout_add_local(Duration::from_millis(50), move || {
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

pub fn check_hibernate_ready() -> (bool, String) {
    let states = fs::read_to_string("/sys/power/state").unwrap_or_default();
    if !states.split_whitespace().any(|s| s == "disk") {
        return (false, "Kernel sem suporte a S4 (disk)".to_string());
    }
    let swaps = fs::read_to_string("/proc/swaps").unwrap_or_default();
    let has_disk_swap = swaps.lines().skip(1).any(|line| {
        let dev = line.split_whitespace().next().unwrap_or("");
        !dev.is_empty() && !dev.contains("zram")
    });
    if !has_disk_swap {
        return (false, "Sem swap em disco configurada".to_string());
    }
    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    if !cmdline.contains("resume=") {
        return (false, "Parâmetro resume= ausente no kernel".to_string());
    }
    (true, "Disco S4 pronto".to_string())
}

fn format_uptime() -> String {
    let raw = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let secs = raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

fn read_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "soberano".to_string())
}

fn read_power_profile() -> String {
    let cache = env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".cache"));
    fs::read_to_string(cache.join("soberano_power_profile.state"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "balanced".to_string())
}

fn build_css() -> String {
    let (st, texture) =
        ThemeUiStyle::resolve_for_app("session", ".session-shell", "button.session-card");
    let colors = load_matugen_gtk_css();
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
    let font = st.font_family;
    let ls = st.letter_spacing;

    format!(
        "{colors}\n\
        window, window.background {{ background-color: transparent; }}\n\
        .session-backdrop {{ background-color: rgba(0, 0, 0, 0.56); }}\n\
        .session-shell {{\n\
            background-color: {shell_bg};\n\
            border: {bw}px solid {border_col};\n\
            border-radius: {shell_r}px;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            padding: 26px 28px;\n\
        }}\n\
        .session-title {{\n\
            font-size: 18px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
            color: @window_fg_color;\n\
        }}\n\
        .session-meta {{\n\
            font-size: 12px;\n\
            color: alpha(@window_fg_color, 0.68);\n\
        }}\n\
        .session-pill {{\n\
            background-color: alpha(@accent_color, 0.18);\n\
            border: 1px solid alpha(@accent_color, 0.45);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 3px 10px;\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
        }}\n\
        button.session-card {{\n\
            background-color: alpha(@card_bg_color, 0.64);\n\
            border: 1px solid alpha(@window_fg_color, 0.14);\n\
            border-radius: {card_r}px;\n\
            color: @window_fg_color;\n\
            padding: 18px 14px;\n\
            min-width: 176px;\n\
            min-height: 118px;\n\
        }}\n\
        button.session-card.session-dock-card {{\n\
            min-width: 126px;\n\
            min-height: 108px;\n\
            padding: 14px 10px;\n\
        }}\n\
        button.session-card.session-medallion-card {{\n\
            border-radius: 999px;\n\
            min-width: 118px;\n\
            min-height: 118px;\n\
            padding: 14px;\n\
        }}\n\
        button.session-card.session-vertical-card {{\n\
            min-width: 340px;\n\
            min-height: 52px;\n\
            padding: 10px 14px;\n\
        }}\n\
        button.session-card.session-hero-card {{\n\
            min-width: 248px;\n\
            min-height: 92px;\n\
            padding: 16px 18px;\n\
        }}\n\
        button.session-card.session-pill-card {{\n\
            border-radius: 999px;\n\
            min-width: 210px;\n\
            min-height: 54px;\n\
            padding: 10px 20px;\n\
        }}\n\
        .session-shell.session-terminal {{\n\
            border-radius: 0px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
        }}\n\
        .session-shell.session-terminal button.session-card {{\n\
            border-radius: 0px;\n\
            min-width: 400px;\n\
            min-height: 44px;\n\
            padding: 8px 14px;\n\
        }}\n\
        button.session-card:hover, button.session-card:focus {{\n\
            background-color: alpha(@accent_color, 0.20);\n\
            border-color: @accent_color;\n\
        }}\n\
        button.session-card.destructive:hover, button.session-card.destructive:focus {{\n\
            background-color: alpha(@destructive_color, 0.22);\n\
            border-color: @destructive_color;\n\
        }}\n\
        button.session-card.armed {{\n\
            background-color: alpha(@destructive_color, 0.30);\n\
            border: 2px solid @destructive_color;\n\
        }}\n\
        button.session-card:disabled {{\n\
            opacity: 0.44;\n\
        }}\n\
        .card-glyph {{\n\
            font-size: 32px;\n\
            color: @accent_color;\n\
        }}\n\
        button.session-card.destructive .card-glyph {{\n\
            color: @destructive_color;\n\
        }}\n\
        .card-title {{\n\
            font-size: 13.5px;\n\
            font-weight: 800;\n\
            color: @window_fg_color;\n\
        }}\n\
        .card-sub {{\n\
            font-size: 11px;\n\
            color: alpha(@window_fg_color, 0.66);\n\
        }}\n\
        .card-key {{\n\
            background-color: alpha(@window_bg_color, 0.65);\n\
            border: 1px solid alpha(@window_fg_color, 0.18);\n\
            border-radius: {pill_r}px;\n\
            padding: 1px 7px;\n\
            font-size: 10px;\n\
            font-weight: 700;\n\
            color: alpha(@window_fg_color, 0.78);\n\
        }}\n\
        .session-footer {{\n\
            margin-top: 6px;\n\
            font-size: 11.5px;\n\
            color: alpha(@window_fg_color, 0.62);\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

fn logout_shell_cmd() -> &'static str {
    "hyprctl dispatch 'hl.dsp.exit()' >/dev/null 2>&1 \
     || hyprctl dispatch exit >/dev/null 2>&1 \
     || { sid=\"${XDG_SESSION_ID:-$(loginctl show-user \"$USER\" -p Display --value 2>/dev/null)}\"; [ -n \"$sid\" ] && loginctl terminate-session \"$sid\"; }"
}

fn execute_action(action: SessionAction) {
    let home = env::var("HOME").unwrap_or_default();
    match action {
        SessionAction::Lock => {
            let lock = PathBuf::from(&home).join("dotfiles/scripts/soberano-lock-rs");
            if lock.is_file() {
                let _ = Command::new("setsid")
                    .arg("-f")
                    .arg(lock)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            } else {
                let _ = Command::new("loginctl").arg("lock-session").spawn();
            }
        }
        SessionAction::Suspend => {
            let _ = Command::new("systemctl").arg("suspend").spawn();
        }
        SessionAction::Hibernate => {
            let _ = Command::new("systemctl").arg("hibernate").spawn();
        }
        SessionAction::Reboot => {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
        SessionAction::Poweroff => {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
        SessionAction::Logout => {
            let _ = Command::new("setsid")
                .args(["-f", "sh", "-c", logout_shell_cmd()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        SessionAction::BootEac => {
            // `pkexec <helper> boot-eac` agenda o boot único no kernel EAC via eac-setup
            // (mesmo caminho do botão da Soberano EAC Sandbox; a política Polkit pede a senha).
            if let Some(helper) = resolve_eac_helper_path() {
                let _ = Command::new("pkexec")
                    .arg(&helper)
                    .arg("boot-eac")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        }
    }
}

fn print_help() {
    println!(
        "soberano-session-rs {VERSION} — Overlay visual de Sessão, Energia e Hibernação S4\n\
         \n\
         Uso:\n\
           soberano-session-rs            Abre/fecha o menu de sessão (toggle)\n\
           soberano-session-rs --version  Exibe a versão\n\
           soberano-session-rs --help     Exibe esta ajuda"
    );
}

fn main() {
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

    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-session-rs {VERSION}");
                return;
            }
            _ => {}
        }
    }

    if try_toggle_existing() {
        return;
    }

    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let sock_guard: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let sock_act = Rc::clone(&sock_guard);

    app.connect_activate(move |app| {
        *sock_act.borrow_mut() = spawn_toggle_listener(app);
        build_ui(app);
    });

    app.run_with_args::<&str>(&[]);

    let p = sock_guard.borrow_mut().take();
    if let Some(p) = p {
        let _ = fs::remove_file(p);
    }
}

fn build_ui(app: &Application) {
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
        .title("Soberano Session")
        .decorated(false)
        .resizable(true)
        .build();
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-session"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("session-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);

    let session_layout = soberano_theme_style::read_tool_layout("session");

    let shell = GtkBox::new(Orientation::Vertical, 18);
    shell.add_css_class("session-shell");
    if session_layout == "terminal" {
        shell.add_css_class("session-terminal");
    }
    shell.set_halign(Align::Center);
    match session_layout.as_str() {
        "top-bar" => {
            shell.set_valign(Align::Start);
            shell.set_margin_top(38);
        }
        "bottom-dock" => {
            shell.set_valign(Align::End);
            shell.set_margin_bottom(38);
        }
        _ => {
            shell.set_valign(Align::Center);
        }
    }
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

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 12);
    let user = env::var("USER").unwrap_or_else(|_| "user".to_string());
    let host = read_hostname();
    let title = Label::new(Some(&format!("{user}@{host}")));
    title.add_css_class("session-title");
    title.set_halign(Align::Start);
    title.set_hexpand(true);

    let meta = Label::new(Some(&format!("Uptime {}", format_uptime())));
    meta.add_css_class("session-meta");
    let profile = Label::new(Some(&format!("⚡ {}", read_power_profile().to_uppercase())));
    profile.add_css_class("session-pill");

    if session_layout == "split-info" {
        header.set_orientation(Orientation::Vertical);
        header.set_valign(Align::Center);
        header.set_width_request(210);
        title.set_halign(Align::Start);
        meta.set_halign(Align::Start);
        profile.set_halign(Align::Start);
        header.append(&title);
        header.append(&meta);
        header.append(&profile);
    } else {
        header.append(&title);
        header.append(&meta);
        header.append(&profile);
        shell.append(&header);
    }

    // Session cards
    let (hib_ok, hib_msg) = check_hibernate_ready();
    let eac_available = eac_boot_available();
    let armed: Rc<Cell<Option<SessionAction>>> = Rc::new(Cell::new(None));
    let keys_hint = if eac_available {
        "L / S / H / R / P / E / K"
    } else {
        "L / S / H / R / P / E"
    };
    let footer_lbl = Label::new(Some(&format!(
        "Clique ou pressione {keys_hint}  •  Ações críticas exigem confirmação  •  Esc fecha"
    )));
    footer_lbl.add_css_class("session-footer");
    footer_lbl.set_halign(Align::Center);

    let grid = Grid::new();
    grid.set_row_spacing(if matches!(session_layout.as_str(), "vertical" | "terminal") {
        8
    } else {
        12
    });
    grid.set_column_spacing(if session_layout == "medallions" { 16 } else { 12 });

    let mut defs: Vec<(SessionAction, &str, bool, usize, usize)> = vec![
        (SessionAction::Lock, "Tela 60 FPS + PAM", true, 0, 0),
        (SessionAction::Suspend, "RAM rápida (S3)", true, 1, 0),
        (SessionAction::Hibernate, hib_msg.as_str(), hib_ok, 2, 0),
        (SessionAction::Reboot, "Reiniciar máquina", true, 0, 1),
        (SessionAction::Poweroff, "Desligar sistema", true, 1, 1),
        (SessionAction::Logout, "Sair do Hyprland", true, 2, 1),
    ];
    if eac_available {
        defs.push((
            SessionAction::BootEac,
            "Reiniciar no kernel EAC (Fortnite)",
            true,
            0,
            2,
        ));
    }

    let mut cards: Vec<(SessionAction, Button)> = Vec::new();
    for (idx, (act, subtitle, enabled, col, row)) in defs.into_iter().enumerate() {
        let btn = Button::new();
        btn.add_css_class("session-card");
        if act.is_destructive() {
            btn.add_css_class("destructive");
        }
        btn.set_sensitive(enabled);

        match session_layout.as_str() {
            "dock" | "top-bar" | "bottom-dock" => {
                btn.add_css_class("session-dock-card");
                let inner = GtkBox::new(Orientation::Vertical, 5);
                inner.set_halign(Align::Center);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(act.icon()));
                glyph.add_css_class("card-glyph");
                let name = Label::new(Some(act.title()));
                name.add_css_class("card-title");
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                key.set_halign(Align::Center);
                inner.append(&glyph);
                inner.append(&name);
                inner.append(&key);
                btn.set_child(Some(&inner));
                grid.attach(&btn, idx as i32, 0, 1, 1);
            }
            "medallions" => {
                btn.add_css_class("session-medallion-card");
                let inner = GtkBox::new(Orientation::Vertical, 4);
                inner.set_halign(Align::Center);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(act.icon()));
                glyph.add_css_class("card-glyph");
                let name = Label::new(Some(act.title()));
                name.add_css_class("card-title");
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                key.set_halign(Align::Center);
                inner.append(&glyph);
                inner.append(&name);
                inner.append(&key);
                btn.set_child(Some(&inner));
                grid.attach(&btn, idx as i32, 0, 1, 1);
            }
            "vertical" | "terminal" => {
                btn.add_css_class("session-vertical-card");
                let inner = GtkBox::new(Orientation::Horizontal, 12);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(if session_layout == "terminal" {
                    ">"
                } else {
                    act.icon()
                }));
                glyph.add_css_class("card-glyph");
                let texts = GtkBox::new(Orientation::Vertical, 2);
                texts.set_hexpand(true);
                let title_str = if session_layout == "terminal" {
                    format!("[{}] {}", act.key_hint(), act.title().to_uppercase())
                } else {
                    act.title().to_string()
                };
                let name = Label::new(Some(&title_str));
                name.add_css_class("card-title");
                name.set_halign(Align::Start);
                let sub = Label::new(Some(subtitle));
                sub.add_css_class("card-sub");
                sub.set_halign(Align::Start);
                texts.append(&name);
                texts.append(&sub);
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                key.set_valign(Align::Center);
                inner.append(&glyph);
                inner.append(&texts);
                inner.append(&key);
                btn.set_child(Some(&inner));
                grid.attach(&btn, 0, idx as i32, 1, 1);
            }
            "hero-2x3" => {
                btn.add_css_class("session-hero-card");
                let inner = GtkBox::new(Orientation::Horizontal, 14);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(act.icon()));
                glyph.add_css_class("card-glyph");
                let texts = GtkBox::new(Orientation::Vertical, 3);
                texts.set_hexpand(true);
                let name = Label::new(Some(act.title()));
                name.add_css_class("card-title");
                name.set_halign(Align::Start);
                let sub = Label::new(Some(subtitle));
                sub.add_css_class("card-sub");
                sub.set_halign(Align::Start);
                texts.append(&name);
                texts.append(&sub);
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                inner.append(&glyph);
                inner.append(&texts);
                inner.append(&key);
                btn.set_child(Some(&inner));
                if act == SessionAction::BootEac {
                    grid.attach(&btn, 0, (idx / 2) as i32, 2, 1);
                } else {
                    grid.attach(&btn, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
                }
            }
            "pills" => {
                btn.add_css_class("session-pill-card");
                let inner = GtkBox::new(Orientation::Horizontal, 10);
                inner.set_halign(Align::Center);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(act.icon()));
                glyph.add_css_class("card-glyph");
                let name = Label::new(Some(act.title()));
                name.add_css_class("card-title");
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                inner.append(&glyph);
                inner.append(&name);
                inner.append(&key);
                btn.set_child(Some(&inner));
                if act == SessionAction::BootEac {
                    grid.attach(&btn, 0, (idx / 2) as i32, 2, 1);
                } else {
                    grid.attach(&btn, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
                }
            }
            _ => {
                let inner = GtkBox::new(Orientation::Vertical, 6);
                inner.set_halign(Align::Center);
                inner.set_valign(Align::Center);
                let glyph = Label::new(Some(act.icon()));
                glyph.add_css_class("card-glyph");
                let name = Label::new(Some(act.title()));
                name.add_css_class("card-title");
                let sub = Label::new(Some(subtitle));
                sub.add_css_class("card-sub");
                sub.set_wrap(true);
                let key = Label::new(Some(act.key_hint()));
                key.add_css_class("card-key");
                key.set_halign(Align::Center);
                inner.append(&glyph);
                inner.append(&name);
                inner.append(&sub);
                inner.append(&key);
                btn.set_child(Some(&inner));
                if act == SessionAction::BootEac {
                    grid.attach(&btn, 0, row as i32, 3, 1);
                } else {
                    grid.attach(&btn, col as i32, row as i32, 1, 1);
                }
            }
        }
        cards.push((act, btn));
    }

    let cards_rc = Rc::new(cards);
    let trigger_action: Rc<dyn Fn(SessionAction)> = {
        let armed = Rc::clone(&armed);
        let cards_rc = Rc::clone(&cards_rc);
        let footer_lbl = footer_lbl.clone();
        let app = app.clone();
        Rc::new(move |act: SessionAction| {
            if act == SessionAction::BootEac && !eac_available {
                return;
            }
            if act == SessionAction::Hibernate && !hib_ok {
                footer_lbl.set_text("Hibernação S4 indisponível nesta máquina.");
                return;
            }
            if act.needs_confirm() && armed.get() != Some(act) {
                armed.set(Some(act));
                for (a, b) in cards_rc.iter() {
                    if *a == act {
                        b.add_css_class("armed");
                    } else {
                        b.remove_css_class("armed");
                    }
                }
                footer_lbl.set_text(&format!(
                    "Confirme '{}': pressione {} ou clique novamente (Esc cancela)",
                    act.title(),
                    act.key_hint()
                ));
                return;
            }
            app.quit();
            execute_action(act);
        })
    };

    for (act, btn) in cards_rc.iter() {
        let trig = Rc::clone(&trigger_action);
        let act = *act;
        btn.connect_clicked(move |_| trig(act));
    }

    if session_layout == "split-info" {
        let split_row = GtkBox::new(Orientation::Horizontal, 20);
        split_row.append(&header);
        split_row.append(&grid);
        shell.append(&split_row);
    } else {
        shell.append(&grid);
    }
    shell.append(&footer_lbl);
    backdrop.append(&shell);
    win.set_child(Some(&backdrop));

    let keys = EventControllerKey::new();
    {
        let app = app.clone();
        let trig = Rc::clone(&trigger_action);
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => {
                    app.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::l | gdk::Key::L => trig(SessionAction::Lock),
                gdk::Key::s | gdk::Key::S => trig(SessionAction::Suspend),
                gdk::Key::h | gdk::Key::H => trig(SessionAction::Hibernate),
                gdk::Key::r | gdk::Key::R => trig(SessionAction::Reboot),
                gdk::Key::p | gdk::Key::P => trig(SessionAction::Poweroff),
                gdk::Key::e | gdk::Key::E => trig(SessionAction::Logout),
                gdk::Key::k | gdk::Key::K => trig(SessionAction::BootEac),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
    }
    win.add_controller(keys);

    win.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_uses_matugen_tokens() {
        let css = build_css();
        assert!(css.contains(".session-shell"));
        assert!(css.contains("@accent_color"));
    }

    #[test]
    fn logout_uses_hyprland_lua_and_loginctl_fallback() {
        let cmd = logout_shell_cmd();
        assert!(cmd.contains("hl.dsp.exit()"));
        assert!(cmd.contains("loginctl terminate-session"));
    }

    #[test]
    fn eac_feature_flag_parsing() {
        assert!(eac_feature_enabled_in("SOBERANO_EAC_SANDBOX=enabled\n"));
        assert!(eac_feature_enabled_in(
            "# comentario\nSOBERANO_STEAM=enabled\nSOBERANO_EAC_SANDBOX=true\n"
        ));
        assert!(eac_feature_enabled_in("SOBERANO_EAC_SANDBOX = \"on\"\n"));
        assert!(!eac_feature_enabled_in("SOBERANO_EAC_SANDBOX=disabled\n"));
        assert!(!eac_feature_enabled_in("# SOBERANO_EAC_SANDBOX=enabled\n"));
        assert!(!eac_feature_enabled_in("SOBERANO_STEAM=enabled\n"));
        assert!(!eac_feature_enabled_in(""));
    }

    #[test]
    fn eac_action_has_confirm_key_and_title() {
        assert!(SessionAction::BootEac.needs_confirm());
        assert_eq!(SessionAction::BootEac.key_hint(), "K");
        assert_eq!(SessionAction::BootEac.title(), "Kernel EAC");
    }
}
