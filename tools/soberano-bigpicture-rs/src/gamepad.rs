//! Zero-dependency native Linux `evdev` gamepad engine.
//!
//! Hot-plugs Xbox, DualSense, DualShock, Switch Pro, 8BitDo and generic HID
//! controllers directly from `/dev/input/event*` using standard Linux
//! `<linux/input.h>` ioctls, with analog deadzones, smooth D-pad/stick
//! auto-repeat, and sysfs controller battery reporting.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

// Linux input event types
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

// Standard gamepad button codes (<linux/input-event-codes.h>)
const BTN_SOUTH: u16 = 0x130; // A / Cross
const BTN_EAST: u16 = 0x131; // B / Circle
const BTN_NORTH: u16 = 0x133; // Y / Triangle
const BTN_WEST: u16 = 0x134; // X / Square
const BTN_TL: u16 = 0x136; // LB / L1
const BTN_TR: u16 = 0x137; // RB / R1
const BTN_TL2: u16 = 0x138; // LT / L2 (digital)
const BTN_TR2: u16 = 0x139; // RT / R2 (digital)
const BTN_SELECT: u16 = 0x13a; // View / Share / Select
const BTN_START: u16 = 0x13b; // Menu / Options / Start
const BTN_MODE: u16 = 0x13c; // Xbox Guide / PS Button / Home
const BTN_THUMBL: u16 = 0x13d; // L3 (left stick click)
const BTN_THUMBR: u16 = 0x13e; // R3 (right stick click)
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;

// Standard absolute axes
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_Z: u16 = 0x02; // LT / L2 analog trigger
const ABS_RZ: u16 = 0x05; // RT / R2 analog trigger
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

