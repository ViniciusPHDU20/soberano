//! Soberano Polkit Headless Daemon (`soberano-polkitd`)
//! Zero GTK4 / GDK / Wayland / Cairo / Mesa / GStreamer linkage (~2 MB PSS idle, 0 wakeups/s).
//! Listens for `org.freedesktop.PolicyKit1.AuthenticationAgent` calls on System D-Bus and spawns
//! the ephemeral 48-theme GTK4 `soberano-polkit-rs --dialog` binary strictly on demand.

use gio::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::env;
use std::ffi::CStr;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const AGENT_OBJECT_PATH: &str = "/org/soberano/PolkitAgent";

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

struct AuthRequest {
    action_id: String,
    message: String,
    icon_name: String,
    details: Vec<(String, String)>,
    cookie: String,
    users: Vec<String>,
}

struct PendingDialog {
    child: Child,
    invocation: Option<gio::DBusMethodInvocation>,
}

fn uid_to_username(uid: u32) -> Option<String> {
    // SAFETY: libc::getpwuid returns static pointer or null; read immediately on main thread.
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
    let uid = unsafe { libc::geteuid() };
    uid_to_username(uid)
        .or_else(|| env::var("USER").ok())
        .unwrap_or_else(|| "root".to_string())
}

fn detect_session_id(conn: &gio::DBusConnection) -> Option<String> {
    if let Ok(sid) = env::var("XDG_SESSION_ID") {
        let trimmed = sid.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Ok(raw) = fs::read_to_string("/proc/self/sessionid") {
        let sid = raw.trim();
        if !sid.is_empty() && sid != "4294967295" {
            return Some(sid.to_string());
        }
    }
    let my_uid = unsafe { libc::geteuid() };
    if let Ok(reply) = conn.call_sync(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "ListSessions",
        None,
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    ) {
        let sessions = reply.child_value(0);
        for i in 0..sessions.n_children() {
            let entry = sessions.child_value(i);
            let sid = entry.child_value(0).get::<String>().unwrap_or_default();
            let uid = entry.child_value(1).get::<u32>().unwrap_or(u32::MAX);
            let seat = entry.child_value(3).get::<String>().unwrap_or_default();
            if uid == my_uid && !sid.is_empty() && !seat.is_empty() {
                return Some(sid);
            }
        }
        for i in 0..sessions.n_children() {
            let entry = sessions.child_value(i);
            let sid = entry.child_value(0).get::<String>().unwrap_or_default();
            let uid = entry.child_value(1).get::<u32>().unwrap_or(u32::MAX);
            if uid == my_uid && !sid.is_empty() {
                return Some(sid);
            }
        }
    }
    None
}

fn proc_start_time() -> u64 {
    fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| {
            let after = s.rsplit_once(')')?.1;
            after.split_whitespace().nth(19)?.parse::<u64>().ok()
        })
        .unwrap_or(0)
}

fn register_with_authority(conn: &gio::DBusConnection) -> Result<(), String> {
    let locale = env::var("LC_ALL")
        .or_else(|_| env::var("LANG"))
        .unwrap_or_else(|_| "pt_BR.UTF-8".to_string());

    let subject = if let Some(sid) = detect_session_id(conn) {
        let mut dict = HashMap::<String, glib::Variant>::new();
        dict.insert("session-id".to_string(), sid.to_variant());
        ("unix-session".to_string(), dict)
    } else {
        let pid = std::process::id();
        let uid = unsafe { libc::geteuid() } as i32;
        let mut dict = HashMap::<String, glib::Variant>::new();
        dict.insert("pid".to_string(), pid.to_variant());
        dict.insert("start-time".to_string(), proc_start_time().to_variant());
        dict.insert("uid".to_string(), uid.to_variant());
        ("unix-process".to_string(), dict)
    };

    let params = (subject, locale, AGENT_OBJECT_PATH.to_string()).to_variant();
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

fn escape_wire(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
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

fn parse_begin_auth_params(params: &glib::Variant) -> Option<AuthRequest> {
    if params.n_children() < 6 {
        return None;
    }
    let action_id: String = params.child_value(0).get()?;
    let message: String = params.child_value(1).get()?;
    let icon_name: String = params.child_value(2).get()?;

    let mut details = Vec::new();
    let details_v = params.child_value(3);
    for i in 0..details_v.n_children() {
        let entry = details_v.child_value(i);
        if entry.n_children() >= 2 {
            if let (Some(k), Some(v)) = (
                entry.child_value(0).get::<String>(),
                entry.child_value(1).get::<String>(),
            ) {
                details.push((k, v));
            }
        }
    }

    let cookie: String = params.child_value(4).get()?;

    let mut users = Vec::new();
    let idents_v = params.child_value(5);
    for i in 0..idents_v.n_children() {
        let ident = idents_v.child_value(i);
        if ident.n_children() < 2 {
            continue;
        }
        let kind: String = ident.child_value(0).get().unwrap_or_default();
        if kind != "unix-user" {
            continue;
        }
        let map_v = ident.child_value(1);
        for j in 0..map_v.n_children() {
            let kv = map_v.child_value(j);
            if kv.n_children() < 2 {
                continue;
            }
            if kv.child_value(0).get::<String>().as_deref() == Some("uid") {
                let inner = kv.child_value(1);
                let uid_opt = inner
                    .get::<glib::Variant>()
                    .and_then(|v| v.get::<u32>())
                    .or_else(|| inner.get::<u32>());
                if let Some(uid) = uid_opt {
                    if let Some(name) = uid_to_username(uid) {
                        if !users.contains(&name) {
                            users.push(name);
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

fn dialog_binary_path() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("soberano-polkit-rs");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from(env::var("HOME").unwrap_or_default())
        .join("dotfiles/scripts/soberano-polkit-rs")
}

fn main() {
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "soberano-polkitd {VERSION} — Daemon Polkit headless Soberano (GIO D-Bus, zero GTK4)\n\
                     Dispara `soberano-polkit-rs --dialog` sob demanda apenas durante autenticações."
                );
                return;
            }
            "-V" | "--version" => {
                println!("soberano-polkitd {VERSION}");
                return;
            }
            _ => {}
        }
    }

    let conn = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("soberano-polkitd: falha no D-Bus do sistema: {e}");
            std::process::exit(1);
        }
    };

    let node_info = match gio::DBusNodeInfo::for_xml(AGENT_XML) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("soberano-polkitd: XML D-Bus inválido: {e}");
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
                    let dlg_bin = dialog_binary_path();
                    let mut child = match Command::new(&dlg_bin)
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
                                &format!("Falha ao abrir diálogo Polkit ({}): {e}", dlg_bin.display()),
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
            eprintln!("soberano-polkitd: falha ao registrar objeto D-Bus: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = register_with_authority(&conn) {
        eprintln!("soberano-polkitd: {e}");
        std::process::exit(1);
    }

    let main_loop = glib::MainLoop::new(None, false);
    main_loop.run();
}
