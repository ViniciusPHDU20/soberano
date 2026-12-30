//! Soberano Greeter (`--greeter`) — native `greetd` Wayland login screen reusing the
//! full 60 FPS `wgpu` + `glyphon` + 23 WGSL shader engine and DSP audio of `soberano-lock-rs`.
//!
//! Renders fullscreen on every connected output via `zwlr-layer-shell-v1` inside the
//! temporary `greetd` compositor session, authenticates over `$GREETD_SOCK` (native-endian
//! u32 length-prefixed JSON), and hands off cleanly to the chosen user session command.

use crate::audio::{self, LockSound};
use crate::clock;
use crate::presets;
use crate::render::{GpuState, RenderTarget, UiModel, UiTone};
use crate::theme::{Background, ResolvedTheme};
use crate::video::{VideoSource, VIDEO_HEIGHT, VIDEO_WIDTH};
use chrono::Local;
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopHandle};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::registry_handlers;
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use std::ffi::c_void;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::NonNull;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalList};
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, QueueHandle};
use zeroize::{Zeroize, Zeroizing};

pub const GREETER_CACHE_DIR: &str = "/var/cache/soberano-greeter";
pub const WAYLAND_SESSIONS_DIR: &str = "/usr/share/wayland-sessions";

// ---------------------------------------------------------------------------
// Wayland session discovery (/usr/share/wayland-sessions/*.desktop)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEntry {
    pub name: String,
    pub cmd: Vec<String>,
}

/// Splits a Freedesktop `Exec=` line handling single/double quotes, backslash
/// escapes and stripping desktop field codes (`%f`, `%u`, etc.).
pub fn split_desktop_exec(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if in_double {
            match ch {
                '"' => in_double = false,
                '\\' => escaped = true,
                _ => cur.push(ch),
            }
            continue;
        }
        match ch {
            '\'' => in_single = true,
            '"' => in_double = true,
            '\\' => escaped = true,
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }

    args.into_iter()
        .filter_map(|tok| {
            if matches!(
                tok.as_str(),
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
            ) {
                None
            } else {
                Some(tok.replace("%%", "%"))
            }
        })
        .collect()
}

/// Parses a `[Desktop Entry]` block from a Wayland session `.desktop` file.
pub fn parse_wayland_session_desktop(raw: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut exec_raw: Option<String> = None;
    let mut try_exec: Option<String> = None;
    let mut hidden = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Name" => {
                if !val.is_empty() {
                    name = Some(val.to_string());
                }
            }
            "Exec" => {
                if !val.is_empty() {
                    exec_raw = Some(val.to_string());
                }
            }
            "TryExec" => {
                if !val.is_empty() {
                    try_exec = Some(val.to_string());
                }
            }
            "Hidden" | "NoDisplay" => {
                if val.eq_ignore_ascii_case("true") {
                    hidden = true;
                }
            }
            _ => {}
        }
    }

    if hidden {
        return None;
    }
    let name = name?;
    let cmd = split_desktop_exec(&exec_raw?);
    if cmd.is_empty() {
        return None;
    }
    Some((name, cmd, try_exec))
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

fn executable_exists(bin: &str) -> bool {
    if bin.is_empty() {
        return false;
    }
    if bin.contains('/') {
        return is_executable_file(Path::new(bin));
    }
    let path_var =
        std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".to_string());
    for dir in path_var.split(':').filter(|d| !d.is_empty()) {
        if is_executable_file(&Path::new(dir).join(bin)) {
            return true;
        }
    }
    false
}

fn canonical_session_key(cmd: &[String]) -> (String, Vec<String>) {
    let bin = cmd
        .first()
        .map(|s| {
            Path::new(s)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(s.as_str())
                .to_string()
        })
        .unwrap_or_default();
    let rest = cmd.iter().skip(1).cloned().collect();
    (bin, rest)
}

fn default_session_label(cmd: &[String]) -> String {
    let bin = cmd
        .first()
        .and_then(|s| Path::new(s).file_name().and_then(|n| n.to_str()))
        .unwrap_or("Hyprland");
    if bin.eq_ignore_ascii_case("start-hyprland") || bin.eq_ignore_ascii_case("hyprland") {
        "Hyprland".to_string()
    } else {
        bin.to_string()
    }
}

/// Discovers installed Wayland sessions while ALWAYS keeping the configured
/// default desktop session at index `0` (so normal login never changes).
pub fn discover_sessions_in_dir(default_cmd: Vec<String>, dir: &Path) -> Vec<SessionEntry> {
    let base_cmd = if default_cmd.is_empty() {
        vec!["start-hyprland".to_string()]
    } else {
        default_cmd
    };
    let mut sessions = vec![SessionEntry {
        name: default_session_label(&base_cmd),
        cmd: base_cmd,
    }];
    let mut seen_keys = vec![canonical_session_key(&sessions[0].cmd)];

    let Ok(entries) = fs::read_dir(dir) else {
        return sessions;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("desktop"))
        .collect();

    // Deterministic order: Soberano Console session immediately after default Hyprland
    files.sort_by(|a, b| {
        let a_name = a.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let b_name = b.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let a_prio = usize::from(!a_name.starts_with("soberano-bigpicture"));
        let b_prio = usize::from(!b_name.starts_with("soberano-bigpicture"));
        a_prio.cmp(&b_prio).then_with(|| a_name.cmp(b_name))
    });

    for path in files {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Some((name, cmd, try_exec)) = parse_wayland_session_desktop(&raw) else {
            continue;
        };
        if let Some(te) = try_exec.as_deref() {
            if !executable_exists(te) {
                continue;
            }
        }
        if !executable_exists(&cmd[0]) {
            continue;
        }
        let key = canonical_session_key(&cmd);
        if seen_keys.contains(&key) {
            continue;
        }
        seen_keys.push(key);
        sessions.push(SessionEntry { name, cmd });
    }

    sessions
}