// Linux ioctl encoding helpers (x86_64/aarch64 generic asm-generic/ioctl.h)
const IOC_READ: libc::c_ulong = 2;
const fn ior(ty: u8, nr: u8, size: usize) -> libc::c_ulong {
    (IOC_READ << 30) | ((size as libc::c_ulong) << 16) | ((ty as libc::c_ulong) << 8) | (nr as libc::c_ulong)
}
const fn eviocgname(len: usize) -> libc::c_ulong {
    ior(b'E', 0x06, len)
}
const fn eviocgbit(ev: u8, len: usize) -> libc::c_ulong {
    ior(b'E', 0x20 + ev, len)
}
const fn eviocgabs(abs: u8) -> libc::c_ulong {
    ior(b'E', 0x40 + abs, std::mem::size_of::<InputAbsInfo>())
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputAbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawInputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    ev_type: u16,
    code: u16,
    value: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,          // A / Cross
    Back,             // B / Circle
    Info,             // X / Square
    Favorite,         // Y / Triangle
    PrevTab,          // LB / L1
    NextTab,          // RB / R1
    PagePrev,         // LT / L2
    PageNext,         // RT / R2
    QuickAccess,      // Start / Menu (Sistema F1)
    Appearance,       // Select / View (Visual F2)
    Storage,          // L3 or Guide + Y (Armazenamento F3)
    Switcher,         // Guide + LB / Guide + RB (Alternador do Console F4)
    Shortcuts,        // R3, Guide short-tap, or Select + Start (Atalhos ?)
    VolumeUp,         // Guide + Up / Guide + RT
    VolumeDown,       // Guide + Down / Guide + LT
    ToggleMute,       // Guide + X
    ToggleFullscreen, // Guide + B
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControllerInfo {
    pub name: String,
    pub battery_pct: Option<u8>,
}

#[derive(Clone, Debug)]
pub enum GamepadEvent {
    Action(PadAction),
    StatusChanged(Option<ControllerInfo>),
}

#[derive(Default)]
struct DirTracker {
    dpad_up: bool,
    dpad_down: bool,
    dpad_left: bool,
    dpad_right: bool,
    stick_dir_x: i8,
    stick_dir_y: i8,
    hat_x: i8,
    hat_y: i8,
    repeat_dir: Option<(PadAction, Instant, bool)>,
}

impl DirTracker {
    fn set_dpad_key(&mut self, code: u16, pressed: bool) -> Option<PadAction> {
        let act = match code {
            BTN_DPAD_UP => {
                self.dpad_up = pressed;
                PadAction::Up
            }
            BTN_DPAD_DOWN => {
                self.dpad_down = pressed;
                PadAction::Down
            }
            BTN_DPAD_LEFT => {
                self.dpad_left = pressed;
                PadAction::Left
            }
            BTN_DPAD_RIGHT => {
                self.dpad_right = pressed;
                PadAction::Right
            }
            _ => return None,
        };
        if pressed {
            self.repeat_dir = Some((act, Instant::now(), false));
            Some(act)
        } else {
            self.reconcile_repeat_after_release(act);
            None
        }
    }

    fn fallback_active_dir(&self) -> Option<PadAction> {
        if self.dpad_up {
            Some(PadAction::Up)
        } else if self.dpad_down {
            Some(PadAction::Down)
        } else if self.dpad_left {
            Some(PadAction::Left)
        } else if self.dpad_right {
            Some(PadAction::Right)
        } else if self.hat_y < 0 {
            Some(PadAction::Up)
        } else if self.hat_y > 0 {
            Some(PadAction::Down)
        } else if self.hat_x < 0 {
            Some(PadAction::Left)
        } else if self.hat_x > 0 {
            Some(PadAction::Right)
        } else if self.stick_dir_y < 0 {
            Some(PadAction::Up)
        } else if self.stick_dir_y > 0 {
            Some(PadAction::Down)
        } else if self.stick_dir_x < 0 {
            Some(PadAction::Left)
        } else if self.stick_dir_x > 0 {
            Some(PadAction::Right)
        } else {
            None
        }
    }

    fn reconcile_repeat_after_release(&mut self, released: PadAction) {
        let should_switch = match self.repeat_dir {
            Some((cur, _, _)) => cur == released,
            None => false,
        };
        if should_switch {
            self.repeat_dir = self
                .fallback_active_dir()
                .map(|next| (next, Instant::now(), false));
        }
    }
}

#[derive(Default)]
struct ChordState {
    guide_held: bool,
    guide_consumed: bool,
    select_held: bool,
    start_held: bool,
    select_start_chord: bool,
    lt_pressed: bool,
    rt_pressed: bool,
}

impl ChordState {
    /// Translates digital button press/release (`value`: 1=press, 0=release) with support
    /// for Guide/Home console chords, Select+Start shortcut chord, and direct L3/R3/LT/RT.
    fn on_button(&mut self, code: u16, pressed: bool) -> Option<PadAction> {
        match code {
            BTN_MODE => {
                if pressed {
                    self.guide_held = true;
                    self.guide_consumed = false;
                    None
                } else {
                    let was_held = self.guide_held;
                    let consumed = self.guide_consumed;
                    self.guide_held = false;
                    self.guide_consumed = false;
                    if was_held && !consumed {
                        Some(PadAction::Shortcuts)
                    } else {
                        None
                    }
                }
            }
            BTN_SELECT => {
                if self.guide_held {
                    if pressed {
                        self.guide_consumed = true;
                        return Some(PadAction::Appearance);
                    }
                    return None;
                }
                if pressed {
                    self.select_held = true;
                    if self.start_held {
                        self.select_start_chord = true;
                        return Some(PadAction::Shortcuts);
                    }
                    None
                } else {
                    let fire = self.select_held && !self.select_start_chord;
                    self.select_held = false;
                    if !self.start_held {
                        self.select_start_chord = false;
                    }
                    fire.then_some(PadAction::Appearance)
                }
            }
            BTN_START => {
                if self.guide_held {
                    if pressed {
                        self.guide_consumed = true;
                        return Some(PadAction::QuickAccess);
                    }
                    return None;
                }
                if pressed {
                    self.start_held = true;
                    if self.select_held {
                        self.select_start_chord = true;
                        return Some(PadAction::Shortcuts);
                    }
                    None
                } else {
                    let fire = self.start_held && !self.select_start_chord;
                    self.start_held = false;
                    if !self.select_held {
                        self.select_start_chord = false;
                    }
                    fire.then_some(PadAction::QuickAccess)
                }
            }
            BTN_TL2 => self.on_trigger_left(pressed),
            BTN_TR2 => self.on_trigger_right(pressed),
            _ if !pressed => None,
            BTN_SOUTH => Some(PadAction::Confirm),
            BTN_EAST => {
                if self.guide_held {
                    self.guide_consumed = true;
                    Some(PadAction::ToggleFullscreen)
                } else {
                    Some(PadAction::Back)
                }
            }
            BTN_WEST => {
                if self.guide_held {
                    self.guide_consumed = true;
                    Some(PadAction::ToggleMute)
                } else {
                    Some(PadAction::Info)
                }
            }
            BTN_NORTH => {
                if self.guide_held {
                    self.guide_consumed = true;
                    Some(PadAction::Storage)
                } else {
                    Some(PadAction::Favorite)
                }
            }
            BTN_TL => {
                if self.guide_held {
                    self.guide_consumed = true;
                    Some(PadAction::Switcher)
                } else {
                    Some(PadAction::PrevTab)
                }
            }
            BTN_TR => {
                if self.guide_held {
                    self.guide_consumed = true;
                    Some(PadAction::Switcher)
                } else {
                    Some(PadAction::NextTab)
                }
            }
            BTN_THUMBL => Some(PadAction::Storage),
            BTN_THUMBR => Some(PadAction::Shortcuts),
            _ => None,
        }
    }

    fn on_trigger_left(&mut self, pressed: bool) -> Option<PadAction> {
        if pressed == self.lt_pressed {
            return None;
        }
        self.lt_pressed = pressed;
        if !pressed {
            return None;
        }
        if self.guide_held {
            self.guide_consumed = true;
            Some(PadAction::VolumeDown)
        } else {
            Some(PadAction::PagePrev)
        }
    }

    fn on_trigger_right(&mut self, pressed: bool) -> Option<PadAction> {
        if pressed == self.rt_pressed {
            return None;
        }
        self.rt_pressed = pressed;
        if !pressed {
            return None;
        }
        if self.guide_held {
            self.guide_consumed = true;
            Some(PadAction::VolumeUp)
        } else {
            Some(PadAction::PageNext)
        }
    }

    /// Maps directional presses while Guide is held to volume chords.
    fn map_direction(&mut self, dir: PadAction) -> PadAction {
        if self.guide_held {
            match dir {
                PadAction::Up => {
                    self.guide_consumed = true;
                    return PadAction::VolumeUp;
                }
                PadAction::Down => {
                    self.guide_consumed = true;
                    return PadAction::VolumeDown;
                }
                _ => {}
            }
        }
        dir
    }
}

struct OpenDevice {
    file: File,
    name: String,
    ino: u64,
    rdev: u64,
    abs_x: InputAbsInfo,
    abs_y: InputAbsInfo,
    abs_z: Option<InputAbsInfo>,
    abs_rz: Option<InputAbsInfo>,
    dirs: DirTracker,
    chords: ChordState,
}

/// Returns `true` when an open `/dev/input/eventX` node no longer exists or has been
/// replaced by a different device inode / device number after unplug/reconnect.
pub(crate) fn is_device_identity_stale(
    old_ino: u64,
    old_rdev: u64,
    current_meta: Option<(u64, u64)>,
) -> bool {
    match current_meta {
        Some((ino, rdev)) => ino != old_ino || rdev != old_rdev,
        None => true,
    }
}

fn device_fd_is_alive(dev: &OpenDevice) -> bool {
    let mut name_buf = [0u8; 64];
    let rc = unsafe {
        libc::ioctl(
            dev.file.as_raw_fd(),
            eviocgname(name_buf.len()) as _,
            name_buf.as_mut_ptr(),
        )
    };
    rc >= 0
}

pub struct GamepadHandle {
    stop: Arc<AtomicBool>,
}

impl Drop for GamepadHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn spawn_gamepad_listener(tx: mpsc::Sender<GamepadEvent>) -> GamepadHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);

    thread::spawn(move || {
        let mut devices: HashMap<PathBuf, OpenDevice> = HashMap::new();
        let mut last_scan = Instant::now() - Duration::from_secs(10);
        let mut last_reported: Option<ControllerInfo> = None;

        while !stop_bg.load(Ordering::Relaxed) {
            if last_scan.elapsed() >= Duration::from_secs(2) {
                scan_and_attach_devices(&mut devices);
                let current = devices.values().next().map(|d| ControllerInfo {
                    name: d.name.clone(),
                    battery_pct: read_controller_battery(),
                });
                if current != last_reported {
                    last_reported = current.clone();
                    let _ = tx.send(GamepadEvent::StatusChanged(current));
                }
                last_scan = Instant::now();
            }

            let mut dead_paths = Vec::new();
            let ev_size = std::mem::size_of::<RawInputEvent>();
            let mut buf = vec![0u8; ev_size * 16];

            for (path, dev) in devices.iter_mut() {
                let mut disconnected = false;
                loop {
                    match dev.file.read(&mut buf) {
                        Ok(0) => {
                            disconnected = true;
                            dead_paths.push(path.clone());
                            break;
                        }
                        Ok(n) if n >= ev_size => {
                            let count = n / ev_size;
                            for i in 0..count {
                                let ev = unsafe {
                                    std::ptr::read_unaligned(
                                        buf.as_ptr().add(i * ev_size) as *const RawInputEvent
                                    )
                                };
                                handle_event(dev, ev, &tx);
                            }
                        }
                        Ok(_) => break,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            disconnected = true;
                            dead_paths.push(path.clone());
                            break;
                        }
                    }
                }

                // Clear directional repeat immediately on disconnect so no phantom ticks fire
                if disconnected {
                    dev.dirs = DirTracker::default();
                    dev.chords = ChordState::default();
                    continue;
                }

                // Smooth stick / D-pad hold auto-repeat
                if let Some((act, since, started)) = dev.dirs.repeat_dir {
                    let threshold = if started {
                        Duration::from_millis(115)
                    } else {
                        Duration::from_millis(320)
                    };
                    if since.elapsed() >= threshold {
                        let mapped = dev.chords.map_direction(act);
                        let _ = tx.send(GamepadEvent::Action(mapped));
                        dev.dirs.repeat_dir = Some((act, Instant::now(), true));
                    }
                }
            }

            if !dead_paths.is_empty() {
                for p in dead_paths {
                    devices.remove(&p);
                }
                let current = devices.values().next().map(|d| ControllerInfo {
                    name: d.name.clone(),
                    battery_pct: read_controller_battery(),
                });
                if current != last_reported {
                    last_reported = current.clone();
                    let _ = tx.send(GamepadEvent::StatusChanged(current));
                }
            }

            thread::sleep(Duration::from_millis(16));
        }
    });

    GamepadHandle { stop }
}

