//! Zero-dependency native Linux `evdev` gamepad engine.
//!
//! Hot-plugs Xbox, DualSense, DualShock, Switch Pro, 8BitDo and generic HID
//! controllers directly from `/dev/input/event*` using standard Linux
//! `<linux/input.h>` ioctls, with analog deadzones, smooth D-pad/stick
//! auto-repeat, and sysfs controller battery reporting.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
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
const BTN_SELECT: u16 = 0x13a; // View / Share
const BTN_START: u16 = 0x13b; // Menu / Options
const BTN_MODE: u16 = 0x13c; // Xbox Guide / PS Button
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;

// Standard absolute axes
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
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
    Confirm,     // A / Cross
    Back,        // B / Circle
    Info,        // X / Square
    Favorite,    // Y / Triangle
    PrevTab,     // LB / L1
    NextTab,     // RB / R1
    QuickAccess, // Guide / Mode / Select
    Appearance,  // Start / Menu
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

struct OpenDevice {
    file: File,
    name: String,
    abs_x: InputAbsInfo,
    abs_y: InputAbsInfo,
    dirs: DirTracker,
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
                loop {
                    match dev.file.read(&mut buf) {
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
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            dead_paths.push(path.clone());
                            break;
                        }
                    }
                }

                // Smooth stick / D-pad hold auto-repeat
                if let Some((act, since, started)) = dev.dirs.repeat_dir {
                    let threshold = if started {
                        Duration::from_millis(115)
                    } else {
                        Duration::from_millis(320)
                    };
                    if since.elapsed() >= threshold {
                        let _ = tx.send(GamepadEvent::Action(act));
                        dev.dirs.repeat_dir = Some((act, Instant::now(), true));
                    }
                }
            }

            for p in dead_paths {
                devices.remove(&p);
            }

            thread::sleep(Duration::from_millis(16));
        }
    });

    GamepadHandle { stop }
}

fn scan_and_attach_devices(devices: &mut HashMap<PathBuf, OpenDevice>) {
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
    unsafe {
        let _ = libc::ioctl(fd, eviocgabs(ABS_X as u8) as _, &mut abs_x);
        let _ = libc::ioctl(fd, eviocgabs(ABS_Y as u8) as _, &mut abs_y);
    }

    Some(OpenDevice {
        file,
        name,
        abs_x,
        abs_y,
        dirs: DirTracker::default(),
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

fn handle_event(dev: &mut OpenDevice, ev: RawInputEvent, tx: &mpsc::Sender<GamepadEvent>) {
    match ev.ev_type {
        EV_KEY => {
            if matches!(
                ev.code,
                BTN_DPAD_UP | BTN_DPAD_DOWN | BTN_DPAD_LEFT | BTN_DPAD_RIGHT
            ) {
                if ev.value == 1 {
                    if let Some(a) = dev.dirs.set_dpad_key(ev.code, true) {
                        let _ = tx.send(GamepadEvent::Action(a));
                    }
                } else if ev.value == 0 {
                    dev.dirs.set_dpad_key(ev.code, false);
                }
            } else if ev.value == 1 {
                let act = match ev.code {
                    BTN_SOUTH => Some(PadAction::Confirm),
                    BTN_EAST => Some(PadAction::Back),
                    BTN_WEST => Some(PadAction::Info),
                    BTN_NORTH => Some(PadAction::Favorite),
                    BTN_TL => Some(PadAction::PrevTab),
                    BTN_TR => Some(PadAction::NextTab),
                    BTN_MODE | BTN_SELECT => Some(PadAction::QuickAccess),
                    BTN_START => Some(PadAction::Appearance),
                    _ => None,
                };
                if let Some(a) = act {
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
                    emit_dir(&mut dev.dirs, prev, dir, PadAction::Left, PadAction::Right, tx);
                }
            }
            ABS_HAT0Y => {
                let dir = ev.value.signum() as i8;
                if dir != dev.dirs.hat_y {
                    let prev = dev.dirs.hat_y;
                    dev.dirs.hat_y = dir;
                    emit_dir(&mut dev.dirs, prev, dir, PadAction::Up, PadAction::Down, tx);
                }
            }
            ABS_X => {
                let dir = normalize_axis(ev.value, dev.abs_x.minimum, dev.abs_x.maximum, 0.34);
                if dir != dev.dirs.stick_dir_x {
                    let prev = dev.dirs.stick_dir_x;
                    dev.dirs.stick_dir_x = dir;
                    emit_dir(&mut dev.dirs, prev, dir, PadAction::Left, PadAction::Right, tx);
                }
            }
            ABS_Y => {
                let dir = normalize_axis(ev.value, dev.abs_y.minimum, dev.abs_y.maximum, 0.34);
                if dir != dev.dirs.stick_dir_y {
                    let prev = dev.dirs.stick_dir_y;
                    dev.dirs.stick_dir_y = dir;
                    emit_dir(&mut dev.dirs, prev, dir, PadAction::Up, PadAction::Down, tx);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn emit_dir(
    dirs: &mut DirTracker,
    prev: i8,
    dir: i8,
    neg: PadAction,
    pos: PadAction,
    tx: &mpsc::Sender<GamepadEvent>,
) {
    if dir < 0 {
        let _ = tx.send(GamepadEvent::Action(neg));
        dirs.repeat_dir = Some((neg, Instant::now(), false));
    } else if dir > 0 {
        let _ = tx.send(GamepadEvent::Action(pos));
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
}
