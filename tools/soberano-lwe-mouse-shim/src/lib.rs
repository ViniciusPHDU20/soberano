//! Hyprland Global Cursor Shim for `linux-wallpaperengine`.
//!
//! `linux-wallpaperengine` (including `Become-ILLUSORY/linux-wallpaperengine` v1.0.1)
//! queries Hyprland's cursor position in `WaylandMouseInput::update()`, storing it into
//! `m_position`, but `WaylandMouseInput::position()` only reads `viewport->mousePos` from
//! `wl_pointer` events. On Hyprland, `--layer background` does not receive `wl_pointer`
//! events (and any open window blocks `wl_pointer` on `--layer bottom`), leaving mouse
//! parallax, X-Ray (`g_PointerPosition`), particle `ControlPoint` attraction/trails,
//! SceneScript cursor APIs, and Web CEF hover frozen at screen center.
//!
//! This zero-dependency `LD_PRELOAD` shim overrides:
//! 1. `_ZNK15WallpaperEngine5Input7Drivers17WaylandMouseInput8positionEv` without touching
//!    any internal C++ struct fields (100% ABI-independent across `linux-wallpaperengine`
//!    forks and versions), querying Hyprland IPC `j/cursorpos` at up to 125 Hz and falling
//!    back seamlessly via `dlsym(RTLD_NEXT, ...)` on non-Hyprland compositors.
//! 2. `eglSwapBuffers` to force `eglSwapInterval(display, 0)` once per EGL surface (one per
//!    monitor), plus `eglDestroySurface` to forget recreated surfaces. On NVIDIA's Wayland
//!    EGL, the default swap interval 1 blocks ~one vblank inside `eglSwapBuffers` even
//!    though LWE already paces itself with `wl_surface_frame`; that double wait halves
//!    effective refresh (82.5 fps on 165 Hz). Disabling EGL's internal wait lets LWE's
//!    own frame-callback pacer run at the full display rate (165 fps on 165 Hz).

use std::env;
use std::ffi::c_void;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

const RTLD_NEXT: *mut c_void = (-1isize) as *mut c_void;
const SYMBOL_NAME: &[u8] =
    b"_ZNK15WallpaperEngine5Input7Drivers17WaylandMouseInput8positionEv\0";
const EGL_SWAP_BUFFERS_SYMBOL: &[u8] = b"eglSwapBuffers\0";
const EGL_SWAP_INTERVAL_SYMBOL: &[u8] = b"eglSwapInterval\0";
const EGL_GET_CURRENT_SURFACE_SYMBOL: &[u8] = b"eglGetCurrentSurface\0";
const EGL_DESTROY_SURFACE_SYMBOL: &[u8] = b"eglDestroySurface\0";
/// `EGL_DRAW` from EGL 1.4 (`eglGetCurrentSurface` readdraw selector).
const EGL_DRAW: i32 = 0x3059;
/// One entry per output viewport; far above any real monitor count.
const MAX_TRACKED_SURFACES: usize = 32;

type EglSwapBuffersFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type EglSwapIntervalFn = unsafe extern "C" fn(*mut c_void, i32) -> u32;
type EglGetCurrentSurfaceFn = unsafe extern "C" fn(i32) -> *mut c_void;
type EglDestroySurfaceFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;

#[derive(Clone, Copy)]
struct EglFns {
    swap_buffers: usize,
    swap_interval: usize,
    get_current_surface: usize,
    destroy_surface: usize,
}

static EGL_FNS: OnceLock<EglFns> = OnceLock::new();
static SWAP_ZERO_SURFACES: Mutex<SurfaceSet> = Mutex::new(SurfaceSet::new());

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const i8) -> *mut c_void;
}