// ---------------------------------------------------------------------------
// greetd IPC protocol (4-byte native-endian length prefix + JSON)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum GreetdRequest {
    CreateSession { username: String },
    PostAuthMessageResponse { response: Option<String> },
    StartSession { cmd: Vec<String>, env: Vec<String> },
    CancelSession,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum GreetdResponse {
    Success,
    Error {
        error_type: String,
        description: String,
    },
    AuthMessage {
        auth_message_type: String,
        auth_message: String,
    },
}

fn write_ipc_frame<W: Write>(w: &mut W, req: &GreetdRequest) -> Result<(), String> {
    let json = serde_json::to_vec(req).map_err(|e| format!("JSON encode: {e}"))?;
    let len = (json.len() as u32).to_ne_bytes();
    w.write_all(&len)
        .and_then(|_| w.write_all(&json))
        .and_then(|_| w.flush())
        .map_err(|e| format!("Escrita greetd IPC: {e}"))
}

fn read_ipc_frame<R: Read>(r: &mut R) -> Result<GreetdResponse, String> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)
        .map_err(|e| format!("Leitura tamanho greetd IPC: {e}"))?;
    let len = u32::from_ne_bytes(len_buf) as usize;
    if len == 0 || len > 1024 * 1024 {
        return Err(format!("Tamanho de resposta greetd inválido: {len}"));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)
        .map_err(|e| format!("Leitura payload greetd IPC: {e}"))?;
    serde_json::from_slice(&payload).map_err(|e| format!("JSON decode greetd: {e}"))
}

enum GreetOutcome {
    Started,
    Denied(String),
    ServiceError(String),
}

fn greetd_authenticate(
    sock_path: &str,
    username: &str,
    password: &str,
    session_cmd: &[String],
) -> GreetOutcome {
    let mut stream = match UnixStream::connect(sock_path) {
        Ok(s) => s,
        Err(e) => return GreetOutcome::ServiceError(format!("GREETD_SOCK indisponível: {e}")),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    if let Err(e) = write_ipc_frame(
        &mut stream,
        &GreetdRequest::CreateSession {
            username: username.to_string(),
        },
    ) {
        return GreetOutcome::ServiceError(e);
    }

    let mut sent_secret = false;
    for _ in 0..8 {
        match read_ipc_frame(&mut stream) {
            Ok(GreetdResponse::Success) => {
                // Authenticated: launch target Wayland session
                if let Err(e) = write_ipc_frame(
                    &mut stream,
                    &GreetdRequest::StartSession {
                        cmd: session_cmd.to_vec(),
                        env: Vec::new(),
                    },
                ) {
                    return GreetOutcome::ServiceError(e);
                }
                return match read_ipc_frame(&mut stream) {
                    Ok(GreetdResponse::Success) => GreetOutcome::Started,
                    Ok(GreetdResponse::Error { description, .. }) => {
                        let _ = write_ipc_frame(&mut stream, &GreetdRequest::CancelSession);
                        GreetOutcome::ServiceError(description)
                    }
                    Ok(_) => GreetOutcome::ServiceError("Resposta inesperada em start_session".into()),
                    Err(e) => GreetOutcome::ServiceError(e),
                };
            }
            Ok(GreetdResponse::AuthMessage {
                auth_message_type,
                auth_message,
            }) => match auth_message_type.as_str() {
                "secret" | "visible" => {
                    if sent_secret {
                        let _ = write_ipc_frame(&mut stream, &GreetdRequest::CancelSession);
                        return GreetOutcome::Denied("Credenciais recusadas".into());
                    }
                    sent_secret = true;
                    if let Err(e) = write_ipc_frame(
                        &mut stream,
                        &GreetdRequest::PostAuthMessageResponse {
                            response: Some(password.to_string()),
                        },
                    ) {
                        return GreetOutcome::ServiceError(e);
                    }
                }
                "info" | "error" => {
                    log::info!("greetd {auth_message_type}: {auth_message}");
                    if let Err(e) = write_ipc_frame(
                        &mut stream,
                        &GreetdRequest::PostAuthMessageResponse { response: None },
                    ) {
                        return GreetOutcome::ServiceError(e);
                    }
                }
                _ => {
                    let _ = write_ipc_frame(&mut stream, &GreetdRequest::CancelSession);
                    return GreetOutcome::ServiceError(format!(
                        "auth_message_type desconhecido: {auth_message_type}"
                    ));
                }
            },
            Ok(GreetdResponse::Error {
                error_type,
                description,
            }) => {
                let _ = write_ipc_frame(&mut stream, &GreetdRequest::CancelSession);
                if error_type == "auth_error" {
                    return GreetOutcome::Denied(if description.is_empty() {
                        "Senha incorreta".into()
                    } else {
                        description
                    });
                }
                return GreetOutcome::ServiceError(description);
            }
            Err(e) => return GreetOutcome::ServiceError(e),
        }
    }

    let _ = write_ipc_frame(&mut stream, &GreetdRequest::CancelSession);
    GreetOutcome::ServiceError("Excesso de etapas PAM no greetd".into())
}

// ---------------------------------------------------------------------------
// Human user enumeration from /etc/passwd
// ---------------------------------------------------------------------------

pub fn parse_passwd_users(content: &str) -> Vec<String> {
    let mut users = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(':').collect();
        if parts.len() < 7 {
            continue;
        }
        let name = parts[0];
        let Ok(uid) = parts[2].parse::<u32>() else {
            continue;
        };
        let shell = parts[6];
        if !(1000..60000).contains(&uid) || name == "nobody" || name == "greeter" {
            continue;
        }
        if shell.ends_with("/nologin")
            || shell.ends_with("/false")
            || shell.ends_with("/halt")
            || shell.ends_with("/shutdown")
            || shell.is_empty()
        {
            continue;
        }
        users.push(name.to_string());
    }
    users
}

