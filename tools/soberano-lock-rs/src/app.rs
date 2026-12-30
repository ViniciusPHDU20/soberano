//! Wayland session-lock client: owns the ext-session-lock-v1 lock, one lock
//! surface per output, keyboard input, PAM worker and the render loop.

use crate::audio::{self, LockSound};
use crate::auth::{self, AuthOutcome};
use crate::clock;
use crate::presets;
use crate::render::{GpuState, RenderTarget, UiModel, UiTone};
use crate::theme::{Background, ResolvedTheme};
use crate::video::{VideoSource, VIDEO_HEIGHT, VIDEO_WIDTH};
use chrono::Local;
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
use smithay_client_toolkit::session_lock::{
    SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
    SessionLockSurfaceConfigure,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use wayland_client::globals::{GlobalList, registry_queue_init};
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, QueueHandle};
use zeroize::{Zeroize, Zeroizing};

struct OutputEntry {
    output: wl_output::WlOutput,
    // Declared before lock_surface so the wgpu surface is dropped first.
    target: Option<RenderTarget>,
    lock_surface: SessionLockSurface,
    logical_size: Option<(u32, u32)>,
    scale: u32,
}

enum Failure {
    None,
    Denied,
    Service(#[allow(dead_code)] String),
}

pub struct LockApp {
    conn: Connection,
    qh: QueueHandle<LockApp>,
    loop_handle: LoopHandle<'static, LockApp>,
    compositor_state: CompositorState,
    output_state: OutputState,
    seat_state: SeatState,
    registry_state: RegistryState,
    session_lock_state: SessionLockState,
    session_lock: Option<SessionLock>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    outputs: Vec<OutputEntry>,

    theme: ResolvedTheme,
    gpu: Option<GpuState>,
    video: Option<VideoSource>,
    video_failed: bool,

    username: String,
    password: Zeroizing<String>,
    auth_tx: Sender<AuthOutcome>,
    auth_rx: Receiver<AuthOutcome>,
    checking: bool,
    failure: Failure,
    fail_count: u32,
    lockout_until: Option<Instant>,
    last_lockout_secs: u64,
    unlocked: bool,
    pending_unlock: bool,
    needs_roundtrip_exit: bool,

    mods: Modifiers,
    caps_lock: bool,
    keyboard_focus: bool,
    shake_start: Option<Instant>,
    was_shaking: bool,
    lock_start: Instant,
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

pub fn run(theme: ResolvedTheme) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("não foi possível conectar ao Wayland (WAYLAND_DISPLAY): {e}"))?;
    let (globals, event_queue) = registry_queue_init(&conn)
        .map_err(|e| format!("registry_queue_init falhou: {e}"))?;
    let qh: QueueHandle<LockApp> = event_queue.handle();

    let mut event_loop: EventLoop<LockApp> =
        EventLoop::try_new().map_err(|e| format!("calloop EventLoop: {e}"))?;
    let loop_handle = event_loop.handle();

    let mut app = LockApp::new(&conn, &globals, &qh, loop_handle, theme)?;
    app.acquire_lock()?;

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
        return Err(format!("locker encerrado sem desbloquear (código {})", app.exit_code));
    }
    Ok(())
}

impl LockApp {
    fn new(
        conn: &Connection,
        globals: &GlobalList,
        qh: &QueueHandle<LockApp>,
        loop_handle: LoopHandle<'static, LockApp>,
        theme: ResolvedTheme,
    ) -> Result<Self, String> {
        let compositor_state = CompositorState::bind(globals, qh)
            .map_err(|e| format!("wl_compositor indisponível: {e}"))?;
        let output_state = OutputState::new(globals, qh);
        let seat_state = SeatState::new(globals, qh);
        let registry_state = RegistryState::new(globals);
        let session_lock_state = SessionLockState::new(globals, qh);

        let username = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "user".to_string());
        let (auth_tx, auth_rx) = mpsc::channel();

