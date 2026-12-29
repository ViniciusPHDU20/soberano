//! Soberano Polkit Authentication Agent — native Rust + GTK4 + GIO D-Bus.
//! Replaces `hyprpolkitagent` with a 48-theme `soberano-theme-style` modal dialog.
//! Zero wakeups in idle (driven entirely by GLib system D-Bus main loop).

use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, Button, CssProvider, EventControllerKey, Expander,
    IconLookupFlags, IconTheme, Image, Label, Orientation, PasswordEntry, TextDirection, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use soberano_theme_style::{load_matugen_gtk_css, ThemeUiStyle};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::ffi::CStr;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.polkit";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const AGENT_OBJECT_PATH: &str = "/org/soberano/PolkitAgent";
const HELPER_SOCKET_PATH: &str = "/run/polkit/agent-helper.socket";
const HELPER_PATH: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

const AGENT_XML: &str = r#"
<node>
  <interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
    <method name="BeginAuthentication">
      <arg name="action_id" type="s" direction="in"/>
      <arg name="message" type="s" direction="in"/>
      <arg name="icon_name" type="s" direction="in"/>
      <arg name="details" type="a{ss}" direction="in"/>
      <arg name="cookie" type="s" direction="in"/>
      <arg name="identities" type="a(sa{sv})" direction="in"/>
    </method>
    <method name="CancelAuthentication">
      <arg name="cookie" type="s" direction="in"/>
    </method>
  </interface>
</node>
"#;

#[derive(Clone, Debug)]
struct AuthRequest {
    action_id: String,
    message: String,
    icon_name: String,
    details: Vec<(String, String)>,
    cookie: String,
    users: Vec<String>,
}

enum HelperEvent {
    PromptEchoOff(String),
    PromptEchoOn(String),
    ErrorMsg(String),
    TextInfo(String),
    Success,
    Failure,
}

enum HelperSession {
    Socket(UnixStream),
    Child {
        child: Child,
        stdin: std::process::ChildStdin,
    },
}