fn scan_and_attach_devices(devices: &mut HashMap<PathBuf, OpenDevice>) {
    // Prune disconnected, unlinked, or recycled /dev/input/eventX handles BEFORE scanning
    // so reconnecting a gamepad onto the same event node immediately re-opens the fresh fd.
    devices.retain(|path, dev| {
        let cur_meta = fs::metadata(path).ok().map(|m| (m.ino(), m.rdev()));
        !is_device_identity_stale(dev.ino, dev.rdev, cur_meta) && device_fd_is_alive(dev)
    });

    let Ok(rd) = fs::read_dir("/dev/input") else {
        return;
    };
    for ent in rd.flatten() {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        if !name.starts_with("event") || devices.contains_key(&path) {
            continue;
        }
        if let Some(dev) = try_open_gamepad(&path) {
            devices.insert(path, dev);
        }
    }
}

fn try_open_gamepad(path: &PathBuf) -> Option<OpenDevice> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let fd = file.as_raw_fd();

    // Verify EV_KEY bitfield has BTN_SOUTH (0x130) — the universal Linux gamepad marker.
    let mut key_bits = [0u8; 96]; // covers keys 0..768
    let rc = unsafe {
        libc::ioctl(
            fd,
            eviocgbit(EV_KEY as u8, key_bits.len()) as _,
            key_bits.as_mut_ptr(),
        )
    };
    if rc < 0 || !bit_is_set(&key_bits, BTN_SOUTH as usize) {
        return None;
    }

    let mut name_buf = [0u8; 128];
    let nrc = unsafe {
        libc::ioctl(
            fd,
            eviocgname(name_buf.len()) as _,
            name_buf.as_mut_ptr(),
        )
    };
    let name = if nrc > 0 {
        let end = name_buf.iter().position(|b| *b == 0).unwrap_or(name_buf.len());
        String::from_utf8_lossy(&name_buf[..end]).trim().to_string()
    } else {
        "Gamepad".to_string()
    };

    let mut abs_x = InputAbsInfo {
        minimum: -32768,
        maximum: 32767,
        ..Default::default()
    };
    let mut abs_y = abs_x;
    let mut abs_z = InputAbsInfo::default();
    let mut abs_rz = InputAbsInfo::default();
    let (has_z, has_rz) = unsafe {
        let _ = libc::ioctl(fd, eviocgabs(ABS_X as u8) as _, &mut abs_x);
        let _ = libc::ioctl(fd, eviocgabs(ABS_Y as u8) as _, &mut abs_y);
        let rz_ok = libc::ioctl(fd, eviocgabs(ABS_RZ as u8) as _, &mut abs_rz) >= 0
            && abs_rz.maximum > abs_rz.minimum;
        let z_ok = libc::ioctl(fd, eviocgabs(ABS_Z as u8) as _, &mut abs_z) >= 0
            && abs_z.maximum > abs_z.minimum;
        (z_ok, rz_ok)
    };

    let (ino, rdev) = file
        .metadata()
        .map(|m| (m.ino(), m.rdev()))
        .unwrap_or((0, 0));

    Some(OpenDevice {
        file,
        name,
        ino,
        rdev,
        abs_x,
        abs_y,
        abs_z: has_z.then_some(abs_z),
        abs_rz: has_rz.then_some(abs_rz),
        dirs: DirTracker::default(),
        chords: ChordState::default(),
    })
}