fn egl_fns() -> EglFns {
    *EGL_FNS.get_or_init(|| unsafe {
        let sym = |name: &[u8]| dlsym(RTLD_NEXT, name.as_ptr() as *const i8) as usize;
        EglFns {
            swap_buffers: sym(EGL_SWAP_BUFFERS_SYMBOL),
            swap_interval: sym(EGL_SWAP_INTERVAL_SYMBOL),
            get_current_surface: sym(EGL_GET_CURRENT_SURFACE_SYMBOL),
            destroy_surface: sym(EGL_DESTROY_SURFACE_SYMBOL),
        }
    })
}

/// Fixed-capacity set of EGL surface handles that already run with swap interval 0.
/// `eglSwapInterval` only affects the draw surface bound at call time, and LWE owns one
/// EGL window surface per monitor, so the setting must be tracked per surface.
pub struct SurfaceSet {
    items: [usize; MAX_TRACKED_SURFACES],
    len: usize,
}

impl SurfaceSet {
    pub const fn new() -> Self {
        Self {
            items: [0; MAX_TRACKED_SURFACES],
            len: 0,
        }
    }

    pub fn contains(&self, surface: usize) -> bool {
        self.items[..self.len].contains(&surface)
    }

    /// Returns `false` when full; the caller then just re-applies the interval next frame.
    pub fn insert(&mut self, surface: usize) -> bool {
        if surface == 0 || self.contains(surface) {
            return true;
        }
        if self.len == MAX_TRACKED_SURFACES {
            return false;
        }
        self.items[self.len] = surface;
        self.len += 1;
        true
    }

    pub fn remove(&mut self, surface: usize) {
        if let Some(idx) = self.items[..self.len].iter().position(|&s| s == surface) {
            self.len -= 1;
            self.items[idx] = self.items[self.len];
            self.items[self.len] = 0;
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for SurfaceSet {
    fn default() -> Self {
        Self::new()
    }
}

/// Dynamic override for `eglSwapBuffers`: sets swap interval 0 once per EGL surface so
/// LWE's own `wl_surface_frame` pacing controls the presentation rate on every monitor.
///
/// # Safety
/// Called by the Wayland/EGL client with valid EGL display/surface handles.
#[no_mangle]
pub unsafe extern "C" fn eglSwapBuffers(display: *mut c_void, surface: *mut c_void) -> u32 {
    let fns = egl_fns();

    if fns.swap_interval != 0 && !surface.is_null() {
        let surf_key = surface as usize;
        let mut applied = SWAP_ZERO_SURFACES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !applied.contains(surf_key) {
            // eglSwapInterval targets the current draw surface. LWE calls makeCurrent()
            // for this viewport right before swapping; verify it so the setting never
            // lands on a different monitor's surface.
            let bound_to_this = if fns.get_current_surface != 0 {
                let get_current: EglGetCurrentSurfaceFn =
                    std::mem::transmute(fns.get_current_surface);
                get_current(EGL_DRAW) == surface
            } else {
                true
            };
            if bound_to_this {
                let set_interval: EglSwapIntervalFn = std::mem::transmute(fns.swap_interval);
                if set_interval(display, 0) != 0 {
                    applied.insert(surf_key);
                }
            }
        }
    }

    if fns.swap_buffers == 0 {
        return 0;
    }
    let swap_buffers: EglSwapBuffersFn = std::mem::transmute(fns.swap_buffers);
    swap_buffers(display, surface)
}

/// Dynamic override for `eglDestroySurface`: forgets the handle so a recreated surface
/// (monitor hotplug, DPMS wake, resize) that reuses the same address gets interval 0 again.
///
/// # Safety
/// Called by the EGL client with valid EGL display/surface handles.
#[no_mangle]
pub unsafe extern "C" fn eglDestroySurface(display: *mut c_void, surface: *mut c_void) -> u32 {
    SWAP_ZERO_SURFACES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(surface as usize);

    let fns = egl_fns();
    if fns.destroy_surface == 0 {
        return 0;
    }
    let destroy: EglDestroySurfaceFn = std::mem::transmute(fns.destroy_surface);
    destroy(display, surface)
}

/// System V AMD64 ABI match for `glm::dvec2` (returned in `xmm0` = `x`, `xmm1` = `y`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DVec2 {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MonitorRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
    transform: i32,
    focused: bool,
    disabled: bool,
}

struct ShimState {
    sock_path: Option<PathBuf>,
    monitors: Vec<MonitorRect>,
    monitors_updated: Option<Instant>,
    cached_pos: Option<DVec2>,
    last_poll: Option<Instant>,
}

impl ShimState {
    fn new() -> Self {
        Self {
            sock_path: None,
            monitors: Vec::new(),
            monitors_updated: None,
            cached_pos: None,
            last_poll: None,
        }
    }
}

static STATE: OnceLock<Mutex<ShimState>> = OnceLock::new();

fn resolve_runtime_dir() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return p;
        }
    }
    if let Ok(meta) = fs::metadata("/proc/self") {
        let cand = PathBuf::from(format!("/run/user/{}", meta.uid()));
        if cand.is_dir() {
            return cand;
        }
    }
    PathBuf::from("/tmp")
}