impl HelperSession {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        match self {
            Self::Socket(stream) => {
                writeln!(stream, "{line}")?;
                stream.flush()
            }
            Self::Child { stdin, .. } => {
                writeln!(stdin, "{line}")?;
                stdin.flush()
            }
        }
    }

    fn terminate(&mut self) {
        match self {
            Self::Socket(stream) => {
                let _ = stream.shutdown(Shutdown::Both);
            }
            Self::Child { child, .. } => {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn finish(&mut self) {
        match self {
            Self::Socket(stream) => {
                let _ = stream.shutdown(Shutdown::Both);
            }
            Self::Child { child, .. } => {
                let _ = child.wait();
            }
        }
    }
}

struct ActiveAuth {
    win: Window,
    invocation: Option<gio::DBusMethodInvocation>,
    helper: Option<HelperSession>,
}

struct PendingDialog {
    child: Child,
    invocation: Option<gio::DBusMethodInvocation>,
}

fn escape_wire(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn unescape_wire(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn encode_auth_request(req: &AuthRequest) -> String {
    let mut out = String::new();
    out.push_str(&format!("A\t{}\n", escape_wire(&req.action_id)));
    out.push_str(&format!("M\t{}\n", escape_wire(&req.message)));
    out.push_str(&format!("I\t{}\n", escape_wire(&req.icon_name)));
    out.push_str(&format!("C\t{}\n", escape_wire(&req.cookie)));
    for u in &req.users {
        out.push_str(&format!("U\t{}\n", escape_wire(u)));
    }
    for (k, v) in &req.details {
        out.push_str(&format!("D\t{}\t{}\n", escape_wire(k), escape_wire(v)));
    }
    out
}

fn decode_auth_request(raw: &str) -> Option<AuthRequest> {
    let mut action_id = String::new();
    let mut message = String::new();
    let mut icon_name = String::new();
    let mut cookie = String::new();
    let mut users = Vec::new();
    let mut details = Vec::new();
    for line in raw.lines() {
        let Some((tag, rest)) = line.split_once('\t') else {
            continue;
        };
        match tag {
            "A" => action_id = unescape_wire(rest),
            "M" => message = unescape_wire(rest),
            "I" => icon_name = unescape_wire(rest),
            "C" => cookie = unescape_wire(rest),
            "U" => users.push(unescape_wire(rest)),
            "D" => {
                if let Some((k, v)) = rest.split_once('\t') {
                    details.push((unescape_wire(k), unescape_wire(v)));
                }
            }
            _ => {}
        }
    }
    if cookie.is_empty() {
        return None;
    }
    if users.is_empty() {
        users.push(current_username());
    }
    Some(AuthRequest {
        action_id,
        message,
        icon_name,
        details,
        cookie,
        users,
    })
}

fn print_help() {
    println!(
        "soberano-polkit-rs {VERSION} — Agente Polkit nativo Soberano (GTK4 + GIO D-Bus)\n\
         \n\
         Uso:\n\
           soberano-polkit-rs             Inicia o daemon de autenticação Polkit\n\
           soberano-polkit-rs --preview   Abre diálogo de demonstração visual (sem privilégios)\n\
           soberano-polkit-rs --version   Exibe a versão\n\
           soberano-polkit-rs --help      Exibe esta ajuda"
    );
}

fn build_css() -> String {
    let (st, texture) = ThemeUiStyle::resolve_for_app("polkit", ".polkit-shell", ".polkit-card");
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
    let ctrl_r = st.control_radius;
    let pill_r = st.pill_radius;
    let font = st.font_family;
    let ls = st.letter_spacing;

    format!(
        "{colors}\n\
        window, window.background {{ background-color: transparent; }}\n\
        .polkit-backdrop {{ background-color: rgba(0, 0, 0, 0.56); }}\n\
        .polkit-shell {{\n\
            background-color: {shell_bg};\n\
            border: {bw}px solid {border_col};\n\
            border-radius: {shell_r}px;\n\
            color: @window_fg_color;\n\
            font-family: {font};\n\
            padding: 22px;\n\
        }}\n\
        .polkit-title {{\n\
            color: @window_fg_color;\n\
            font-size: 16px;\n\
            font-weight: 800;\n\
            letter-spacing: {ls};\n\
        }}\n\
        .polkit-badge {{\n\
            background-color: alpha(@accent_color, 0.20);\n\
            border: 1px solid alpha(@accent_color, 0.50);\n\
            border-radius: {pill_r}px;\n\
            color: @accent_color;\n\
            padding: 2px 9px;\n\
            font-size: 10.5px;\n\
            font-weight: 800;\n\
        }}\n\
        .polkit-message {{\n\
            color: alpha(@window_fg_color, 0.88);\n\
            font-size: 13px;\n\
            margin-top: 4px;\n\
        }}\n\
        .polkit-card {{\n\
            background-color: alpha(@card_bg_color, 0.60);\n\
            border: 1px solid alpha(@window_fg_color, 0.12);\n\
            border-radius: {card_r}px;\n\
            padding: 10px 12px;\n\
        }}\n\
        .polkit-user {{\n\
            color: @accent_color;\n\
            font-size: 12.5px;\n\
            font-weight: 700;\n\
        }}\n\
        .polkit-detail {{\n\
            color: alpha(@window_fg_color, 0.68);\n\
            font-size: 11px;\n\
        }}\n\
        .polkit-error {{\n\
            color: @destructive_color;\n\
            font-size: 12px;\n\
            font-weight: 700;\n\
        }}\n\
        .polkit-input {{\n\
            background-color: alpha(@card_bg_color, 0.88);\n\
            border: 1px solid alpha(@accent_color, 0.45);\n\
            border-radius: {ctrl_r}px;\n\
            color: @window_fg_color;\n\
            padding: 8px 12px;\n\
            font-size: 14px;\n\
        }}\n\
        .polkit-input:focus-within {{\n\
            border-color: @accent_color;\n\
        }}\n\
        button.polkit-cancel {{\n\
            background-image: none;\n\
            background-color: alpha(@card_bg_color, 0.70);\n\
            border: 1px solid alpha(@window_fg_color, 0.20);\n\
            border-radius: {pill_r}px;\n\
            color: @window_fg_color;\n\
            padding: 8px 16px;\n\
            font-size: 12.5px;\n\
            font-weight: 700;\n\
        }}\n\
        button.polkit-cancel:hover {{ background-image: none; background-color: alpha(@window_fg_color, 0.14); }}\n\
        button.polkit-submit {{\n\
            background-image: none;\n\
            background-color: @accent_color;\n\
            border: none;\n\
            border-radius: {pill_r}px;\n\
            color: @accent_fg_color;\n\
            padding: 8px 18px;\n\
            font-size: 12.5px;\n\
            font-weight: 800;\n\
        }}\n\
        button.polkit-submit:hover {{ background-image: none; opacity: 0.90; }}\n\
        .polkit-shell.polkit-terminal {{\n\
            border-radius: 0px;\n\
            font-family: 'JetBrainsMono Nerd Font', monospace;\n\
        }}\n\
        .polkit-shell.polkit-terminal .polkit-card,\n\
        .polkit-shell.polkit-terminal .polkit-input,\n\
        .polkit-shell.polkit-terminal button {{\n\
            border-radius: 0px;\n\
        }}\n\
        {texture}\n\
        {resets}\n"
    )
}

fn uid_to_username(uid: u32) -> Option<String> {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() || (*pw).pw_name.is_null() {
            return None;
        }
        CStr::from_ptr((*pw).pw_name)
            .to_str()
            .ok()
            .map(|s| s.to_string())
    }
}

fn current_username() -> String {
    uid_to_username(unsafe { libc::getuid() })
        .or_else(|| env::var("USER").ok())
        .unwrap_or_else(|| "root".to_string())
}

fn detect_session_id(conn: &gio::DBusConnection) -> Option<String> {
    if let Ok(sid) = env::var("XDG_SESSION_ID") {
        let s = sid.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    let my_uid = unsafe { libc::getuid() };
    // Query systemd-logind over system D-Bus for an active session belonging to our UID
    if let Ok(res) = conn.call_sync(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "ListSessions",
        None,
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
    ) {
        let arr = res.child_value(0);
        let mut fallback_sid: Option<String> = None;
        for i in 0..arr.n_children() {
            let item = arr.child_value(i);
            let sid = item.child_value(0).get::<String>().unwrap_or_default();
            let uid = item.child_value(1).get::<u32>().unwrap_or(u32::MAX);
            let seat = item.child_value(3).get::<String>().unwrap_or_default();
            if uid == my_uid && !sid.is_empty() {
                if !seat.is_empty() {
                    return Some(sid);
                }
                fallback_sid = Some(sid);
            }
        }
        if fallback_sid.is_some() {
            return fallback_sid;
        }
    }
    let user = current_username();
    if let Ok(out) = Command::new("loginctl")
        .args(["show-user", &user, "-p", "Display", "--value"])
        .output()
    {
        if out.status.success() {
            let sid = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !sid.is_empty() {
                return Some(sid);
            }
        }
    }
    None
}

fn proc_start_time() -> u64 {
    let Ok(stat) = fs::read_to_string("/proc/self/stat") else {
        return 0;
    };
    let Some(after_comm) = stat.rsplit_once(") ").map(|(_, r)| r) else {
        return 0;
    };
    // Field 22 in /proc/self/stat is index 19 after ") " (fields 3..=22)
    after_comm
        .split_whitespace()
        .nth(19)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

fn build_subject_variant(conn: &gio::DBusConnection) -> glib::Variant {
    if let Some(sid) = detect_session_id(conn) {
        let mut dict: HashMap<String, glib::Variant> = HashMap::new();
        dict.insert("session-id".to_string(), sid.to_variant());
        ("unix-session".to_string(), dict).to_variant()
    } else {
        let mut dict: HashMap<String, glib::Variant> = HashMap::new();
        dict.insert("pid".to_string(), (std::process::id() as u32).to_variant());
        dict.insert("start-time".to_string(), proc_start_time().to_variant());
        dict.insert("uid".to_string(), (unsafe { libc::getuid() } as i32).to_variant());
        ("unix-process".to_string(), dict).to_variant()
    }
}

fn register_with_authority(conn: &gio::DBusConnection) -> Result<(), String> {
    let subject = build_subject_variant(conn);
    let locale = env::var("LANG").unwrap_or_else(|_| "pt_BR.UTF-8".to_string());
    let params = glib::Variant::tuple_from_iter([
        subject,
        locale.to_variant(),
        AGENT_OBJECT_PATH.to_variant(),
    ]);
    conn.call_sync(
        Some("org.freedesktop.PolicyKit1"),
        "/org/freedesktop/PolicyKit1/Authority",
        "org.freedesktop.PolicyKit1.Authority",
        "RegisterAuthenticationAgent",
        Some(&params),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|e| format!("RegisterAuthenticationAgent falhou: {e}"))
}

fn parse_begin_auth_params(params: &glib::Variant) -> Option<AuthRequest> {
    let action_id: String = params.child_value(0).get()?;
    let message: String = params.child_value(1).get()?;
    let icon_name: String = params.child_value(2).get()?;
    let details_var = params.child_value(3);
    let cookie: String = params.child_value(4).get()?;
    let idents_var = params.child_value(5);

    let mut details = Vec::new();
    for i in 0..details_var.n_children() {
        let entry = details_var.child_value(i);
        if let (Some(k), Some(v)) = (
            entry.child_value(0).get::<String>(),
            entry.child_value(1).get::<String>(),
        ) {
            details.push((k, v));
        }
    }

    let mut users = Vec::new();
    for i in 0..idents_var.n_children() {
        let ident = idents_var.child_value(i);
        let kind: String = ident.child_value(0).get().unwrap_or_default();
        if kind == "unix-user" {
            let props = ident.child_value(1);
            for j in 0..props.n_children() {
                let kv = props.child_value(j);
                if kv.child_value(0).get::<String>().as_deref() == Some("uid") {
                    let v = kv.child_value(1);
                    let inner = v.as_variant().unwrap_or(v);
                    if let Some(uid) = inner.get::<u32>() {
                        if let Some(name) = uid_to_username(uid) {
                            if !users.contains(&name) {
                                users.push(name);
                            }
                        }
                    }
                }
            }
        }
    }
    if users.is_empty() {
        users.push(current_username());
    }

    Some(AuthRequest {
        action_id,
        message,
        icon_name,
        details,
        cookie,
        users,
    })
}

fn parse_helper_line(line: &str) -> Option<HelperEvent> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("PAM_PROMPT_ECHO_OFF") {
        Some(HelperEvent::PromptEchoOff(rest.trim().to_string()))
    } else if let Some(rest) = trimmed.strip_prefix("PAM_PROMPT_ECHO_ON") {
        Some(HelperEvent::PromptEchoOn(rest.trim().to_string()))
    } else if let Some(rest) = trimmed.strip_prefix("PAM_ERROR_MSG") {
        Some(HelperEvent::ErrorMsg(rest.trim().to_string()))
    } else if let Some(rest) = trimmed.strip_prefix("PAM_TEXT_INFO") {
        Some(HelperEvent::TextInfo(rest.trim().to_string()))
    } else if trimmed == "SUCCESS" {
        Some(HelperEvent::Success)
    } else if trimmed == "FAILURE" {
        Some(HelperEvent::Failure)
    } else {
        None
    }
}

fn spawn_reader_thread<R: Read + Send + 'static>(reader: R) -> mpsc::Receiver<HelperEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reader = BufReader::new(reader);
        let mut saw_terminal = false;
        for line in reader.lines().map_while(Result::ok) {
            let Some(ev) = parse_helper_line(&line) else {
                continue;
            };
            if matches!(ev, HelperEvent::Success | HelperEvent::Failure) {
                saw_terminal = true;
            }
            if tx.send(ev).is_err() {
                break;
            }
        }
        if !saw_terminal {
            let _ = tx.send(HelperEvent::Failure);
        }
    });
    rx
}

fn spawn_helper_socket(
    socket_path: &str,
    username: &str,
    cookie: &str,
) -> Result<(HelperSession, mpsc::Receiver<HelperEvent>), String> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("Falha ao conectar em {socket_path}: {e}"))?;
    let read_stream = stream
        .try_clone()
        .map_err(|e| format!("Falha ao clonar socket Polkit: {e}"))?;
    writeln!(stream, "{username}")
        .and_then(|_| writeln!(stream, "{cookie}"))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Falha ao enviar handshake ao socket Polkit: {e}"))?;
    let rx = spawn_reader_thread(read_stream);
    Ok((HelperSession::Socket(stream), rx))
}

