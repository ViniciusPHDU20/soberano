//! Native Wayland output capture via `zwlr-screencopy-manager-v1` (zero external `grim`/`slurp`).
//! Handles ARGB8888, XRGB8888, ABGR8888, XBGR8888, 10-bit HDR formats, and `y_invert`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::{AsFd, FromRawFd};
use std::process::Command;

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

#[derive(Clone, Debug)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    /// Straight RGBA8 (`width * height * 4`).
    pub rgba: Vec<u8>,
    pub output_name: String,
    pub logical_width: f64,
    pub logical_height: f64,
}

impl CapturedFrame {
    pub fn pixel_rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let cx = x.min(self.width.saturating_sub(1));
        let cy = y.min(self.height.saturating_sub(1));
        let idx = ((cy * self.width + cx) * 4) as usize;
        if idx + 3 < self.rgba.len() {
            [
                self.rgba[idx],
                self.rgba[idx + 1],
                self.rgba[idx + 2],
                self.rgba[idx + 3],
            ]
        } else {
            [0, 0, 0, 255]
        }
    }

    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> CapturedFrame {
        let x0 = x.min(self.width.saturating_sub(1));
        let y0 = y.min(self.height.saturating_sub(1));
        let cw = w.max(1).min(self.width.saturating_sub(x0));
        let ch = h.max(1).min(self.height.saturating_sub(y0));
        let mut out = vec![0u8; (cw * ch * 4) as usize];
        for row in 0..ch {
            let src_off = (((y0 + row) * self.width + x0) * 4) as usize;
            let dst_off = ((row * cw) * 4) as usize;
            let len = (cw * 4) as usize;
            out[dst_off..dst_off + len].copy_from_slice(&self.rgba[src_off..src_off + len]);
        }
        CapturedFrame {
            width: cw,
            height: ch,
            rgba: out,
            output_name: self.output_name.clone(),
            logical_width: cw as f64,
            logical_height: ch as f64,
        }
    }

    /// Converts RGBA8 into Cairo `Format::ARgb32` (little-endian BGRA premultiplied) bytes.
    pub fn to_cairo_argb32(&self) -> Vec<u8> {
        rgba_to_cairo_argb32(&self.rgba)
    }
}

pub fn rgba_to_cairo_argb32(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u16;
        let r = ((px[0] as u16 * a) / 255) as u8;
        let g = ((px[1] as u16 * a) / 255) as u8;
        let b = ((px[2] as u16 * a) / 255) as u8;
        #[cfg(target_endian = "little")]
        {
            out.push(b);
            out.push(g);
            out.push(r);
            out.push(px[3]);
        }
        #[cfg(target_endian = "big")]
        {
            out.push(px[3]);
            out.push(r);
            out.push(g);
            out.push(b);
        }
    }
    out
}

/// Converts raw Wayland SHM buffer bytes into straight RGBA8.
pub fn decode_shm_to_rgba(
    raw: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    format: wl_shm::Format,
    y_invert: bool,
) -> Result<Vec<u8>, String> {
    let w = width as usize;
    let h = height as usize;
    let st = stride as usize;
    if w == 0 || h == 0 || st < w * 4 || raw.len() < st * h {
        return Err(format!(
            "Buffer SHM inválido ({w}x{h}, stride={st}, len={})",
            raw.len()
        ));
    }

    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let src_y = if y_invert { h - 1 - y } else { y };
        let src_row = &raw[src_y * st..src_y * st + w * 4];
        let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let s = &src_row[x * 4..x * 4 + 4];
            let d = &mut dst_row[x * 4..x * 4 + 4];
            match format {
                wl_shm::Format::Argb8888 => {
                    // Little-endian u32 0xAARRGGBB -> bytes [B, G, R, A]
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = s[3];
                }
                wl_shm::Format::Xrgb8888 => {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = 255;
                }
                wl_shm::Format::Abgr8888 => {
                    // Little-endian u32 0xAABBGGRR -> bytes [R, G, B, A]
                    d[0] = s[0];
                    d[1] = s[1];
                    d[2] = s[2];
                    d[3] = s[3];
                }
                wl_shm::Format::Xbgr8888 => {
                    d[0] = s[0];
                    d[1] = s[1];
                    d[2] = s[2];
                    d[3] = 255;
                }
                wl_shm::Format::Xrgb2101010 | wl_shm::Format::Argb2101010 => {
                    let px = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                    d[0] = (((px >> 20) & 0x3FF) >> 2) as u8;
                    d[1] = (((px >> 10) & 0x3FF) >> 2) as u8;
                    d[2] = ((px & 0x3FF) >> 2) as u8;
                    d[3] = 255;
                }
                wl_shm::Format::Xbgr2101010 | wl_shm::Format::Abgr2101010 => {
                    let px = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                    d[0] = ((px & 0x3FF) >> 2) as u8;
                    d[1] = (((px >> 10) & 0x3FF) >> 2) as u8;
                    d[2] = (((px >> 20) & 0x3FF) >> 2) as u8;
                    d[3] = 255;
                }
                other => {
                    return Err(format!("Formato SHM não suportado: {other:?}"));
                }
            }
        }
    }
    Ok(out)
}