fn discover_users() -> Vec<String> {
    let mut users = fs::read_to_string("/etc/passwd")
        .map(|raw| parse_passwd_users(&raw))
        .unwrap_or_default();
    if users.is_empty() {
        if let Ok(u) = std::env::var("USER") {
            if !u.is_empty() && u != "greeter" {
                users.push(u);
            }
        }
    }
    if users.is_empty() {
        users.push("soberano".to_string());
    }

    // Move last logged-in user to index 0 if recorded
    if let Ok(last) = fs::read_to_string(Path::new(GREETER_CACHE_DIR).join("last_user.txt")) {
        let last = last.trim();
        if let Some(pos) = users.iter().position(|u| u == last) {
            let u = users.remove(pos);
            users.insert(0, u);
        }
    }
    users
}

fn save_last_user(user: &str) {
    let _ = fs::write(Path::new(GREETER_CACHE_DIR).join("last_user.txt"), format!("{user}\n"));
}

// ---------------------------------------------------------------------------
// Layer-shell Greeter application (100% shared WGSL 60 FPS engine)
// ---------------------------------------------------------------------------

struct OutputEntry {
    output: wl_output::WlOutput,
    target: Option<RenderTarget>,
    layer_surface: LayerSurface,
    logical_size: Option<(u32, u32)>,
    scale: u32,
}

enum Failure {
    None,
    Denied(String),
    Service(String),
}

pub struct GreeterApp {
    conn: Connection,
    qh: QueueHandle<GreeterApp>,
    loop_handle: LoopHandle<'static, GreeterApp>,
    compositor_state: CompositorState,
    output_state: OutputState,
    seat_state: SeatState,
    registry_state: RegistryState,
    layer_shell: LayerShell,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    outputs: Vec<OutputEntry>,

    theme: ResolvedTheme,
    gpu: Option<GpuState>,
    video: Option<VideoSource>,
    video_failed: bool,

    users: Vec<String>,
    user_idx: usize,
    password: Zeroizing<String>,
    sessions: Vec<SessionEntry>,
    session_idx: usize,
    preview_mode: bool,

    auth_tx: Sender<GreetOutcome>,
    auth_rx: Receiver<GreetOutcome>,
    checking: bool,
    failure: Failure,
    started: bool,

    mods: Modifiers,
    caps_lock: bool,
    shake_start: Option<Instant>,
    was_shaking: bool,
    start_time: Instant,
    was_entrance: bool,
    last_key_time: Option<Instant>,
    last_key_sound: Option<Instant>,
    was_key_pulse: bool,
    error_flash_start: Option<Instant>,
    was_error_flash: bool,
    typing_energy: f32,
    mouse_uv: [f32; 2],
    target_mouse_uv: [f32; 2],
    last_tick: Instant,
    last_anim_frame: Instant,

    clock_str: String,
    date_str: String,
    last_sec: i64,

    dirty: bool,
    exit: bool,
    exit_code: i32,
}

pub fn run(
    theme: ResolvedTheme,
    session_cmd: Vec<String>,
    sessions_dir: Option<PathBuf>,
    preview_mode: bool,
) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("não foi possível conectar ao Wayland (WAYLAND_DISPLAY): {e}"))?;
    let (globals, event_queue) = registry_queue_init(&conn)
        .map_err(|e| format!("registry_queue_init falhou: {e}"))?;
    let qh: QueueHandle<GreeterApp> = event_queue.handle();

    let mut event_loop: EventLoop<GreeterApp> =
        EventLoop::try_new().map_err(|e| format!("calloop EventLoop: {e}"))?;
    let loop_handle = event_loop.handle();

    let mut app = GreeterApp::new(
        &conn,
        &globals,
        &qh,
        loop_handle,
        theme,
        session_cmd,
        sessions_dir,
        preview_mode,
    )?;
    app.create_initial_outputs();

    WaylandSource::new(conn, event_queue)
        .insert(event_loop.handle())
        .map_err(|e| format!("calloop WaylandSource: {e}"))?;

    loop {
        let timeout = Duration::from_millis(app.next_timeout_ms());
        event_loop
            .dispatch(Some(timeout), &mut app)
            .map_err(|e| format!("calloop dispatch: {e}"))?;
        app.tick()?;
        if app.exit {
            break;
        }
    }

    if app.exit_code != 0 {
        return Err(format!("greeter encerrado com código {}", app.exit_code));
    }
    Ok(())
}