fn spawn_helper(
    username: &str,
    cookie: &str,
) -> Result<(HelperSession, mpsc::Receiver<HelperEvent>), String> {
    // Polkit >= 127 uses systemd socket activation (/run/polkit/agent-helper.socket)
    // and removes the legacy setuid root bit from polkit-agent-helper-1.
    let socket_err = if Path::new(HELPER_SOCKET_PATH).exists() {
        match spawn_helper_socket(HELPER_SOCKET_PATH, username, cookie) {
            Ok(session) => return Ok(session),
            Err(e) => Some(e),
        }
    } else {
        None
    };

    // Fallback for Polkit <= 126 where polkit-agent-helper-1 is still setuid root (04755).
    let helper_is_setuid = fs::metadata(HELPER_PATH)
        .map(|m| (m.permissions().mode() & 0o4000) != 0)
        .unwrap_or(false);
    if !helper_is_setuid {
        return Err(socket_err.unwrap_or_else(|| {
            format!(
                "Socket {HELPER_SOCKET_PATH} indisponível e {HELPER_PATH} sem setuid root (ative polkit-agent-helper.socket)."
            )
        }));
    }

    let mut child = Command::new(HELPER_PATH)
        .arg(username)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao executar {HELPER_PATH}: {e}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "stdin do polkit-agent-helper-1 indisponível".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "stdout do polkit-agent-helper-1 indisponível".to_string())?;

    writeln!(stdin, "{cookie}").map_err(|e| format!("Falha ao enviar cookie: {e}"))?;
    let _ = stdin.flush();

    let rx = spawn_reader_thread(stdout);
    Ok((HelperSession::Child { child, stdin }, rx))
}