fn bit_is_set(bits: &[u8], code: usize) -> bool {
    let idx = code / 8;
    let bit = code % 8;
    bits.get(idx).map(|b| (b & (1 << bit)) != 0).unwrap_or(false)
}

pub fn normalize_axis(value: i32, min: i32, max: i32, deadzone: f32) -> i8 {
    if max <= min {
        return 0;
    }
    let center = (min as f64 + max as f64) * 0.5;
    let half = ((max as f64) - (min as f64)) * 0.5;
    if half <= 1.0 {
        return 0;
    }
    let norm = ((value as f64) - center) / half;
    if norm >= deadzone as f64 {
        1
    } else if norm <= -(deadzone as f64) {
        -1
    } else {
        0
    }
}

pub fn normalize_trigger(value: i32, min: i32, max: i32, currently_pressed: bool) -> bool {
    if max <= min {
        return false;
    }
    let ratio = ((value as f64) - (min as f64)) / ((max as f64) - (min as f64));
    if currently_pressed {
        ratio >= 0.35
    } else {
        ratio >= 0.58
    }
}

fn handle_event(dev: &mut OpenDevice, ev: RawInputEvent, tx: &mpsc::Sender<GamepadEvent>) {
    match ev.ev_type {
        EV_KEY => {
            if matches!(
                ev.code,
                BTN_DPAD_UP | BTN_DPAD_DOWN | BTN_DPAD_LEFT | BTN_DPAD_RIGHT
            ) {
                if ev.value == 1 {
                    if let Some(a) = dev.dirs.set_dpad_key(ev.code, true) {
                        let mapped = dev.chords.map_direction(a);
                        let _ = tx.send(GamepadEvent::Action(mapped));
                    }
                } else if ev.value == 0 {
                    dev.dirs.set_dpad_key(ev.code, false);
                }
            } else if ev.value == 1 || ev.value == 0 {
                if let Some(a) = dev.chords.on_button(ev.code, ev.value == 1) {
                    let _ = tx.send(GamepadEvent::Action(a));
                }
            }
        }
        EV_ABS => match ev.code {
            ABS_HAT0X => {
                let dir = ev.value.signum() as i8;
                if dir != dev.dirs.hat_x {
                    let prev = dev.dirs.hat_x;
                    dev.dirs.hat_x = dir;
                    emit_dir(
                        &mut dev.dirs,
                        &mut dev.chords,
                        prev,
                        dir,
                        PadAction::Left,
                        PadAction::Right,
                        tx,
                    );
                }
            }
            ABS_HAT0Y => {
                let dir = ev.value.signum() as i8;
                if dir != dev.dirs.hat_y {
                    let prev = dev.dirs.hat_y;
                    dev.dirs.hat_y = dir;
                    emit_dir(
                        &mut dev.dirs,
                        &mut dev.chords,
                        prev,
                        dir,
                        PadAction::Up,
                        PadAction::Down,
                        tx,
                    );
                }
            }
            ABS_X => {
                let dir = normalize_axis(ev.value, dev.abs_x.minimum, dev.abs_x.maximum, 0.34);
                if dir != dev.dirs.stick_dir_x {
                    let prev = dev.dirs.stick_dir_x;
                    dev.dirs.stick_dir_x = dir;
                    emit_dir(
                        &mut dev.dirs,
                        &mut dev.chords,
                        prev,
                        dir,
                        PadAction::Left,
                        PadAction::Right,
                        tx,
                    );
                }
            }
            ABS_Y => {
                let dir = normalize_axis(ev.value, dev.abs_y.minimum, dev.abs_y.maximum, 0.34);
                if dir != dev.dirs.stick_dir_y {
                    let prev = dev.dirs.stick_dir_y;
                    dev.dirs.stick_dir_y = dir;
                    emit_dir(
                        &mut dev.dirs,
                        &mut dev.chords,
                        prev,
                        dir,
                        PadAction::Up,
                        PadAction::Down,
                        tx,
                    );
                }
            }
            ABS_Z => {
                if let Some(info) = dev.abs_z {
                    let pressed =
                        normalize_trigger(ev.value, info.minimum, info.maximum, dev.chords.lt_pressed);
                    if let Some(a) = dev.chords.on_trigger_left(pressed) {
                        let _ = tx.send(GamepadEvent::Action(a));
                    }
                }
            }
            ABS_RZ => {
                if let Some(info) = dev.abs_rz {
                    let pressed =
                        normalize_trigger(ev.value, info.minimum, info.maximum, dev.chords.rt_pressed);
                    if let Some(a) = dev.chords.on_trigger_right(pressed) {
                        let _ = tx.send(GamepadEvent::Action(a));
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn emit_dir(
    dirs: &mut DirTracker,
    chords: &mut ChordState,
    prev: i8,
    dir: i8,
    neg: PadAction,
    pos: PadAction,
    tx: &mpsc::Sender<GamepadEvent>,
) {
    if dir < 0 {
        let mapped = chords.map_direction(neg);
        let _ = tx.send(GamepadEvent::Action(mapped));
        dirs.repeat_dir = Some((neg, Instant::now(), false));
    } else if dir > 0 {
        let mapped = chords.map_direction(pos);
        let _ = tx.send(GamepadEvent::Action(mapped));
        dirs.repeat_dir = Some((pos, Instant::now(), false));
    } else if prev != 0 {
        let released = if prev < 0 { neg } else { pos };
        dirs.reconcile_repeat_after_release(released);
    }
}

fn read_controller_battery() -> Option<u8> {
    let rd = fs::read_dir("/sys/class/power_supply").ok()?;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
        let is_pad = name.contains("ps-controller")
            || name.contains("sony")
            || name.contains("xbox")
            || name.contains("nintendo")
            || name.contains("hid-");
        if is_pad {
            if let Ok(cap) = fs::read_to_string(ent.path().join("capacity")) {
                if let Ok(pct) = cap.trim().parse::<u8>() {
                    return Some(pct.min(100));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadzone_normalizes_signed_and_unsigned_axes() {
        // Signed Xbox/Switch axis (-32768..32767)
        assert_eq!(normalize_axis(0, -32768, 32767, 0.30), 0);
        assert_eq!(normalize_axis(5000, -32768, 32767, 0.30), 0);
        assert_eq!(normalize_axis(22000, -32768, 32767, 0.30), 1);
        assert_eq!(normalize_axis(-25000, -32768, 32767, 0.30), -1);

        // Unsigned DualSense axis (0..255)
        assert_eq!(normalize_axis(128, 0, 255, 0.30), 0);
        assert_eq!(normalize_axis(240, 0, 255, 0.30), 1);
        assert_eq!(normalize_axis(15, 0, 255, 0.30), -1);
    }

    #[test]
    fn bit_test_matches_btn_south() {
        let mut bits = [0u8; 96];
        bits[(BTN_SOUTH as usize) / 8] |= 1 << ((BTN_SOUTH as usize) % 8);
        assert!(bit_is_set(&bits, BTN_SOUTH as usize));
        assert!(!bit_is_set(&bits, BTN_EAST as usize));
    }

    #[test]
    fn dpad_release_preserves_other_held_direction() {
        let mut dirs = DirTracker::default();
        assert_eq!(dirs.set_dpad_key(BTN_DPAD_RIGHT, true), Some(PadAction::Right));
        assert_eq!(dirs.repeat_dir.map(|r| r.0), Some(PadAction::Right));

        // Press Down while Right is still held
        assert_eq!(dirs.set_dpad_key(BTN_DPAD_DOWN, true), Some(PadAction::Down));
        assert_eq!(dirs.repeat_dir.map(|r| r.0), Some(PadAction::Down));

        // Release Down -> repeat MUST fall back to Right instead of cancelling
        assert_eq!(dirs.set_dpad_key(BTN_DPAD_DOWN, false), None);
        assert_eq!(dirs.repeat_dir.map(|r| r.0), Some(PadAction::Right));

        // Release Right -> now nothing is held
        assert_eq!(dirs.set_dpad_key(BTN_DPAD_RIGHT, false), None);
        assert_eq!(dirs.repeat_dir, None);
    }

    #[test]
    fn guide_short_tap_opens_shortcuts_and_chords_do_not() {
        let mut chords = ChordState::default();
        // Short Guide tap -> Shortcuts on release
        assert_eq!(chords.on_button(BTN_MODE, true), None);
        assert_eq!(chords.on_button(BTN_MODE, false), Some(PadAction::Shortcuts));

        // Guide + Up -> VolumeUp, Guide release suppressed
        assert_eq!(chords.on_button(BTN_MODE, true), None);
        assert_eq!(chords.map_direction(PadAction::Up), PadAction::VolumeUp);
        assert_eq!(chords.on_button(BTN_MODE, false), None);

        // Guide + Y -> Storage, Guide + X -> ToggleMute, Guide + B -> Fullscreen, Guide + LB/RB -> Switcher
        assert_eq!(chords.on_button(BTN_MODE, true), None);
        assert_eq!(chords.on_button(BTN_NORTH, true), Some(PadAction::Storage));
        assert_eq!(chords.on_button(BTN_WEST, true), Some(PadAction::ToggleMute));
        assert_eq!(chords.on_button(BTN_EAST, true), Some(PadAction::ToggleFullscreen));
        assert_eq!(chords.on_button(BTN_TL, true), Some(PadAction::Switcher));
        assert_eq!(chords.on_button(BTN_TR, true), Some(PadAction::Switcher));
        assert_eq!(chords.on_button(BTN_MODE, false), None);
    }

    #[test]
    fn select_start_chord_and_stick_clicks_and_triggers_work() {
        let mut chords = ChordState::default();
        // Direct L3 / R3
        assert_eq!(chords.on_button(BTN_THUMBL, true), Some(PadAction::Storage));
        assert_eq!(chords.on_button(BTN_THUMBR, true), Some(PadAction::Shortcuts));

        // Single Start / Select
        assert_eq!(chords.on_button(BTN_START, true), None);
        assert_eq!(chords.on_button(BTN_START, false), Some(PadAction::QuickAccess));
        assert_eq!(chords.on_button(BTN_SELECT, true), None);
        assert_eq!(chords.on_button(BTN_SELECT, false), Some(PadAction::Appearance));

        // Select + Start chord -> Shortcuts (and releases do NOT emit QuickAccess/Appearance)
        assert_eq!(chords.on_button(BTN_SELECT, true), None);
        assert_eq!(chords.on_button(BTN_START, true), Some(PadAction::Shortcuts));
        assert_eq!(chords.on_button(BTN_START, false), None);
        assert_eq!(chords.on_button(BTN_SELECT, false), None);

        // Analog trigger hysteresis (0..255 DualSense & 0..1023 Xbox)
        assert!(!normalize_trigger(100, 0, 255, false));
        assert!(normalize_trigger(180, 0, 255, false));
        assert!(normalize_trigger(110, 0, 255, true));
        assert!(!normalize_trigger(40, 0, 255, true));
    }

    #[test]
    fn device_identity_check_detects_unplug_and_node_recycling() {
        assert!(!is_device_identity_stale(100, 3328, Some((100, 3328))));
        assert!(is_device_identity_stale(100, 3328, None));
        assert!(is_device_identity_stale(100, 3328, Some((101, 3328))));
        assert!(is_device_identity_stale(100, 3328, Some((100, 3329))));
    }
}