impl GreeterApp {
    fn new(
        conn: &Connection,
        globals: &GlobalList,
        qh: &QueueHandle<GreeterApp>,
        loop_handle: LoopHandle<'static, GreeterApp>,
        mut theme: ResolvedTheme,
        session_cmd: Vec<String>,
        sessions_dir: Option<PathBuf>,
        preview_mode: bool,
    ) -> Result<Self, String> {
        let compositor_state = CompositorState::bind(globals, qh)
            .map_err(|e| format!("wl_compositor indisponível: {e}"))?;
        let output_state = OutputState::new(globals, qh);
        let seat_state = SeatState::new(globals, qh);
        let registry_state = RegistryState::new(globals);
        let layer_shell = LayerShell::bind(globals, qh)
            .map_err(|e| format!("zwlr_layer_shell_v1 indisponível: {e}"))?;

        let video = match &theme.background {
            Background::Video(path) => match VideoSource::spawn(path, VIDEO_WIDTH, VIDEO_HEIGHT) {
                Ok(v) => Some(v),
                Err(_) => {
                    if let Some(fb) = theme.background_fallback.clone().filter(|p| p.is_file()) {
                        theme.background = Background::Image(fb);
                    }
                    None
                }
            },
            _ => None,
        };

        let users = discover_users();
        let sess_dir = sessions_dir.unwrap_or_else(|| PathBuf::from(WAYLAND_SESSIONS_DIR));
        let sessions = discover_sessions_in_dir(session_cmd, &sess_dir);
        let (auth_tx, auth_rx) = mpsc::channel();
        let now = Instant::now();
        let mut app = Self {
            conn: conn.clone(),
            qh: qh.clone(),
            loop_handle,
            compositor_state,
            output_state,
            seat_state,
            registry_state,
            layer_shell,
            keyboard: None,
            pointer: None,
            outputs: Vec::new(),
            theme,
            gpu: None,
            video,
            video_failed: false,
            users,
            user_idx: 0,
            password: Zeroizing::new(String::new()),
            sessions,
            session_idx: 0,
            preview_mode,
            auth_tx,
            auth_rx,
            checking: false,
            failure: Failure::None,
            started: false,
            mods: Modifiers::default(),
            caps_lock: false,
            shake_start: None,
            was_shaking: false,
            start_time: now,
            was_entrance: true,
            last_key_time: None,
            last_key_sound: None,
            was_key_pulse: false,
            error_flash_start: None,
            was_error_flash: false,
            typing_energy: 0.0,
            mouse_uv: [0.5, 0.5],
            target_mouse_uv: [0.5, 0.5],
            last_tick: now,
            last_anim_frame: now,
            clock_str: String::new(),
            date_str: String::new(),
            last_sec: -1,
            dirty: true,
            exit: false,
            exit_code: 0,
        };
        app.refresh_clock();
        Ok(app)
    }

    fn create_initial_outputs(&mut self) {
        let outputs: Vec<wl_output::WlOutput> = self.output_state.outputs().collect();
        for output in outputs {
            self.add_output(output);
        }
        audio::play(&self.theme, LockSound::Lock);
    }

    fn add_output(&mut self, output: wl_output::WlOutput) {
        if self.outputs.iter().any(|o| o.output == output) {
            return;
        }
        let surface = self.compositor_state.create_surface(&self.qh);
        let layer_surface = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Overlay,
            Some("soberano-greeter"),
            Some(&output),
        );
        layer_surface.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer_surface.set_exclusive_zone(-1);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer_surface.set_size(0, 0);

        let scale = self
            .output_state
            .info(&output)
            .map(|i| i.scale_factor.max(1) as u32)
            .unwrap_or(1);
        layer_surface.wl_surface().set_buffer_scale(scale as i32);
        layer_surface.commit();