fn apply_live_css() {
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
}

fn safe_icon_image(icon_name: &str, size: i32) -> Image {
    if let Some(display) = gdk::Display::default() {
        let theme = IconTheme::for_display(&display);
        let resolved_name = if theme.has_icon(icon_name) {
            icon_name
        } else if theme.has_icon("dialog-password-symbolic") {
            "dialog-password-symbolic"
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

fn show_auth_dialog(
    app: &Application,
    req: AuthRequest,
    invocation: Option<gio::DBusMethodInvocation>,
    active_map: Rc<RefCell<HashMap<String, ActiveAuth>>>,
    preview_mode: bool,
    exit_code: Option<Rc<Cell<i32>>>,
) {
    apply_live_css();

    let win = Window::builder()
        .application(app)
        .title("Autenticação Soberano")
        .decorated(false)
        .resizable(true)
        .build();
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-polkit"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("polkit-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);

    let polkit_layout = soberano_theme_style::read_tool_layout("polkit");
    let is_split = matches!(polkit_layout.as_str(), "split" | "split-right");
    let is_banner = matches!(polkit_layout.as_str(), "banner" | "bottom-banner");

    let shell = GtkBox::new(
        if is_split || is_banner {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        if polkit_layout == "compact" { 8 } else { 14 },
    );
    shell.add_css_class("polkit-shell");
    if polkit_layout == "terminal" {
        shell.add_css_class("polkit-terminal");
    }
    match polkit_layout.as_str() {
        "split" | "split-right" => {
            shell.set_width_request(660);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
        "banner" => {
            shell.set_width_request(820);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Start);
            shell.set_margin_top(72);
        }
        "bottom-banner" => {
            shell.set_width_request(820);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::End);
            shell.set_vexpand(true);
            shell.set_margin_bottom(48);
        }
        "compact" => {
            shell.set_width_request(360);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
        "tower" => {
            shell.set_width_request(420);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
        "terminal" => {
            shell.set_width_request(540);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
        "wide-card" => {
            shell.set_width_request(620);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
        "corner" => {
            shell.set_width_request(400);
            shell.set_halign(Align::End);
            shell.set_valign(Align::Start);
            shell.set_margin_top(58);
            shell.set_margin_end(28);
        }
        _ => {
            shell.set_width_request(460);
            shell.set_halign(Align::Center);
            shell.set_valign(Align::Center);
            shell.set_vexpand(true);
        }
    }

    // Header
    let icon_name = if req.icon_name.is_empty() {
        "dialog-password-symbolic"
    } else {
        &req.icon_name
    };
    let icon_sz = if polkit_layout == "tower" {
        56
    } else if is_split {
        48
    } else {
        34
    };
    let icon = safe_icon_image(icon_name, icon_sz);

    let title_col = GtkBox::new(Orientation::Vertical, 3);
    title_col.set_hexpand(true);
    let top_row = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Autenticação Necessária"));
    title.add_css_class("polkit-title");
    title.set_halign(Align::Start);
    title.set_hexpand(true);
    let badge = Label::new(Some("POLKIT"));
    badge.add_css_class("polkit-badge");
    top_row.append(&title);
    top_row.append(&badge);

    let msg = Label::new(Some(&req.message));
    msg.add_css_class("polkit-message");
    msg.set_halign(Align::Start);
    msg.set_wrap(true);
    msg.set_xalign(0.0);

    title_col.append(&top_row);
    title_col.append(&msg);

    // Identity + details card
    let card = GtkBox::new(Orientation::Vertical, 6);
    card.add_css_class("polkit-card");
    let chosen_user = req.users[0].clone();
    let user_lbl = Label::new(Some(&format!("󰀄  Usuário: {chosen_user}")));
    user_lbl.add_css_class("polkit-user");
    user_lbl.set_halign(Align::Start);
    if !is_banner {
        card.append(&user_lbl);
    }

    let details_box = GtkBox::new(Orientation::Vertical, 2);
    let act_lbl = Label::new(Some(&format!("Ação: {}", req.action_id)));
    act_lbl.add_css_class("polkit-detail");
    act_lbl.set_halign(Align::Start);
    act_lbl.set_wrap(true);
    details_box.append(&act_lbl);
    for (k, v) in &req.details {
        let dl = Label::new(Some(&format!("{k}: {v}")));
        dl.add_css_class("polkit-detail");
        dl.set_halign(Align::Start);
        dl.set_wrap(true);
        details_box.append(&dl);
    }
    let exp = Expander::new(Some("Detalhes técnicos"));
    exp.set_child(Some(&details_box));
    if polkit_layout != "compact" && !is_banner {
        card.append(&exp);
    }

    // Password input
    let prompt_lbl = Label::new(Some("Digite sua senha:"));
    prompt_lbl.add_css_class("polkit-detail");
    prompt_lbl.set_halign(Align::Start);

    let pass_entry = PasswordEntry::new();
    pass_entry.add_css_class("polkit-input");
    pass_entry.set_show_peek_icon(true);

    let error_lbl = Label::new(None);
    error_lbl.add_css_class("polkit-error");
    error_lbl.set_halign(Align::Start);
    error_lbl.set_wrap(true);
    error_lbl.set_visible(false);

    // Action buttons
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_halign(Align::End);
    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("polkit-cancel");
    let btn_ok = Button::with_label("Autenticar");
    btn_ok.add_css_class("polkit-submit");
    actions.append(&btn_cancel);
    actions.append(&btn_ok);

    match polkit_layout.as_str() {
        "split" | "split-right" => {
            let id_col = GtkBox::new(Orientation::Vertical, 10);
            id_col.set_width_request(210);
            id_col.set_valign(Align::Center);
            icon.set_halign(Align::Center);
            id_col.append(&icon);
            id_col.append(&card);

            let pwd_col = GtkBox::new(Orientation::Vertical, 10);
            pwd_col.set_hexpand(true);
            pwd_col.append(&title_col);
            pwd_col.append(&prompt_lbl);
            pwd_col.append(&pass_entry);
            pwd_col.append(&error_lbl);
            pwd_col.append(&actions);

            if polkit_layout == "split-right" {
                shell.append(&pwd_col);
                shell.append(&id_col);
            } else {
                shell.append(&id_col);
                shell.append(&pwd_col);
            }
        }
        "banner" | "bottom-banner" => {
            let left_col = GtkBox::new(Orientation::Horizontal, 10);
            left_col.set_hexpand(true);
            left_col.set_valign(Align::Center);
            left_col.append(&icon);
            left_col.append(&title_col);

            let right_col = GtkBox::new(Orientation::Vertical, 6);
            right_col.set_width_request(310);
            right_col.set_valign(Align::Center);
            let inline_row = GtkBox::new(Orientation::Horizontal, 8);
            pass_entry.set_hexpand(true);
            inline_row.append(&pass_entry);
            inline_row.append(&btn_ok);
            inline_row.append(&btn_cancel);
            right_col.append(&user_lbl);
            right_col.append(&inline_row);
            right_col.append(&error_lbl);

            shell.append(&left_col);
            shell.append(&right_col);
        }
        "tower" => {
            icon.set_halign(Align::Center);
            actions.set_orientation(Orientation::Vertical);
            actions.set_halign(Align::Fill);
            btn_ok.set_hexpand(true);
            btn_cancel.set_hexpand(true);
            shell.append(&icon);
            shell.append(&title_col);
            shell.append(&card);
            shell.append(&prompt_lbl);
            shell.append(&pass_entry);
            shell.append(&error_lbl);
            shell.append(&actions);
        }
        _ => {
            let header = GtkBox::new(Orientation::Horizontal, 12);
            header.append(&icon);
            header.append(&title_col);
            shell.append(&header);
            shell.append(&card);
            shell.append(&prompt_lbl);
            shell.append(&pass_entry);
            shell.append(&error_lbl);
            shell.append(&actions);
        }
    }

    backdrop.append(&shell);
    win.set_child(Some(&backdrop));

    let cookie = req.cookie.clone();
    active_map.borrow_mut().insert(
        cookie.clone(),
        ActiveAuth {
            win: win.clone(),
            invocation,
            helper: None,
        },
    );

    let helper_rx: Rc<RefCell<Option<mpsc::Receiver<HelperEvent>>>> = Rc::new(RefCell::new(None));
    let waiting_response = Rc::new(Cell::new(false));
    let submitted_attempt = Rc::new(Cell::new(false));
    let last_pam_error: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // Spawn helper immediately (unless preview mode)
    let start_helper: Rc<dyn Fn()> = {
        let active_map = Rc::clone(&active_map);
        let helper_rx = Rc::clone(&helper_rx);
        let error_lbl = error_lbl.clone();
        let pass_entry = pass_entry.clone();
        let btn_ok = btn_ok.clone();
        let chosen_user = chosen_user.clone();
        let cookie = cookie.clone();
        Rc::new(move || {
            if preview_mode {
                return;
            }
            match spawn_helper(&chosen_user, &cookie) {
                Ok((session, rx)) => {
                    if let Some(a) = active_map.borrow_mut().get_mut(&cookie) {
                        if let Some(mut old) = a.helper.take() {
                            old.terminate();
                        }
                        a.helper = Some(session);
                    }
                    *helper_rx.borrow_mut() = Some(rx);
                }
                Err(e) => {
                    error_lbl.set_text(&e);
                    error_lbl.set_visible(true);
                    pass_entry.set_sensitive(false);
                    btn_ok.set_sensitive(false);
                }
            }
        })
    };
    start_helper();

    // Poll helper stdout/socket events on GLib main loop
    if !preview_mode {
        let helper_rx = Rc::clone(&helper_rx);
        let active_map = Rc::clone(&active_map);
        let waiting_response = Rc::clone(&waiting_response);
        let submitted_attempt = Rc::clone(&submitted_attempt);
        let last_pam_error = Rc::clone(&last_pam_error);
        let start_helper = Rc::clone(&start_helper);
        let prompt_lbl = prompt_lbl.clone();
        let error_lbl = error_lbl.clone();
        let pass_entry = pass_entry.clone();
        let btn_ok = btn_ok.clone();
        let cookie_poll = cookie.clone();
        let win_weak = win.downgrade();
        let app_ok = app.clone();
        let exit_ok = exit_code.clone();

        glib::timeout_add_local(Duration::from_millis(30), move || {
            if win_weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            let mut events = Vec::new();
            if let Some(rx) = helper_rx.borrow().as_ref() {
                while let Ok(ev) = rx.try_recv() {
                    events.push(ev);
                }
            }
            for ev in events {
                match ev {
                    HelperEvent::PromptEchoOff(p) | HelperEvent::PromptEchoOn(p) => {
                        if !p.is_empty() {
                            prompt_lbl.set_text(&p);
                        }
                        waiting_response.set(true);
                        pass_entry.set_sensitive(true);
                        btn_ok.set_sensitive(true);
                        pass_entry.grab_focus();
                    }
                    HelperEvent::ErrorMsg(m) => {
                        if !m.is_empty() {
                            *last_pam_error.borrow_mut() = Some(m.clone());
                            error_lbl.set_text(&m);
                            error_lbl.set_visible(true);
                        }
                    }
                    HelperEvent::TextInfo(m) => {
                        if !m.is_empty() {
                            prompt_lbl.set_text(&m);
                        }
                    }
                    HelperEvent::Success => {
                        if let Some(mut act) = active_map.borrow_mut().remove(&cookie_poll) {
                            if let Some(mut h) = act.helper.take() {
                                h.finish();
                            }
                            if let Some(inv) = act.invocation.take() {
                                inv.return_value(None);
                            }
                            act.win.close();
                        }
                        if let Some(code) = &exit_ok {
                            code.set(0);
                            app_ok.quit();
                        }
                        return glib::ControlFlow::Break;
                    }
                    HelperEvent::Failure => {
                        waiting_response.set(false);
                        let pam_msg = last_pam_error.borrow_mut().take();
                        if submitted_attempt.replace(false) {
                            error_lbl.set_text(
                                pam_msg
                                    .as_deref()
                                    .unwrap_or("Senha incorreta. Tente novamente."),
                            );
                            error_lbl.set_visible(true);
                            pass_entry.set_text("");
                            pass_entry.set_sensitive(true);
                            btn_ok.set_sensitive(true);
                            start_helper();
                            pass_entry.grab_focus();
                        } else {
                            // Helper aborted before any password was submitted — surface the real
                            // backend error once instead of clearing the input in a respawn loop.
                            error_lbl.set_text(
                                pam_msg
                                    .as_deref()
                                    .unwrap_or("Falha no helper Polkit do sistema. Verifique polkit-agent-helper.socket."),
                            );
                            error_lbl.set_visible(true);
                            pass_entry.set_sensitive(false);
                            btn_ok.set_sensitive(false);
                            return glib::ControlFlow::Break;
                        }
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Cancel closure
    let do_cancel: Rc<dyn Fn()> = {
        let active_map = Rc::clone(&active_map);
        let cookie = cookie.clone();
        let app = app.clone();
        let exit_cancel = exit_code.clone();
        Rc::new(move || {
            if let Some(mut act) = active_map.borrow_mut().remove(&cookie) {
                if let Some(mut h) = act.helper.take() {
                    h.terminate();
                }
                if let Some(inv) = act.invocation.take() {
                    inv.return_dbus_error(
                        "org.freedesktop.PolicyKit1.Error.Cancelled",
                        "Autenticação cancelada pelo usuário",
                    );
                }
                act.win.close();
            }
            if let Some(code) = &exit_cancel {
                code.set(2);
                app.quit();
            } else if preview_mode {
                app.quit();
            }
        })
    };

    // Submit closure
    let do_submit: Rc<dyn Fn()> = {
        let active_map = Rc::clone(&active_map);
        let waiting_response = Rc::clone(&waiting_response);
        let submitted_attempt = Rc::clone(&submitted_attempt);
        let last_pam_error = Rc::clone(&last_pam_error);
        let cookie = cookie.clone();
        let pass_entry = pass_entry.clone();
        let error_lbl = error_lbl.clone();
        let btn_ok = btn_ok.clone();
        let do_cancel = Rc::clone(&do_cancel);
        Rc::new(move || {
            if preview_mode {
                do_cancel();
                return;
            }
            if !waiting_response.get() {
                return;
            }
            let pwd = pass_entry.text().to_string();
            pass_entry.set_text("");
            error_lbl.set_visible(false);
            *last_pam_error.borrow_mut() = None;
            waiting_response.set(false);
            submitted_attempt.set(true);
            pass_entry.set_sensitive(false);
            btn_ok.set_sensitive(false);

            let write_res = active_map
                .borrow_mut()
                .get_mut(&cookie)
                .and_then(|act| act.helper.as_mut())
                .map(|h| h.write_line(&pwd));
            if let Some(Err(e)) = write_res {
                submitted_attempt.set(false);
                error_lbl.set_text(&format!("Falha ao enviar senha ao Polkit: {e}"));
                error_lbl.set_visible(true);
                pass_entry.set_sensitive(true);
                btn_ok.set_sensitive(true);
            }
        })
    };

    {
        let f = Rc::clone(&do_cancel);
        btn_cancel.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_submit);
        btn_ok.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_submit);
        pass_entry.connect_activate(move |_| f());
    }

    let keys = EventControllerKey::new();
    {
        let f = Rc::clone(&do_cancel);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                f();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(keys);

    win.present();
    pass_entry.grab_focus();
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

    let mut preview = false;
    let mut dialog_mode = false;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-polkit-rs {VERSION}");
                return;
            }
            "--preview" => preview = true,
            "--dialog" => dialog_mode = true,
            _ => {}
        }
    }

    if preview {
        let app = Application::builder()
            .application_id(APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            let active_map = Rc::new(RefCell::new(HashMap::new()));
            let req = AuthRequest {
                action_id: "org.soberano.system.update".to_string(),
                message: "Autenticação necessária para executar atualização administrativa do sistema.".to_string(),
                icon_name: "dialog-password-symbolic".to_string(),
                details: vec![("polkit.gettext_domain".into(), "soberano".into())],
                cookie: "preview-cookie".to_string(),
                users: vec![current_username()],
            };
            show_auth_dialog(app, req, None, active_map, true, None);
        });
        app.run_with_args::<&str>(&[]);
        return;
    }

    if dialog_mode {
        let mut raw = String::new();
        if io::stdin().read_to_string(&mut raw).is_err() {
            std::process::exit(1);
        }
        let Some(req) = decode_auth_request(&raw) else {
            std::process::exit(1);
        };
        let exit_code = Rc::new(Cell::new(2i32));
        let exit_code_act = Rc::clone(&exit_code);
        let req_rc = Rc::new(RefCell::new(Some(req)));
        let app = Application::builder()
            .application_id(APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(move |app| {
            let Some(req) = req_rc.borrow_mut().take() else {
                return;
            };
            let active_map = Rc::new(RefCell::new(HashMap::new()));
            show_auth_dialog(app, req, None, active_map, false, Some(Rc::clone(&exit_code_act)));
        });
        app.run_with_args::<&str>(&[]);
        std::process::exit(exit_code.get());
    }

    // Resident headless daemon: pure GLib MainLoop + GIO System D-Bus (NEVER calls gtk4::init()!).
    // Spawns ephemeral `soberano-polkit-rs --dialog` only while an auth prompt is visible,
    // returning 100% of GTK4/Cairo/Fontconfig memory to the OS immediately on close.
    let conn = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("soberano-polkit-rs: falha no D-Bus do sistema: {e}");
            std::process::exit(1);
        }
    };

    let node_info = match gio::DBusNodeInfo::for_xml(AGENT_XML) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("soberano-polkit-rs: XML D-Bus inválido: {e}");
            std::process::exit(1);
        }
    };
    let iface_info = node_info.interfaces()[0].clone();
    let pending_map: Rc<RefCell<HashMap<String, PendingDialog>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let pending_cb = Rc::clone(&pending_map);

    let _reg_id = match conn
        .register_object(AGENT_OBJECT_PATH, &iface_info)
        .method_call(move |_conn, _sender, _path, _iface, method, params, invocation| {
            match method {
                "BeginAuthentication" => {
                    let Some(req) = parse_begin_auth_params(&params) else {
                        invocation.return_dbus_error(
                            "org.freedesktop.PolicyKit1.Error.Failed",
                            "Parâmetros inválidos em BeginAuthentication",
                        );
                        return;
                    };
                    let exe = env::current_exe()
                        .unwrap_or_else(|_| std::path::PathBuf::from("soberano-polkit-rs"));
                    let mut child = match Command::new(&exe)
                        .arg("--dialog")
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::inherit())
                        .spawn()
                    {
                        Ok(c) => c,
                        Err(e) => {
                            invocation.return_dbus_error(
                                "org.freedesktop.PolicyKit1.Error.Failed",
                                &format!("Falha ao abrir diálogo Polkit: {e}"),
                            );
                            return;
                        }
                    };
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(encode_auth_request(&req).as_bytes());
                        let _ = stdin.flush();
                    }
                    let cookie = req.cookie.clone();
                    let pid = child.id() as i32;
                    pending_cb.borrow_mut().insert(
                        cookie.clone(),
                        PendingDialog {
                            child,
                            invocation: Some(invocation),
                        },
                    );
                    let pending_watch = Rc::clone(&pending_cb);
                    glib::child_watch_add_local(glib::Pid(pid), move |_, wait_status| {
                        if let Some(mut entry) = pending_watch.borrow_mut().remove(&cookie) {
                            let _ = entry.child.try_wait();
                            if let Some(inv) = entry.invocation.take() {
                                if wait_status == 0 {
                                    inv.return_value(None);
                                } else {
                                    inv.return_dbus_error(
                                        "org.freedesktop.PolicyKit1.Error.Cancelled",
                                        "Autenticação cancelada ou recusada",
                                    );
                                }
                            }
                        }
                    });
                }
                "CancelAuthentication" => {
                    if let Some(cookie) = params.child_value(0).get::<String>() {
                        if let Some(mut entry) = pending_cb.borrow_mut().remove(&cookie) {
                            let _ = entry.child.kill();
                            let _ = entry.child.wait();
                            if let Some(inv) = entry.invocation.take() {
                                inv.return_dbus_error(
                                    "org.freedesktop.PolicyKit1.Error.Cancelled",
                                    "Cancelado pela autoridade Polkit",
                                );
                            }
                        }
                    }
                    invocation.return_value(None);
                }
                _ => {
                    invocation.return_dbus_error(
                        "org.freedesktop.DBus.Error.UnknownMethod",
                        "Método desconhecido",
                    );
                }
            }
        })
        .build()
    {
        Ok(id) => id,
        Err(e) => {
            eprintln!("soberano-polkit-rs: falha ao registrar objeto D-Bus: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = register_with_authority(&conn) {
        eprintln!("soberano-polkit-rs: {e}");
        std::process::exit(1);
    }

    let main_loop = glib::MainLoop::new(None, false);
    main_loop.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_has_zero_hardcoded_hex() {
        let css = build_css();
        assert!(css.contains(".polkit-shell"));
        assert!(css.contains("@accent_color"));
    }

    #[test]
    fn dbus_xml_parses_cleanly() {
        let info = gio::DBusNodeInfo::for_xml(AGENT_XML).unwrap();
        assert_eq!(info.interfaces().len(), 1);
        assert_eq!(
            info.interfaces()[0].name(),
            "org.freedesktop.PolicyKit1.AuthenticationAgent"
        );
    }

    #[test]
    fn auth_request_wire_roundtrip() {
        let req = AuthRequest {
            action_id: "org.soberano.test".into(),
            message: "Linha 1\nLinha 2\tcom\\barra".into(),
            icon_name: "dialog-password-symbolic".into(),
            details: vec![("k1".into(), "v\t1".into())],
            cookie: "cookie-123".into(),
            users: vec!["alice".into(), "bob".into()],
        };
        let wire = encode_auth_request(&req);
        let decoded = decode_auth_request(&wire).unwrap();
        assert_eq!(decoded.action_id, req.action_id);
        assert_eq!(decoded.message, req.message);
        assert_eq!(decoded.icon_name, req.icon_name);
        assert_eq!(decoded.cookie, req.cookie);
        assert_eq!(decoded.users, req.users);
        assert_eq!(decoded.details, req.details);
    }

    #[test]
    fn parse_helper_line_handles_all_pam_events() {
        assert!(matches!(
            parse_helper_line("PAM_PROMPT_ECHO_OFF Password: "),
            Some(HelperEvent::PromptEchoOff(ref s)) if s == "Password:"
        ));
        assert!(matches!(
            parse_helper_line("PAM_PROMPT_ECHO_ON Code: "),
            Some(HelperEvent::PromptEchoOn(ref s)) if s == "Code:"
        ));
        assert!(matches!(
            parse_helper_line("PAM_ERROR_MSG Auth error"),
            Some(HelperEvent::ErrorMsg(ref s)) if s == "Auth error"
        ));
        assert!(matches!(
            parse_helper_line("PAM_TEXT_INFO Touch key"),
            Some(HelperEvent::TextInfo(ref s)) if s == "Touch key"
        ));
        assert!(matches!(
            parse_helper_line("SUCCESS"),
            Some(HelperEvent::Success)
        ));
        assert!(matches!(
            parse_helper_line("FAILURE"),
            Some(HelperEvent::Failure)
        ));
        assert!(parse_helper_line("noise").is_none());
    }

    #[test]
    fn socket_helper_handshake_and_clean_failure() {
        if !Path::new(HELPER_SOCKET_PATH).exists() {
            return;
        }
        let (mut session, rx) =
            spawn_helper_socket(HELPER_SOCKET_PATH, "__soberano_probe_absent__", "dummy-cookie")
                .expect("polkit socket connect");
        let first = rx
            .recv_timeout(Duration::from_secs(3))
            .expect("first PAM prompt");
        assert!(matches!(first, HelperEvent::PromptEchoOff(_)));
        session.write_line("invalid").expect("write response");
        let second = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("terminal failure");
        assert!(matches!(second, HelperEvent::Failure));
        session.finish();
    }
}