fn find_hypr_socket() -> Option<PathBuf> {
    let base = resolve_runtime_dir().join("hypr");
    if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let trimmed = sig.trim();
        if !trimmed.is_empty() {
            let p = base.join(trimmed).join(".socket.sock");
            if p.exists() {
                return Some(p);
            }
        }
    }
    let entries = fs::read_dir(&base).ok()?;
    entries
        .flatten()
        .filter_map(|e| {
            let sock = e.path().join(".socket.sock");
            if !sock.exists() {
                return None;
            }
            let mtime = fs::metadata(&sock)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            Some((mtime, sock))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

fn query_hypr_raw(sock_path: &Path, req: &[u8]) -> Option<String> {
    let mut stream = UnixStream::connect(sock_path).ok()?;
    let timeout = Some(Duration::from_millis(25));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    stream.write_all(req).ok()?;
    let mut buf = Vec::with_capacity(2048);
    stream.read_to_end(&mut buf).ok()?;
    if buf.is_empty() {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn extract_json_number(obj: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0usize;
    while let Some(rel) = obj[search_from..].find(&needle) {
        let after_key = search_from + rel + needle.len();
        let rest = obj[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_str = after_colon.trim_start();
            let mut end = 0usize;
            for (i, ch) in val_str.char_indices() {
                if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E') {
                    end = i + ch.len_utf8();
                } else {
                    break;
                }
            }
            if end > 0 {
                if let Ok(v) = val_str[..end].parse::<f64>() {
                    if v.is_finite() {
                        return Some(v);
                    }
                }
            }
        }
        search_from = after_key;
    }
    None
}

fn extract_json_bool(obj: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0usize;
    while let Some(rel) = obj[search_from..].find(&needle) {
        let after_key = search_from + rel + needle.len();
        let rest = obj[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_str = after_colon.trim_start();
            if val_str.starts_with("true") {
                return Some(true);
            }
            if val_str.starts_with("false") {
                return Some(false);
            }
        }
        search_from = after_key;
    }
    None
}

fn parse_cursor_xy(json: &str) -> Option<(f64, f64)> {
    let x = extract_json_number(json, "x")?;
    let y = extract_json_number(json, "y")?;
    Some((x, y))
}

fn parse_monitors(json: &str) -> Vec<MonitorRect> {
    let mut result = Vec::new();
    let mut depth = 0i32;
    let mut obj_start: Option<usize> = None;
    let mut in_str = false;
    let mut escape = false;

    for (idx, ch) in json.char_indices() {
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(start) = obj_start.take() {
                        let slice = &json[start..=idx];
                        let disabled = extract_json_bool(slice, "disabled").unwrap_or(false);
                        if disabled {
                            continue;
                        }
                        if let (Some(width), Some(height)) = (
                            extract_json_number(slice, "width"),
                            extract_json_number(slice, "height"),
                        ) {
                            if width > 0.0 && height > 0.0 {
                                result.push(MonitorRect {
                                    x: extract_json_number(slice, "x").unwrap_or(0.0),
                                    y: extract_json_number(slice, "y").unwrap_or(0.0),
                                    width,
                                    height,
                                    scale: extract_json_number(slice, "scale").unwrap_or(1.0),
                                    transform: extract_json_number(slice, "transform")
                                        .map(|v| v as i32)
                                        .unwrap_or(0),
                                    focused: extract_json_bool(slice, "focused").unwrap_or(false),
                                    disabled: false,
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    result
}

fn map_cursor_to_lwe(cx: f64, cy: f64, monitors: &[MonitorRect]) -> Option<DVec2> {
    if monitors.is_empty() {
        return None;
    }

    let eff_dims = |m: &MonitorRect| -> (f64, f64, f64) {
        let (pw, ph) = if m.transform.rem_euclid(2) == 1 {
            (m.height, m.width)
        } else {
            (m.width, m.height)
        };
        let scale = if m.scale.is_finite() && m.scale > 0.05 {
            m.scale
        } else {
            1.0
        };
        (pw / scale, ph / scale, scale)
    };

    let selected = monitors
        .iter()
        .find(|m| {
            let (lw, lh, _) = eff_dims(m);
            cx >= m.x && cx <= m.x + lw && cy >= m.y && cy <= m.y + lh
        })
        .or_else(|| monitors.iter().find(|m| m.focused))
        .or_else(|| monitors.first())?;

    let (lw, lh, scale) = eff_dims(selected);
    let local_x = (cx - selected.x).clamp(0.0, lw);
    let local_y = (cy - selected.y).clamp(0.0, lh);

    // Match WaylandMouseInput / handlePointerMotion coordinate space:
    // physical pixels with Y flipped (0 = bottom, height = top).
    Some(DVec2 {
        x: local_x * scale,
        y: (lh - local_y) * scale,
    })
}

fn query_hyprland_position() -> Option<DVec2> {
    let lock = STATE.get_or_init(|| Mutex::new(ShimState::new()));
    let mut st = lock.lock().ok()?;
    let now = Instant::now();

    if let (Some(last), Some(cached)) = (st.last_poll, st.cached_pos) {
        if now.duration_since(last) < Duration::from_millis(8) {
            return Some(cached);
        }
    }

    if st.sock_path.as_ref().is_none_or(|p| !p.exists()) {
        st.sock_path = find_hypr_socket();
    }
    let sock = st.sock_path.clone()?;

    let needs_monitors = st.monitors.is_empty()
        || st
            .monitors_updated
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(2));
    if needs_monitors {
        if let Some(raw_mon) = query_hypr_raw(&sock, b"j/monitors") {
            let parsed = parse_monitors(&raw_mon);
            if !parsed.is_empty() {
                st.monitors = parsed;
                st.monitors_updated = Some(now);
            }
        }
    }
    if st.monitors.is_empty() {
        return st.cached_pos;
    }

    if let Some(raw_pos) = query_hypr_raw(&sock, b"j/cursorpos") {
        if let Some((cx, cy)) = parse_cursor_xy(&raw_pos) {
            if let Some(mapped) = map_cursor_to_lwe(cx, cy, &st.monitors) {
                st.cached_pos = Some(mapped);
                st.last_poll = Some(now);
                return Some(mapped);
            }
        }
    } else {
        st.sock_path = None;
    }

    st.cached_pos
}

unsafe fn call_original_position(this: *const c_void) -> DVec2 {
    if this.is_null() {
        return DVec2 { x: 0.0, y: 0.0 };
    }
    let ptr = dlsym(RTLD_NEXT, SYMBOL_NAME.as_ptr() as *const i8);
    if ptr.is_null() {
        return DVec2 { x: 0.0, y: 0.0 };
    }
    let orig: unsafe extern "C" fn(*const c_void) -> DVec2 = std::mem::transmute(ptr);
    orig(this)
}

/// Dynamic override for `WallpaperEngine::Input::Drivers::WaylandMouseInput::position() const`.
///
/// # Safety
/// Called exclusively through `linux-wallpaperengine`'s dynamic vtable with a valid
/// `WaylandMouseInput const*` receiver pointer (or falls back safely to `(0, 0)` if null).
#[no_mangle]
pub unsafe extern "C" fn _ZNK15WallpaperEngine5Input7Drivers17WaylandMouseInput8positionEv(
    this: *const c_void,
) -> DVec2 {
    if let Some(pos) = query_hyprland_position() {
        return pos;
    }
    call_original_position(this)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_set_tracks_each_monitor_and_forgets_destroyed_surfaces() {
        let mut set = SurfaceSet::new();
        assert!(set.is_empty());
        assert!(set.insert(0x1000));
        assert!(set.insert(0x2000));
        assert!(set.insert(0x1000));
        assert!(set.insert(0));
        assert_eq!(set.len(), 2);
        assert!(set.contains(0x1000) && set.contains(0x2000));

        set.remove(0x1000);
        assert!(!set.contains(0x1000));
        assert!(set.contains(0x2000));
        set.remove(0xdead);
        assert_eq!(set.len(), 1);

        for i in 1..MAX_TRACKED_SURFACES {
            assert!(set.insert(0x10_0000 + i));
        }
        assert_eq!(set.len(), MAX_TRACKED_SURFACES);
        assert!(!set.insert(0xffff_0000));
        assert!(set.insert(0x2000));
    }

    #[test]
    fn parses_cursorpos_json_including_negative_and_float() {
        assert_eq!(
            parse_cursor_xy("\n{\n    \"x\": 676,\n    \"y\": 645\n}\n"),
            Some((676.0, 645.0))
        );
        assert_eq!(
            parse_cursor_xy(r#"{"x": -120.5, "y": 42.25}"#),
            Some((-120.5, 42.25))
        );
    }

    #[test]
    fn parses_monitors_and_maps_hidpi_and_multimonitor_y_flip() {
        let raw = r#"[
            {"id":0,"name":"DP-2","width":1920,"height":1080,"x":0,"y":0,"scale":1.0,"transform":0,"focused":true,"disabled":false},
            {"id":1,"name":"HDMI-A-1","width":3840,"height":2160,"x":1920,"y":0,"scale":2.0,"transform":0,"focused":false,"disabled":false},
            {"id":2,"name":"DP-3","width":1920,"height":1080,"x":3840,"y":0,"scale":1.0,"transform":0,"focused":false,"disabled":true}
        ]"#;
        let mons = parse_monitors(raw);
        assert_eq!(mons.len(), 2);

        // Primary 1920x1080 @ 1.0: top-left (0,0) -> (0, 1080), center (960, 540) -> (960, 540)
        assert_eq!(
            map_cursor_to_lwe(0.0, 0.0, &mons),
            Some(DVec2 { x: 0.0, y: 1080.0 })
        );
        assert_eq!(
            map_cursor_to_lwe(960.0, 540.0, &mons),
            Some(DVec2 { x: 960.0, y: 540.0 })
        );
        assert_eq!(
            map_cursor_to_lwe(1920.0, 1080.0, &mons),
            Some(DVec2 { x: 1920.0, y: 0.0 })
        );

        // Secondary 4K @ 2.0 (logical 1920x1080 starting at x=1920):
        // logical (1920 + 480, 270) -> physical (960, 1620)
        assert_eq!(
            map_cursor_to_lwe(2400.0, 270.0, &mons),
            Some(DVec2 {
                x: 960.0,
                y: 1620.0
            })
        );
    }

    #[test]
    fn rotated_monitor_swaps_width_and_height() {
        let raw = r#"[{"id":0,"name":"DP-1","width":1920,"height":1080,"x":0,"y":0,"scale":1.0,"transform":1,"focused":true,"disabled":false}]"#;
        let mons = parse_monitors(raw);
        assert_eq!(
            map_cursor_to_lwe(540.0, 0.0, &mons),
            Some(DVec2 {
                x: 540.0,
                y: 1920.0
            })
        );
    }
}