        self.outputs.push(OutputEntry {
            output,
            target: None,
            layer_surface,
            logical_size: None,
            scale,
        });
    }

    fn active_user(&self) -> &str {
        self.users
            .get(self.user_idx)
            .map(|s| s.as_str())
            .unwrap_or("soberano")
    }

    fn active_session(&self) -> &SessionEntry {
        self.sessions
            .get(self.session_idx)
            .unwrap_or(&self.sessions[0])
    }

    fn refresh_clock(&mut self) {
        let now = Local::now();
        let cfg = &self.theme.config;
        self.clock_str = clock::format_time(&cfg.clock.format, &cfg.date.locale, now);
        self.date_str = clock::format_time(&cfg.date.format, &cfg.date.locale, now);
        self.last_sec = now.timestamp();
    }

    fn shake_active(&self) -> bool {
        self.theme.config.motion.shake
            && self
                .shake_start
                .is_some_and(|t| (t.elapsed().as_millis() as u64) < self.theme.config.motion.shake_ms)
    }

    fn entrance_active(&self) -> bool {
        let dur = self.theme.config.motion.entrance_ms;
        dur > 0 && (self.start_time.elapsed().as_millis() as u64) < dur
    }

    fn key_pulse_active(&self) -> bool {
        self.last_key_time
            .is_some_and(|t| (t.elapsed().as_millis() as u64) < 320)
    }

    fn error_flash_active(&self) -> bool {
        self.error_flash_start
            .is_some_and(|t| (t.elapsed().as_millis() as u64) < 550)
    }

    fn mouse_settling(&self) -> bool {
        (self.target_mouse_uv[0] - self.mouse_uv[0]).abs() > 0.0008
            || (self.target_mouse_uv[1] - self.mouse_uv[1]).abs() > 0.0008
    }

    fn ambient_running(&self) -> bool {
        self.theme.config.motion.ambient
            && presets::has_ambient_motion(&self.theme.config.layout.style)
    }

    fn next_timeout_ms(&self) -> u64 {
        if self.exit {
            1
        } else if self.shake_active()
            || self.entrance_active()
            || self.key_pulse_active()
            || self.error_flash_active()
            || self.mouse_settling()
            || self.typing_energy > 0.01
            || self.checking
        {
            16
        } else if self.ambient_running() {
            (1000 / self.theme.config.motion.fps.clamp(1, 60)) as u64
        } else if self.video.is_some() && !self.video_failed {
            33
        } else {
            100
        }
    }

    fn tick(&mut self) -> Result<(), String> {
        if self.exit {
            return Ok(());
        }
        let now_sec = Local::now().timestamp();
        if now_sec != self.last_sec {
            self.refresh_clock();
            self.dirty = true;
        }

        while let Ok(outcome) = self.auth_rx.try_recv() {
            self.checking = false;
            match outcome {
                GreetOutcome::Started => {
                    self.started = true;
                    save_last_user(self.active_user());
                    audio::play(&self.theme, LockSound::Unlock);
                    self.password.zeroize();
                    self.password.clear();
                    self.exit = true;
                    self.exit_code = 0;
                    return Ok(());
                }
                GreetOutcome::Denied(msg) => {
                    audio::play(&self.theme, LockSound::Error);
                    self.failure = Failure::Denied(msg);
                    self.error_flash_start = Some(Instant::now());
                    if self.theme.config.motion.shake {
                        self.shake_start = Some(Instant::now());
                    }
                }
                GreetOutcome::ServiceError(msg) => {
                    audio::play(&self.theme, LockSound::Error);
                    self.failure = Failure::Service(msg);
                    self.error_flash_start = Some(Instant::now());
                }
            }
            self.dirty = true;
        }

        if let Some(video) = self.video.as_ref() {
            if let Some(frame) = video.take_latest() {
                if let Some(gpu) = self.gpu.as_mut() {
                    if frame.len() == (VIDEO_WIDTH * VIDEO_HEIGHT * 4) as usize {
                        gpu.upload_video_frame(&frame, VIDEO_WIDTH, VIDEO_HEIGHT);
                        self.dirty = true;
                    }
                }
            } else if video.is_failed() && !self.video_failed {
                self.video_failed = true;
                self.dirty = true;
            }
        }

        let shaking = self.shake_active();
        if shaking {
            self.dirty = true;
            self.was_shaking = true;
        } else if self.was_shaking {
            self.was_shaking = false;
            self.shake_start = None;
            self.dirty = true;
        }

        let entering = self.entrance_active();
        if entering {
            self.dirty = true;
            self.was_entrance = true;
        } else if self.was_entrance {
            self.was_entrance = false;
            self.dirty = true;
        }

        let pulsing = self.key_pulse_active();
        if pulsing {
            self.dirty = true;
            self.was_key_pulse = true;
        } else if self.was_key_pulse {
            self.was_key_pulse = false;
            self.last_key_time = None;
            self.dirty = true;
        }

        let dt = self.last_tick.elapsed().as_secs_f32().clamp(0.0, 0.1);
        self.last_tick = Instant::now();
        if self.mouse_settling() {
            let k = (1.0 - (-dt * 12.0).exp()).clamp(0.05, 1.0);
            self.mouse_uv[0] += (self.target_mouse_uv[0] - self.mouse_uv[0]) * k;
            self.mouse_uv[1] += (self.target_mouse_uv[1] - self.mouse_uv[1]) * k;
            self.dirty = true;
        }
        if self.typing_energy > 0.005 {
            self.typing_energy = (self.typing_energy * (-dt * 1.65).exp()).max(0.0);
            if self.typing_energy <= 0.005 {
                self.typing_energy = 0.0;
            }
            self.dirty = true;
        }

        let err_flashing = self.error_flash_active();
        if err_flashing {
            self.dirty = true;
            self.was_error_flash = true;
        } else if self.was_error_flash {
            self.was_error_flash = false;
            self.error_flash_start = None;
            self.dirty = true;
        }

        if self.checking {
            self.dirty = true;
        }

        if self.ambient_running() {
            let interval =
                Duration::from_millis((1000 / self.theme.config.motion.fps.clamp(1, 60)) as u64);
            if self.last_anim_frame.elapsed() >= interval {
                self.last_anim_frame = Instant::now();
                self.dirty = true;
            }
        }

        if self.dirty && self.gpu.is_some() {
            self.render_all();
            self.dirty = false;
        }
        Ok(())
    }

    fn play_key_sound(&mut self) {
        let now = Instant::now();
        if self
            .last_key_sound
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(38))
        {
            return;
        }
        self.last_key_sound = Some(now);
        audio::play(&self.theme, LockSound::Key);
    }

    fn submit(&mut self) {
        if self.checking || self.started {
            return;
        }
        if self.preview_mode {
            self.exit = true;
            self.exit_code = 0;
            return;
        }
        if self.password.is_empty() {
            if self.theme.config.motion.shake {
                self.shake_start = Some(Instant::now());
                self.dirty = true;
            }
            return;
        }
        let Ok(sock) = std::env::var("GREETD_SOCK") else {
            self.failure = Failure::Service("GREETD_SOCK não definido".into());
            self.dirty = true;
            return;
        };

        let secret = Zeroizing::new(self.password.to_string());
        self.password.zeroize();
        self.password.clear();
        self.checking = true;
        self.failure = Failure::None;
        self.dirty = true;

        let tx = self.auth_tx.clone();
        let user = self.active_user().to_string();
        let cmd = self.active_session().cmd.clone();
        let _ = std::thread::Builder::new()
            .name("soberano-greetd".into())
            .spawn(move || {
                let res = greetd_authenticate(&sock, &user, secret.as_str(), &cmd);
                let _ = tx.send(res);
            });
    }

    fn handle_key(&mut self, event: &KeyEvent) {
        if self.checking || self.started {
            return;
        }
        if event.keysym == Keysym::Escape {
            if self.preview_mode {
                self.exit = true;
                self.exit_code = 0;
                return;
            }
            if !self.password.is_empty() {
                self.password.zeroize();
                self.password.clear();
                self.failure = Failure::None;
                self.dirty = true;
            }
            return;
        }
        if event.keysym == Keysym::Tab && self.users.len() > 1 {
            self.user_idx = (self.user_idx + 1) % self.users.len();
            self.password.zeroize();
            self.password.clear();
            self.failure = Failure::None;
            self.play_key_sound();
            self.dirty = true;
            return;
        }
        if event.keysym == Keysym::F2 && self.sessions.len() > 1 {
            self.session_idx = (self.session_idx + 1) % self.sessions.len();
            self.failure = Failure::None;
            self.play_key_sound();
            self.dirty = true;
            return;
        }
        if !self.preview_mode && event.keysym == Keysym::F11 {
            let _ = Command::new("systemctl")
                .arg("reboot")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            return;
        }
        if !self.preview_mode && event.keysym == Keysym::F12 {
            let _ = Command::new("systemctl")
                .arg("poweroff")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            return;
        }
        if event.keysym == Keysym::Return || event.keysym == Keysym::KP_Enter {
            self.submit();
            return;
        }
        if event.keysym == Keysym::BackSpace {
            if !self.password.is_empty() {
                self.password.pop();
                let next = Zeroizing::new(self.password.to_string());
                self.password = next;
                self.last_key_time = Some(Instant::now());
                self.typing_energy = (self.typing_energy + 0.30).min(1.0);
                self.play_key_sound();
                self.dirty = true;
            }
            return;
        }
        if self.mods.ctrl && matches!(event.keysym.raw(), 0x0075 | 0x0055) {
            self.password.zeroize();
            self.password.clear();
            self.dirty = true;
            return;
        }
        if self.mods.ctrl || self.mods.alt {
            return;
        }
        let Some(text) = event.utf8.as_deref() else {
            return;
        };
        let max_len = self.theme.config.auth.max_length;
        let mut changed = false;
        let mut count = self.password.chars().count();
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if count >= max_len {
                break;
            }
            self.password.push(ch);
            count += 1;
            changed = true;
        }
        if changed {
            self.failure = Failure::None;
            self.last_key_time = Some(Instant::now());
            self.typing_energy = (self.typing_energy + 0.42).min(1.0);
            self.play_key_sound();
            self.dirty = true;
        }
    }

    fn ui_model(&self) -> UiModel {
        let cfg = &self.theme.config;
        let status = if self.checking {
            Some((
                format!("Autenticando ({})...", self.active_session().name),
                UiTone::Accent,
            ))
        } else {
            match &self.failure {
                Failure::None => {
                    if self.sessions.len() > 1 && self.session_idx > 0 {
                        Some((
                            format!("Sessão: {}  [F2]", self.active_session().name),
                            UiTone::Accent,
                        ))
                    } else {
                        None
                    }
                }
                Failure::Denied(m) => Some((m.clone(), UiTone::Error)),
                Failure::Service(m) => Some((format!("Erro greetd: {m}"), UiTone::Warning)),
            }
        };

        let time_sec = self.start_time.elapsed().as_secs_f32() % 3600.0;
        let entrance = if cfg.motion.entrance_ms == 0 {
            1.0
        } else {
            let t = (self.start_time.elapsed().as_secs_f32() * 1000.0
                / cfg.motion.entrance_ms as f32)
                .clamp(0.0, 1.0);
            1.0 - (1.0 - t).powi(3)
        };
        let key_pulse = self
            .last_key_time
            .map(|t| {
                let p = (t.elapsed().as_secs_f32() * 1000.0 / 320.0).clamp(0.0, 1.0);
                (1.0 - p).powi(2)
            })
            .unwrap_or(0.0);
        let error_flash = self
            .error_flash_start
            .map(|t| {
                let p = (t.elapsed().as_secs_f32() * 1000.0 / 550.0).clamp(0.0, 1.0);
                (1.0 - p).powi(2)
            })
            .unwrap_or(0.0);

        let (input, input_placeholder) = if self.checking {
            (String::new(), false)
        } else if self.password.is_empty() {
            (cfg.password.placeholder.clone(), true)
        } else if cfg.password.show_mask {
            let mask_char = cfg.password.mask.chars().next().unwrap_or('•');
            let dots = self.password.chars().count();
            let max_dots = ((cfg.password.width - 36.0) / (cfg.password.input_size * 1.15))
                .floor()
                .max(1.0) as usize;
            if dots > max_dots {
                let mut s = String::from("…");
                s.extend(std::iter::repeat_n(mask_char, max_dots.saturating_sub(1)));
                (s, false)
            } else {
                (std::iter::repeat_n(mask_char, dots).collect::<String>(), false)
            }
        } else {
            (String::new(), false)
        };

        let shake_ref_px = if cfg.motion.shake {
            match self.shake_start {
                Some(t) => {
                    let ms = t.elapsed().as_millis() as f32;
                    let dur = cfg.motion.shake_ms.max(1) as f32;
                    if ms < dur {
                        let decay = 1.0 - ms / dur;
                        cfg.motion.shake_amp * decay.powf(1.5) * (ms / 1000.0 * 62.0).sin()
                    } else {
                        0.0
                    }
                }
                None => 0.0,
            }
        } else {
            0.0
        };

        let user_label = if self.users.len() > 1 {
            format!("{}  [Tab]", self.active_user())
        } else {
            self.active_user().to_string()
        };
        let has_multi_sessions = self.sessions.len() > 1;
        let sess_name = &self.active_session().name;
        let hint_text = if self.preview_mode {
            if has_multi_sessions {
                format!("PRÉVIA GREETER  •  F2: {sess_name}  •  Esc")
            } else {
                "PRÉVIA GREETER  •  Esc para fechar".to_string()
            }
        } else if self.users.len() > 1 && has_multi_sessions {
            if self.session_idx > 0 {
                "Tab: usuário  •  F2: sessão  •  Enter  •  F11/F12".to_string()
            } else {
                format!("Tab: usuário  •  F2: {sess_name}  •  Enter  •  F11/F12")
            }
        } else if has_multi_sessions {
            if self.session_idx > 0 {
                "F2: trocar sessão  •  Enter: entrar  •  F11/F12".to_string()
            } else {
                format!("F2: {sess_name}  •  Enter: entrar  •  F11/F12")
            }
        } else if self.users.len() > 1 {
            "Tab: trocar usuário  •  Enter: entrar  •  F11: reiniciar  •  F12: desligar".to_string()
        } else {
            "Enter: entrar no Soberano  •  F11: reiniciar  •  F12: desligar".to_string()
        };

        UiModel {
            clock: self.clock_str.clone(),
            date: self.date_str.clone(),
            user: user_label,
            input,
            input_placeholder,
            status,
            caps: self.caps_lock,
            hint: Some(hint_text),
            shake_ref_px,
            time_sec,
            entrance,
            key_pulse,
            typing_energy: self.typing_energy,
            error_flash,
            checking: self.checking,
            pw_len: self.password.chars().count() as u32,
            mouse_uv: self.mouse_uv,
        }
    }

    fn render_all(&mut self) {
        let ui = self.ui_model();
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        for entry in self.outputs.iter_mut() {
            let Some((lw, lh)) = entry.logical_size else {
                continue;
            };
            if lw == 0 || lh == 0 {
                continue;
            }
            let Some(target) = entry.target.as_mut() else {
                continue;
            };
            if let Err(e) = gpu.render_output(target, &ui) {
                log::error!("greeter render falhou: {e}");
            }
        }
        gpu.trim_atlas();
    }
}