#[derive(Default)]
struct CaptureState {
    outputs: Vec<(wl_output::WlOutput, u32)>,
    output_names: HashMap<u32, String>,
    format: Option<wl_shm::Format>,
    width: u32,
    height: u32,
    stride: u32,
    buffer_received: bool,
    buffer_done: bool,
    y_invert: bool,
    ready: bool,
    failed: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for CaptureState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for CaptureState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for CaptureState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for CaptureState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, u32> for CaptureState {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            state.output_names.insert(*id, name);
        }
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for CaptureState {
    fn event(
        _: &mut Self,
        _: &ZwlrScreencopyManagerV1,
        _: <ZwlrScreencopyManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_screencopy_frame_v1::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                if let WEnum::Value(fmt) = format {
                    // Prefer 8-bit formats when multiple buffers are advertised
                    let prefer = matches!(
                        fmt,
                        wl_shm::Format::Argb8888
                            | wl_shm::Format::Xrgb8888
                            | wl_shm::Format::Abgr8888
                            | wl_shm::Format::Xbgr8888
                    );
                    if !state.buffer_received || prefer {
                        state.format = Some(fmt);
                        state.width = width;
                        state.height = height;
                        state.stride = stride;
                        state.buffer_received = true;
                    }
                }
            }
            zwlr_screencopy_frame_v1::Event::BufferDone => {
                state.buffer_done = true;
            }
            zwlr_screencopy_frame_v1::Event::Flags { flags } => {
                if let WEnum::Value(f) = flags {
                    state.y_invert = f.contains(zwlr_screencopy_frame_v1::Flags::YInvert);
                }
            }
            zwlr_screencopy_frame_v1::Event::Ready { .. } => {
                state.ready = true;
            }
            zwlr_screencopy_frame_v1::Event::Failed => {
                state.failed = true;
            }
            _ => {}
        }
    }
}