        let mut theme = theme;
        let video = match &theme.background {
            Background::Video(path) => match VideoSource::spawn(path, VIDEO_WIDTH, VIDEO_HEIGHT) {
                Ok(v) => {
                    log::info!("vídeo de fundo: {}", path.display());
                    Some(v)
                }
                Err(e) => {
                    if let Some(fb) = theme.background_fallback.clone().filter(|p| p.is_file()) {
                        log::warn!(
                            "vídeo de fundo indisponível ({e}); usando frame estático {}",
                            fb.display()
                        );
                        theme.background = Background::Image(fb);
                    } else {
                        log::error!("vídeo de fundo indisponível ({e}); usando palette.canvas");
                    }
                    None
                }
            },
            _ => None,
        };

        let has_entrance = theme.config.motion.entrance_ms > 0;
        let mut app = Self {
            conn: conn.clone(),
            qh: qh.clone(),
            loop_handle,
            compositor_state,
            output_state,
            seat_state,
            registry_state,
            session_lock_state,
            session_lock: None,
            keyboard: None,
            pointer: None,
            outputs: Vec::new(),
            theme,
            gpu: None,
            video,
            video_failed: false,
            username,
            password: Zeroizing::new(String::new()),
            auth_tx,
            auth_rx,
            checking: false,
            failure: Failure::None,
            fail_count: 0,
            lockout_until: None,
            last_lockout_secs: 0,
            unlocked: false,
            pending_unlock: false,
            needs_roundtrip_exit: false,
            mods: Modifiers::default(),
            caps_lock: false,
            keyboard_focus: false,
            shake_start: None,
            was_shaking: false,
            lock_start: Instant::now(),
            was_entrance: has_entrance,
            last_key_time: None,
            last_key_sound: None,
            was_key_pulse: false,
            error_flash_start: None,
            was_error_flash: false,
            typing_energy: 0.0,
            mouse_uv: [0.5, 0.5],
            target_mouse_uv: [0.5, 0.5],
            last_tick: Instant::now(),
            last_anim_frame: Instant::now(),
            clock_str: String::new(),
            date_str: String::new(),
            last_sec: i64::MIN,
            dirty: true,
            exit: false,
            exit_code: 0,
        };
        app.refresh_clock();
        Ok(app)
    }

    fn acquire_lock(&mut self) -> Result<(), String> {
        let lock = self
            .session_lock_state
            .lock(&self.qh)
            .map_err(|e| format!("ext-session-lock-v1 indisponível (compositor sem suporte?): {e}"))?;
        self.session_lock = Some(lock);
        let outputs = self.output_state.outputs();
        for output in outputs {
            self.add_output(output);
        }
        if self.outputs.is_empty() {
            log::warn!("nenhum output anunciado ainda; aguardando hotplug");
        }
        Ok(())
    }

    fn output_label(&self, output: &wl_output::WlOutput) -> String {
        self.output_state
            .info(output)
            .and_then(|i| i.name)
            .unwrap_or_else(|| "output".to_string())
    }

    fn add_output(&mut self, output: wl_output::WlOutput) {
        let Some(lock) = self.session_lock.as_ref() else {
            return;
        };
        if self.outputs.iter().any(|o| o.output == output) {
            return;
        }
        let surface = self.compositor_state.create_surface(&self.qh);
        let lock_surface = lock.create_lock_surface(surface, &output, &self.qh);
        let scale = self
            .output_state
            .info(&output)
            .map(|i| i.scale_factor.max(1) as u32)
            .unwrap_or(1);
        lock_surface.wl_surface().set_buffer_scale(scale as i32);
        log::info!("lock surface criada para {}", self.output_label(&output));
        self.outputs.push(OutputEntry {
            output,
            target: None,
            lock_surface,
            logical_size: None,
            scale,
        });
    }

    fn refresh_clock(&mut self) {
        let now = Local::now();
        let cfg = &self.theme.config;
        self.clock_str = clock::format_time(&cfg.clock.format, &cfg.date.locale, now);
        self.date_str = clock::format_time(&cfg.date.format, &cfg.date.locale, now);
        self.last_sec = now.timestamp();
    }

    fn shake_active(&self) -> bool {
        if !self.theme.config.motion.shake {
            return false;
        }
        self.shake_start
            .map(|t| (t.elapsed().as_millis() as u64) < self.theme.config.motion.shake_ms)
            .unwrap_or(false)
    }

    fn lockout_active(&self) -> bool {
        self.lockout_until
            .map(|u| Instant::now() < u)
            .unwrap_or(false)
    }

    fn entrance_active(&self) -> bool {
        let dur = self.theme.config.motion.entrance_ms;
        dur > 0 && (self.lock_start.elapsed().as_millis() as u64) < dur
    }

    fn key_pulse_active(&self) -> bool {
        self.last_key_time
            .map(|t| (t.elapsed().as_millis() as u64) < 320)
            .unwrap_or(false)
    }

    fn error_flash_active(&self) -> bool {
        self.error_flash_start
            .map(|t| (t.elapsed().as_millis() as u64) < 550)
            .unwrap_or(false)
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
        if self.exit || self.needs_roundtrip_exit {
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
        if self.needs_roundtrip_exit {
            if let Err(e) = self.conn.roundtrip() {
                log::warn!("roundtrip pós-unlock falhou: {e}");
            }
            log::info!("sessão desbloqueada");
            self.needs_roundtrip_exit = false;
            self.exit = true;
            return Ok(());
        }

        // clock: re-render once per second
        let now_sec = Local::now().timestamp();
        if now_sec != self.last_sec {
            self.refresh_clock();
            self.dirty = true;
        }

        // lockout countdown
        if let Some(until) = self.lockout_until {
            let now = Instant::now();
            if now >= until {
                self.lockout_until = None;
                self.failure = Failure::None;
                self.fail_count = 0;
                self.last_lockout_secs = 0;
                self.dirty = true;
            } else {
                let secs = ((until - now).as_millis() as f32 / 1000.0).ceil() as u64;
                if secs != self.last_lockout_secs {
                    self.last_lockout_secs = secs;
                    self.dirty = true;
                }
            }
        }

        // PAM results
        while let Ok(outcome) = self.auth_rx.try_recv() {
            self.handle_auth(outcome);
            self.dirty = true;
            if self.exit || self.needs_roundtrip_exit {
                return Ok(());
            }
        }

        // video frames
        if let Some(video) = self.video.as_ref() {
            if let Some(frame) = video.take_latest() {
                if let Some(gpu) = self.gpu.as_mut() {
                    if frame.len() == (VIDEO_WIDTH * VIDEO_HEIGHT * 4) as usize {
                        gpu.upload_video_frame(&frame, VIDEO_WIDTH, VIDEO_HEIGHT);
                        self.dirty = true;
                    }
                }
            }
            if video.is_failed() && !self.video_failed {
                self.video_failed = true;
                log::warn!("pipeline de vídeo falhou; mantendo último frame/cor");
                self.dirty = true;
            }
        }

        // shake animation frames
        let shaking = self.shake_active();
        if shaking {
            self.dirty = true;
            self.was_shaking = true;
        } else if self.was_shaking {
            self.was_shaking = false;
            self.shake_start = None;
            self.dirty = true;
        }

        // entrance windup transition
        let entering = self.entrance_active();
        if entering {
            self.dirty = true;
            self.was_entrance = true;
        } else if self.was_entrance {
            self.was_entrance = false;
            self.dirty = true;
        }

        // tactile keystroke border pulse
        let pulsing = self.key_pulse_active();
        if pulsing {
            self.dirty = true;
            self.was_key_pulse = true;
        } else if self.was_key_pulse {
            self.was_key_pulse = false;
            self.last_key_time = None;
            self.dirty = true;
        }

        // frame-rate-independent damping for pointer parallax & typing energy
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

        // error shockwave flash
        let err_flashing = self.error_flash_active();
        if err_flashing {
            self.dirty = true;
            self.was_error_flash = true;
        } else if self.was_error_flash {
            self.was_error_flash = false;
            self.error_flash_start = None;
            self.dirty = true;
        }

        // PAM checking spinner wave
        if self.checking {
            self.dirty = true;
        }

        // per-theme ambient GPU shader animation (capped to motion.fps)
        if self.ambient_running() {
            let interval = Duration::from_millis((1000 / self.theme.config.motion.fps.clamp(1, 60)) as u64);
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

    fn handle_auth(&mut self, outcome: AuthOutcome) {
        if !self.checking {
            return;
        }
        self.checking = false;
        match outcome {
            AuthOutcome::Authenticated => {
                self.failure = Failure::None;
                self.request_unlock();
            }
            AuthOutcome::Denied(reason) => {
                log::warn!("PAM negou a tentativa ({reason})");
                audio::play(&self.theme, LockSound::Error);
                self.fail_count = self.fail_count.saturating_add(1);
                self.failure = Failure::Denied;
                self.error_flash_start = Some(Instant::now());
                if self.theme.config.motion.shake {
                    self.shake_start = Some(Instant::now());
                }
                let a = &self.theme.config.auth;
                if a.lockout_after > 0 && self.fail_count >= a.lockout_after && a.lockout_ms > 0 {
                    self.lockout_until = Some(Instant::now() + Duration::from_millis(a.lockout_ms));
                    self.last_lockout_secs = u64::MAX;
                }
            }
            AuthOutcome::ServiceError(reason) => {
                log::error!("falha de serviço PAM: {reason}");
                self.failure = Failure::Service(reason);
            }
        }
        self.dirty = true;
    }

    /// Called only after PAM accepted the password. Sends unlock_and_destroy and
    /// lets tick() roundtrip before exiting.
    fn request_unlock(&mut self) {
        if self.unlocked {
            return;
        }
        self.unlocked = true;
        audio::play(&self.theme, LockSound::Unlock);
        self.password.zeroize();
        self.password.clear();
        match self.session_lock.as_ref() {
            Some(lock) if lock.is_locked() => {
                lock.unlock();
                self.needs_roundtrip_exit = true;
            }
            Some(_) => {
                // PAM finished before the compositor's `locked` event; defer.
                self.pending_unlock = true;
            }
            None => {
                log::error!("PAM aprovou mas não há sessão bloqueada ativa");
                self.exit = true;
                self.exit_code = 3;
            }
        }
    }

    fn submit_password(&mut self) {
        if self.checking || self.unlocked || self.lockout_active() {
            return;
        }
        if self.password.is_empty() {
            if self.theme.config.motion.shake {
                self.shake_start = Some(Instant::now());
                self.dirty = true;
            }
            return;
        }
        let secret = Zeroizing::new(self.password.to_string());
        self.password.zeroize();
        self.password.clear();
        self.checking = true;
        self.failure = Failure::None;
        self.dirty = true;

        let tx = self.auth_tx.clone();
        let user = self.username.clone();
        let service = self.theme.config.auth.service.clone();
        let spawned = std::thread::Builder::new()
            .name("soberano-pam".into())
            .spawn(move || {
                // `secret` is Zeroizing<String>: wiped when the closure drops it.
                let outcome = auth::authenticate(&user, secret.as_str(), &service);
                let _ = tx.send(outcome);
            });
        if let Err(e) = spawned {
            log::error!("não foi possível iniciar thread PAM: {e}");
            self.checking = false;
            self.failure = Failure::Service(format!("thread PAM: {e}"));
        }
    }

    fn clear_password(&mut self) {
        if !self.password.is_empty() {
            self.password.zeroize();
            self.password.clear();
            if matches!(self.failure, Failure::Denied) {
                self.failure = Failure::None;
            }
            self.dirty = true;
        }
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

    fn pop_password(&mut self) {
        if !self.password.is_empty() {
            self.password.pop();
            let next = Zeroizing::new(self.password.to_string());
            // Dropping the previous Zeroizing<String> wipes its full buffer including popped bytes.
            self.password = next;
            if matches!(self.failure, Failure::Denied) {
                self.failure = Failure::None;
            }
            self.last_key_time = Some(Instant::now());
            self.typing_energy = (self.typing_energy + 0.30).min(1.0);
            self.play_key_sound();
            self.dirty = true;
        }
    }

    fn handle_key(&mut self, event: &KeyEvent) {
        if self.checking || self.unlocked || self.lockout_active() {
            return;
        }
        if event.keysym == Keysym::Return || event.keysym == Keysym::KP_Enter {
            self.submit_password();
            return;
        }
        if event.keysym == Keysym::Escape {
            self.clear_password();
            return;
        }
        if event.keysym == Keysym::BackSpace {
            self.pop_password();
            return;
        }
        // Ctrl+U clears the buffer.
        if self.mods.ctrl && matches!(event.keysym.raw(), 0x0075 | 0x0055) {
            self.clear_password();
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
            if matches!(self.failure, Failure::Denied) {
                self.failure = Failure::None;
            }
            self.last_key_time = Some(Instant::now());
            self.typing_energy = (self.typing_energy + 0.42).min(1.0);
            self.play_key_sound();
            self.dirty = true;
        }
    }

    fn ui_model(&self) -> UiModel {
        let cfg = &self.theme.config;
        let now = Instant::now();
        let status = if self.checking {
            Some(("Verificando…".to_string(), UiTone::Accent))
        } else if let Some(until) = self.lockout_until {
            if now < until {
                let secs = ((until - now).as_millis() as f32 / 1000.0).ceil() as u64;
                Some((format!("Muitas tentativas. Aguarde {secs}s"), UiTone::Warning))
            } else {
                None
            }
        } else {
            match self.failure {
                Failure::Denied => Some(("Senha incorreta".to_string(), UiTone::Error)),
                Failure::Service(_) => {
                    Some(("Falha na autenticação (PAM)".to_string(), UiTone::Error))
                }
                Failure::None => None,
            }
        };

        let time_sec = (self.lock_start.elapsed().as_secs_f64() % 3600.0) as f32;
        let entrance = if cfg.motion.entrance_ms == 0 {
            1.0
        } else {
            let t = (self.lock_start.elapsed().as_secs_f32() * 1000.0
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
            let mut ph = cfg.password.placeholder.clone();
            if cfg.layout.style == "retro-tty" && cfg.motion.ambient {
                let blink_on = ((time_sec * 1.8) as u32).is_multiple_of(2);
                if let Some(stem) = ph.strip_suffix('_') {
                    ph = if blink_on {
                        format!("{stem}█")
                    } else {
                        format!("{stem} ")
                    };
                }
            }
            (ph, true)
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
                (
                    std::iter::repeat_n(mask_char, dots).collect::<String>(),
                    false,
                )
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

        UiModel {
            clock: self.clock_str.clone(),
            date: self.date_str.clone(),
            user: self.username.clone(),
            input,
            input_placeholder,
            status,
            caps: self.caps_lock,
            hint: Some(cfg.hint.text.clone()),
            profile_pills: Vec::new(),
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
                log::error!(
                    "render falhou em {}: {e}",
                    target.logical_size().0
                );
            }
        }
        gpu.trim_atlas();
    }
}

// ---------------------------------------------------------------------------
// smithay-client-toolkit handlers
// ---------------------------------------------------------------------------

impl SessionLockHandler for LockApp {
    fn locked(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _session_lock: SessionLock) {
        log::info!("sessão bloqueada ({} output(s))", self.outputs.len());
        if !self.unlocked {
            audio::play(&self.theme, LockSound::Lock);
        }
        if self.pending_unlock {
            self.pending_unlock = false;
            if let Some(lock) = self.session_lock.as_ref() {
                if lock.is_locked() {
                    lock.unlock();
                    self.needs_roundtrip_exit = true;
                }
            }
        }
        self.dirty = true;
    }

    fn finished(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _session_lock: SessionLock) {
        if self.unlocked {
            return;
        }
        log::error!("compositor encerrou ou negou o pedido de sessão bloqueada");
        self.exit = true;
        self.exit_code = 2;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        session_lock_surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _serial: u32,
    ) {
        let Some(idx) = self
            .outputs
            .iter()
            .position(|o| o.lock_surface.wl_surface() == session_lock_surface.wl_surface())
        else {
            return;
        };
        let (w, h) = (
            configure.new_size.0.max(1),
            configure.new_size.1.max(1),
        );
        let output = self.outputs[idx].output.clone();
        let scale = self
            .output_state
            .info(&output)
            .map(|i| i.scale_factor.max(1) as u32)
            .unwrap_or(1);
        self.outputs[idx].logical_size = Some((w, h));
        self.outputs[idx].scale = scale;
        self.outputs[idx]
            .lock_surface
            .wl_surface()
            .set_buffer_scale(scale as i32);

        if self.gpu.is_none() {
            match NonNull::new(self.conn.backend().display_ptr() as *mut c_void) {
                Some(display_ptr) => {
                    let wl = self.outputs[idx].lock_surface.wl_surface().clone();
                    match GpuState::new(display_ptr, &wl, self.theme.clone()) {
                        Ok((gpu, target)) => {
                            self.gpu = Some(gpu);
                            self.outputs[idx].target = Some(target);
                        }
                        Err(e) => {
                            log::error!(
                                "wgpu indisponível: {e}. A sessão permanece bloqueada (fail-closed)."
                            );
                        }
                    }
                }
                None => log::error!("wl_display nulo; não é possível iniciar wgpu"),
            }
        } else if self.outputs[idx].target.is_none() {
            if let Some(gpu) = self.gpu.as_ref() {
                let wl = self.outputs[idx].lock_surface.wl_surface().clone();
                match gpu.new_render_target(&wl) {
                    Ok(t) => self.outputs[idx].target = Some(t),
                    Err(e) => log::error!("output sem superfície wgpu: {e}"),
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

impl CompositorHandler for LockApp {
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

impl OutputHandler for LockApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if self.session_lock.is_some() {
            self.add_output(output);
        }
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
                .lock_surface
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
        let before = self.outputs.len();
        self.outputs.retain(|o| o.output != output);
        if self.outputs.len() != before {
            log::info!("output removido; lock surfaces restantes: {}", self.outputs.len());
            self.dirty = true;
        }
    }
}

impl SeatHandler for LockApp {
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
            match self.seat_state.get_keyboard_with_repeat(
                qh,
                &seat,
                None,
                self.loop_handle.clone(),
                Box::new(|state: &mut LockApp, _kb, event| {
                    state.handle_key(&event);
                }),
            ) {
                Ok(kb) => {
                    log::info!("teclado vinculado (repeat via calloop)");
                    self.keyboard = Some(kb);
                }
                Err(e) => log::error!("falha ao obter teclado: {e}"),
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seat_state.get_pointer(qh, &seat) {
                Ok(ptr) => {
                    log::info!("ponteiro vinculado (parallax + luz reativa)");
                    self.pointer = Some(ptr);
                }
                Err(e) => log::warn!("falha ao obter ponteiro: {e}"),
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

impl KeyboardHandler for LockApp {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
        if self
            .outputs
            .iter()
            .any(|o| o.lock_surface.wl_surface() == surface)
        {
            self.keyboard_focus = true;
        }
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
        if self
            .outputs
            .iter()
            .any(|o| o.lock_surface.wl_surface() == surface)
        {
            self.keyboard_focus = false;
        }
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

impl PointerHandler for LockApp {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            if matches!(ev.kind, PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. }) {
                if let Some((lw, lh)) = self
                    .outputs
                    .iter()
                    .find(|o| o.lock_surface.wl_surface() == &ev.surface)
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

impl ProvidesRegistryState for LockApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_registry!(LockApp);
smithay_client_toolkit::delegate_dispatch2!(LockApp);