impl LayerShellHandler for GreeterApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        self.outputs
            .retain(|o| o.layer_surface.wl_surface() != layer.wl_surface());
        if self.outputs.is_empty() {
            self.exit = true;
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        let Some(idx) = self
            .outputs
            .iter()
            .position(|o| o.layer_surface.wl_surface() == layer.wl_surface())
        else {
            return;
        };
        let (w, h) = (configure.new_size.0.max(1), configure.new_size.1.max(1));
        let output = self.outputs[idx].output.clone();
        let scale = self
            .output_state
            .info(&output)
            .map(|i| i.scale_factor.max(1) as u32)
            .unwrap_or(1);
        self.outputs[idx].logical_size = Some((w, h));
        self.outputs[idx].scale = scale;
        self.outputs[idx]
            .layer_surface
            .wl_surface()
            .set_buffer_scale(scale as i32);

        if self.gpu.is_none() {
            if let Some(display_ptr) = NonNull::new(self.conn.backend().display_ptr() as *mut c_void)
            {
                let wl = self.outputs[idx].layer_surface.wl_surface().clone();
                match GpuState::new(display_ptr, &wl, self.theme.clone()) {
                    Ok((gpu, target)) => {
                        self.gpu = Some(gpu);
                        self.outputs[idx].target = Some(target);
                    }
                    Err(e) => {
                        log::error!("greeter wgpu falhou: {e}");
                        self.exit = true;
                        self.exit_code = 4;
                        return;
                    }
                }
            }
        } else if self.outputs[idx].target.is_none() {
            if let Some(gpu) = self.gpu.as_ref() {
                let wl = self.outputs[idx].layer_surface.wl_surface().clone();
                if let Ok(t) = gpu.new_render_target(&wl) {
                    self.outputs[idx].target = Some(t);
                }
            }
        }

        if let Some(gpu) = self.gpu.as_ref() {
            if let Some(target) = self.outputs[idx].target.as_mut() {
                target.configure(gpu, w, h, scale);
                self.dirty = true;
            }
        }
    }
}