fn focused_monitor_info() -> Option<(String, f64, f64)> {
    let out = Command::new("hyprctl").args(["monitors", "-j"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let arr = val.as_array()?;
    let mon = arr
        .iter()
        .find(|m| m.get("focused").and_then(|f| f.as_bool()).unwrap_or(false))
        .or_else(|| arr.first())?;
    let name = mon.get("name")?.as_str()?.to_string();
    let w = mon.get("width").and_then(|v| v.as_f64()).unwrap_or(1920.0);
    let h = mon.get("height").and_then(|v| v.as_f64()).unwrap_or(1080.0);
    let scale = mon.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.25);
    let transform = mon.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
    let (lw, lh) = if matches!(transform, 1 | 3 | 5 | 7) {
        (h / scale, w / scale)
    } else {
        (w / scale, h / scale)
    };
    Some((name, lw, lh))
}

fn create_memfd(size: usize) -> Result<File, String> {
    let name = std::ffi::CString::new("soberano-shot-shm").unwrap();
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err("Falha em memfd_create".to_string());
    }
    if unsafe { libc::ftruncate(fd, size as libc::off_t) } != 0 {
        unsafe { libc::close(fd) };
        return Err("Falha em ftruncate no memfd".to_string());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Captures the focused (or requested) Wayland output synchronously before overlay opens.
pub fn capture_output(preferred_name: Option<&str>) -> Result<CapturedFrame, String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("Sem conexão Wayland ativa: {e}"))?;
    let (globals, mut queue) =
        registry_queue_init::<CaptureState>(&conn).map_err(|e| format!("Registry Wayland: {e}"))?;
    let qh = queue.handle();

    let shm: wl_shm::WlShm = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("wl_shm indisponível: {e}"))?;
    let manager: ZwlrScreencopyManagerV1 = globals
        .bind(&qh, 1..=3, ())
        .map_err(|e| format!("zwlr_screencopy_manager_v1 indisponível: {e}"))?;
    let mgr_ver = manager.version();

    let mut state = CaptureState::default();
    globals.contents().with_list(|list| {
        for g in list {
            if g.interface == "wl_output" {
                let ver = g.version.min(4);
                let out: wl_output::WlOutput =
                    globals.registry().bind(g.name, ver, &qh, g.name);
                state.outputs.push((out, g.name));
            }
        }
    });

    if state.outputs.is_empty() {
        return Err("Nenhum monitor Wayland (wl_output) detectado.".to_string());
    }

    // Roundtrip to receive wl_output names
    queue
        .roundtrip(&mut state)
        .map_err(|e| format!("Roundtrip wl_output: {e}"))?;

    let focused = focused_monitor_info();
    let want_name = preferred_name
        .map(|s| s.to_string())
        .or_else(|| focused.as_ref().map(|f| f.0.clone()));

    let (target_output, target_id) = want_name
        .as_deref()
        .and_then(|want| {
            state.outputs.iter().find(|(_, id)| {
                state
                    .output_names
                    .get(id)
                    .is_some_and(|n| n.eq_ignore_ascii_case(want))
            })
        })
        .or_else(|| state.outputs.first())
        .cloned()
        .ok_or_else(|| "Falha ao selecionar monitor alvo.".to_string())?;

    let resolved_name = state
        .output_names
        .get(&target_id)
        .cloned()
        .or(want_name)
        .unwrap_or_else(|| "output-0".to_string());

    let frame = manager.capture_output(0, &target_output, &qh, ());

    // Wait for buffer descriptor (v3 sends BufferDone after listing formats; v1/v2 sends Buffer)
    for _ in 0..16 {
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Screencopy roundtrip: {e}"))?;
        if state.failed {
            return Err("Compositor recusou captura de tela (failed).".to_string());
        }
        if mgr_ver >= 3 {
            if state.buffer_done && state.buffer_received {
                break;
            }
        } else if state.buffer_received {
            break;
        }
    }

    let format = state
        .format
        .ok_or_else(|| "Nenhum formato SHM anunciado pelo compositor.".to_string())?;
    let size = (state.stride as usize)
        .checked_mul(state.height as usize)
        .filter(|&n| n > 0 && n <= 256 * 1024 * 1024)
        .ok_or_else(|| "Dimensão de frame SHM inválida.".to_string())?;

    let mut file = create_memfd(size)?;
    let pool = shm.create_pool(file.as_fd(), size as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        state.width as i32,
        state.height as i32,
        state.stride as i32,
        format,
        &qh,
        (),
    );

    frame.copy(&buffer);
    while !state.ready && !state.failed {
        queue
            .blocking_dispatch(&mut state)
            .map_err(|e| format!("Screencopy dispatch: {e}"))?;
    }

    frame.destroy();
    buffer.destroy();
    pool.destroy();

    if state.failed {
        return Err("Falha ao copiar frame do monitor.".to_string());
    }

    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("Seek memfd: {e}"))?;
    let mut raw = vec![0u8; size];
    file.read_exact(&mut raw)
        .map_err(|e| format!("Leitura memfd: {e}"))?;

    let rgba = decode_shm_to_rgba(
        &raw,
        state.width,
        state.height,
        state.stride,
        format,
        state.y_invert,
    )?;

    let (lw, lh) = focused
        .filter(|f| f.0.eq_ignore_ascii_case(&resolved_name))
        .map(|f| (f.1, f.2))
        .unwrap_or((state.width as f64, state.height as f64));

    Ok(CapturedFrame {
        width: state.width,
        height: state.height,
        rgba,
        output_name: resolved_name,
        logical_width: lw,
        logical_height: lh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_xrgb_and_y_invert_and_crops() {
        // 2x2 image in XRGB8888 (little-endian bytes [B, G, R, X])
        // row 0: red (255,0,0), green (0,255,0)
        // row 1: blue (0,0,255), white (255,255,255)
        let raw: Vec<u8> = vec![
            0, 0, 255, 0, 0, 255, 0, 0, // row 0
            255, 0, 0, 0, 255, 255, 255, 0, // row 1
        ];
        let rgba = decode_shm_to_rgba(&raw, 2, 2, 8, wl_shm::Format::Xrgb8888, false).unwrap();
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[0, 255, 0, 255]);
        assert_eq!(&rgba[8..12], &[0, 0, 255, 255]);

        let flipped = decode_shm_to_rgba(&raw, 2, 2, 8, wl_shm::Format::Xrgb8888, true).unwrap();
        assert_eq!(&flipped[0..4], &[0, 0, 255, 255]);

        let frame = CapturedFrame {
            width: 2,
            height: 2,
            rgba,
            output_name: "eDP-1".into(),
            logical_width: 2.0,
            logical_height: 2.0,
        };
        let cropped = frame.crop(1, 0, 1, 2);
        assert_eq!(cropped.width, 1);
        assert_eq!(cropped.height, 2);
        assert_eq!(cropped.pixel_rgba(0, 0), [0, 255, 0, 255]);
        assert_eq!(cropped.pixel_rgba(0, 1), [255, 255, 255, 255]);
    }
}