impl CompositorHandler for GreeterApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
        self.dirty = true;
    }
    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }
    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for GreeterApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.add_output(output);
    }
    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        let Some(idx) = self.outputs.iter().position(|o| o.output == output) else {
            return;
        };
        let scale = self
            .output_state
            .info(&output)
            .map(|i| i.scale_factor.max(1) as u32)
            .unwrap_or(1);
        if scale != self.outputs[idx].scale {
            self.outputs[idx].scale = scale;
            self.outputs[idx]
                .layer_surface
                .wl_surface()
                .set_buffer_scale(scale as i32);
            if let (Some((w, h)), Some(gpu), Some(target)) = (
                self.outputs[idx].logical_size,
                self.gpu.as_ref(),
                self.outputs[idx].target.as_mut(),
            ) {
                target.configure(gpu, w, h, scale);
            }
        }
        self.dirty = true;
    }
    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.outputs.retain(|o| o.output != output);
        self.dirty = true;
    }
}

impl SeatHandler for GreeterApp {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(kb) = self.seat_state.get_keyboard_with_repeat(
                qh,
                &seat,
                None,
                self.loop_handle.clone(),
                Box::new(|state: &mut GreeterApp, _kb, event| {
                    state.handle_key(&event);
                }),
            ) {
                self.keyboard = Some(kb);
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(ptr) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(ptr);
            }
        }
    }
    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }
    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}
}

impl KeyboardHandler for GreeterApp {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
    }
    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
    }
    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        self.handle_key(&event);
    }
    fn repeat_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        self.handle_key(&event);
    }
    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _event: KeyEvent,
    ) {
    }
    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _raw_modifiers: RawModifiers,
        _layout: u32,
    ) {
        self.mods = modifiers;
        if modifiers.caps_lock != self.caps_lock {
            self.caps_lock = modifiers.caps_lock;
            self.dirty = true;
        }
    }
}

impl PointerHandler for GreeterApp {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            if matches!(
                ev.kind,
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. }
            ) {
                if let Some((lw, lh)) = self
                    .outputs
                    .iter()
                    .find(|o| o.layer_surface.wl_surface() == &ev.surface)
                    .and_then(|o| o.logical_size)
                {
                    if lw > 0 && lh > 0 {
                        let nx = (ev.position.0 as f32 / lw as f32).clamp(0.0, 1.0);
                        let ny = (ev.position.1 as f32 / lh as f32).clamp(0.0, 1.0);
                        self.target_mouse_uv = [nx, ny];
                        self.dirty = true;
                    }
                }
            }
        }
    }
}

impl ProvidesRegistryState for GreeterApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_registry!(GreeterApp);
smithay_client_toolkit::delegate_dispatch2!(GreeterApp);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn greetd_ipc_roundtrip_and_passwd_filter() {
        let mut buf = Vec::new();
        write_ipc_frame(
            &mut buf,
            &GreetdRequest::CreateSession {
                username: "soberano".into(),
            },
        )
        .unwrap();
        let len = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        assert_eq!(len, buf.len() - 4);
        assert!(std::str::from_utf8(&buf[4..]).unwrap().contains("create_session"));

        let resp_json = br#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password:"}"#;
        let mut resp_bytes = (resp_json.len() as u32).to_ne_bytes().to_vec();
        resp_bytes.extend_from_slice(resp_json);
        let mut cur = Cursor::new(resp_bytes);
        let parsed = read_ipc_frame(&mut cur).unwrap();
        assert!(matches!(
            parsed,
            GreetdResponse::AuthMessage { ref auth_message_type, .. } if auth_message_type == "secret"
        ));

        let passwd = "\
root:x:0:0:root:/root:/bin/bash\n\
greeter:x:970:970:Greeter:/var/lib/greetd:/usr/bin/nologin\n\
soberano:x:1000:1000:Soberano:/home/soberano:/usr/bin/fish\n\
guest:x:1001:1001:Guest:/home/guest:/usr/bin/nologin\n\
alice:x:1002:1002:Alice:/home/alice:/bin/bash\n";
        assert_eq!(parse_passwd_users(passwd), vec!["soberano", "alice"]);
    }

    #[test]
    fn desktop_exec_splits_quotes_and_strips_field_codes() {
        assert_eq!(
            split_desktop_exec(r#"/usr/local/bin/soberano-bigpicture-session --flag "two words" %U"#),
            vec![
                "/usr/local/bin/soberano-bigpicture-session",
                "--flag",
                "two words"
            ]
        );
        assert_eq!(
            split_desktop_exec("/usr/bin/start-hyprland %f %%raw"),
            vec!["/usr/bin/start-hyprland", "%raw"]
        );
    }

    #[test]
    fn discover_sessions_orders_bigpicture_second_and_dedups_hyprland() {
        let dir = std::env::temp_dir().join(format!(
            "soberano-greeter-sess-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let fake_bp = dir.join("soberano-bigpicture-session");
        fs::write(&fake_bp, "#!/bin/sh\nexit 0\n").unwrap();
        let mut perms = fs::metadata(&fake_bp).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&fake_bp, perms).unwrap();

        let fake_other = dir.join("alt-compositor");
        fs::write(&fake_other, "#!/bin/sh\nexit 0\n").unwrap();
        let mut perms2 = fs::metadata(&fake_other).unwrap().permissions();
        perms2.set_mode(0o755);
        fs::set_permissions(&fake_other, perms2).unwrap();

        fs::write(
            dir.join("hyprland.desktop"),
            "[Desktop Entry]\nName=Hyprland\nExec=/usr/bin/start-hyprland\nType=Application\n",
        )
        .unwrap();
        fs::write(
            dir.join("hyprland-uwsm.desktop"),
            "[Desktop Entry]\nName=Hyprland UWSM\nExec=/bin/true\nTryExec=/nonexistent/uwsm\nType=Application\n",
        )
        .unwrap();
        fs::write(
            dir.join("hidden.desktop"),
            format!(
                "[Desktop Entry]\nName=Hidden\nExec={}\nNoDisplay=true\n",
                fake_other.display()
            ),
        )
        .unwrap();
        fs::write(
            dir.join("aaa-other.desktop"),
            format!(
                "[Desktop Entry]\nName=Alt Compositor\nExec={}\nType=Application\n",
                fake_other.display()
            ),
        )
        .unwrap();
        fs::write(
            dir.join("soberano-bigpicture.desktop"),
            format!(
                "[Desktop Entry]\nName=Soberano Big Picture\nExec={}\nType=Application\n",
                fake_bp.display()
            ),
        )
        .unwrap();

        let sessions =
            discover_sessions_in_dir(vec!["start-hyprland".to_string()], &dir);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(sessions.len(), 3);
        assert_eq!(sessions[0].name, "Hyprland");
        assert_eq!(sessions[0].cmd, vec!["start-hyprland"]);
        assert_eq!(sessions[1].name, "Soberano Big Picture");
        assert_eq!(sessions[1].cmd, vec![fake_bp.to_string_lossy().to_string()]);
        assert_eq!(sessions[2].name, "Alt Compositor");
    }
}
