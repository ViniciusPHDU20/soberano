//! Soberano Shell (`soberano-bar-rs`) — native Wayland layer-shell bar, notification daemon,
//! systray (SNI + DBusMenu), floating popups, tooltips, and OSD in pure Rust + wl_shm + Cairo.
//!
//! Architecture invariants:
//! - Zero GTK4, zero EGL/Vulkan/GL linkage (`0 GPU FDs`, ~4–8 MB PSS).
//! - Direct compatibility with `~/.config/wayle/config.toml` + Matugen palette + all 48 themes
//!   and 26 bar presets, with <5 ms live `inotify` reload (zero process restart).

mod backends;
mod config;
mod dbus;
mod icons;
mod render;
mod state;

use backends::{
    adjust_volume, hypr_switch_workspace_id, hypr_switch_workspace_rel, send_control_command,
    set_brightness_percent, set_volume_percent, spawn_cava_worker, spawn_config_watcher,
    spawn_control_socket, spawn_custom_workers, spawn_hyprland_watcher, spawn_shell_detached,
    spawn_system_poller, spawn_weather_poller, toggle_bluetooth, toggle_mute, toggle_night_mode,
    toggle_wifi,
};
use cairo::{Context, Format, ImageSurface};
use chrono::{Datelike, Local};
use config::{load_live_config, BarConfig, BarLocation};
use dbus::{spawn_dbus_runtime, DbusCmd, DbusHandle};
use icons::IconCache;
use render::{render_bar, render_osd, render_popup, render_toasts, render_tooltip, HitRegion, HitTarget};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::ping::{make_ping, Ping};
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::globals::GlobalData;
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape as CursorShape, WpCursorShapeDeviceV1,
};
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{
    PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::registry_handlers;
use state::{ActivePopup, ShellState};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{delegate_noop, Connection, Proxy, QueueHandle};

struct BarWindow {
    output: wl_output::WlOutput,
    output_name: String,
    layer: LayerSurface,
    width: u32,
    height: u32,
    configured: bool,
    hits: Vec<HitRegion>,
}

struct OverlaySurface {
    layer: LayerSurface,
    width: u32,
    height: u32,
    anchor_x: i32,
    configured: bool,
    hits: Vec<HitRegion>,
}

/// Full-monitor invisible click-catcher placed strictly below `popup_win` on `Layer::Overlay`.
/// Uses `wp_viewporter` to stretch a 4-byte `1x1` transparent `wl_shm` buffer over the whole
/// monitor so clicking anywhere outside any popup dismisses it immediately with 0 RAM overhead.
struct BackdropSurface {
    viewport: Option<WpViewport>,
    layer: LayerSurface,
    width: u32,
    height: u32,
    configured: bool,
}

impl Drop for BackdropSurface {
    fn drop(&mut self) {
        if let Some(vp) = self.viewport.take() {
            vp.destroy();
        }
    }
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor_state: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    qh: QueueHandle<Self>,
    cursor_shape_mgr: Option<WpCursorShapeManagerV1>,
    cursor_shape_dev: Option<WpCursorShapeDeviceV1>,
    viewporter: Option<WpViewporter>,
    last_enter_serial: u32,
    pointer_is_hand: bool,

    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,

    bars: Vec<BarWindow>,
    osd_win: Option<OverlaySurface>,
    toast_win: Option<OverlaySurface>,
    backdrop_win: Option<BackdropSurface>,
    popup_win: Option<OverlaySurface>,
    tooltip_win: Option<OverlaySurface>,

    state: Arc<Mutex<ShellState>>,
    icons: IconCache,
    dbus_tx: DbusHandle,
    ping: Ping,

    last_drawn_rev: u64,
    last_scroll_at: Instant,
    applied_location: BarLocation,
    applied_thickness: u32,
    applied_inset_edge: i32,
    applied_inset_ends: i32,
    applied_exclusive: bool,
}

fn configure_bar_layer(layer: &LayerSurface, cfg: &BarConfig) {
    let thick = cfg.bar_thickness();
    let ie = cfg.inset_edge_px;
    let ends = cfg.inset_ends_px;
    match cfg.location {
        BarLocation::Top => {
            layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
            layer.set_size(0, thick);
            layer.set_margin(ie, ends, 0, ends);
        }
        BarLocation::Bottom => {
            layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_size(0, thick);
            layer.set_margin(0, ends, ie, ends);
        }
        BarLocation::Left => {
            layer.set_anchor(Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM);
            layer.set_size(thick, 0);
            layer.set_margin(ends, 0, ends, ie);
        }
        BarLocation::Right => {
            layer.set_anchor(Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM);
            layer.set_size(thick, 0);
            layer.set_margin(ends, ie, ends, 0);
        }
    }
    if cfg.exclusive {
        layer.set_exclusive_zone(thick as i32 + ie);
    } else {
        layer.set_exclusive_zone(0);
    }
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
}

fn draw_to_shm<F>(
    pool: &mut SlotPool,
    surface: &wl_surface::WlSurface,
    width: u32,
    height: u32,
    draw_fn: F,
) where
    F: FnOnce(&Context),
{
    if width == 0 || height == 0 {
        return;
    }
    let stride = (width as i32) * 4;
    let Ok((buffer, canvas)) = pool.create_buffer(
        width as i32,
        height as i32,
        stride,
        wl_shm::Format::Argb8888,
    ) else {
        return;
    };
    {
        // Safety: `canvas` is a live mutable slice of size >= stride * height and the
        // ImageSurface is dropped strictly before `canvas` borrow ends.
        let surf_res = unsafe {
            ImageSurface::create_for_data_unsafe(
                canvas.as_mut_ptr(),
                Format::ARgb32,
                width as i32,
                height as i32,
                stride,
            )
        };
        if let Ok(img) = surf_res {
            if let Ok(cr) = Context::new(&img) {
                draw_fn(&cr);
            }
            img.flush();
        }
    }
    surface.damage_buffer(0, 0, width as i32, height as i32);
    let _ = buffer.attach_to(surface);
    surface.commit();
}

impl App {
    /// Reclaims oversized `wl_shm` `SlotPool` memfd mappings and glibc heap pages.
    /// `SlotPool` grows monotonically (doubling on contention) and never shrinks on its own;
    /// replacing it when >2 MiB immediately unmaps the old memfd while Wayland preserves
    /// any in-flight buffers until released.
    fn maybe_shrink_pool(&mut self) {
        const MAX_POOL_BYTES: usize = 2 * 1024 * 1024;
        if self.pool.len() > MAX_POOL_BYTES {
            if let Ok(fresh) = SlotPool::new(1920 * 64 * 4, &self.shm) {
                self.pool = fresh;
            }
            #[cfg(target_env = "gnu")]
            unsafe {
                libc::malloc_trim(0);
            }
        }
    }

    fn create_bar_for_output(&mut self, output: wl_output::WlOutput) {
        let out_name = self
            .output_state
            .info(&output)
            .and_then(|i| i.name)
            .unwrap_or_else(|| "default".to_string());

        if self.bars.iter().any(|b| b.output.id() == output.id()) {
            return;
        }
        let cfg = self
            .state
            .lock()
            .map(|s| s.config.clone())
            .unwrap_or_default();
        if cfg.layout_for_monitor(&out_name).is_none() {
            return;
        }

        let wl_surf = self.compositor_state.create_surface(&self.qh);
        let ns = format!("soberano-bar-{out_name}");
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl_surf,
            Layer::Top,
            Some(ns),
            Some(&output),
        );
        configure_bar_layer(&layer, &cfg);
        layer.commit();

        let thick = cfg.bar_thickness();
        self.bars.push(BarWindow {
            output,
            output_name: out_name,
            layer,
            width: if cfg.location.is_vertical() { thick } else { 0 },
            height: if cfg.location.is_vertical() { 0 } else { thick },
            configured: false,
            hits: Vec::new(),
        });
    }

    fn apply_config_geometry_if_needed(&mut self) {
        let (dirty, cfg) = {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            let d = st.config_dirty;
            st.config_dirty = false;
            (d, st.config.clone())
        };
        if !dirty {
            return;
        }
        self.icons.clear();
        self.maybe_shrink_pool();

        let thick = cfg.bar_thickness();
        let geom_changed = cfg.location != self.applied_location
            || thick != self.applied_thickness
            || cfg.inset_edge_px != self.applied_inset_edge
            || cfg.inset_ends_px != self.applied_inset_ends
            || cfg.exclusive != self.applied_exclusive;

        if geom_changed {
            self.applied_location = cfg.location;
            self.applied_thickness = thick;
            self.applied_inset_edge = cfg.inset_edge_px;
            self.applied_inset_ends = cfg.inset_ends_px;
            self.applied_exclusive = cfg.exclusive;

            // Re-anchor existing bar layer surfaces atomically (no process restart!)
            for bar in &mut self.bars {
                configure_bar_layer(&bar.layer, &cfg);
                bar.configured = false;
                bar.layer.commit();
            }
        }
    }

    fn sync_overlays_and_redraw(&mut self) {
        self.apply_config_geometry_if_needed();

        let (rev, has_osd, toasts, popup, tooltip, cfg) = {
            let Ok(st) = self.state.lock() else {
                return;
            };
            (
                st.revision,
                st.osd.is_some(),
                st.active_toasts(),
                st.popup.clone(),
                st.hover_tooltip.clone(),
                st.config.clone(),
            )
        };

        // 1. Manage OSD overlay lifecycle
        if has_osd && cfg.osd.enabled {
            if self.osd_win.is_none() {
                let wl_surf = self.compositor_state.create_surface(&self.qh);
                let layer = self.layer_shell.create_layer_surface(
                    &self.qh,
                    wl_surf,
                    Layer::Overlay,
                    Some("soberano-osd"),
                    None,
                );
                let anchor = if cfg.osd.position == "top" {
                    Anchor::TOP
                } else {
                    Anchor::BOTTOM
                };
                layer.set_anchor(anchor);
                layer.set_size(270, 44);
                let m = cfg.osd.margin as i32;
                if cfg.osd.position == "top" {
                    layer.set_margin(m, 0, 0, 0);
                } else {
                    layer.set_margin(0, 0, m, 0);
                }
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                layer.commit();
                self.osd_win = Some(OverlaySurface {
                    layer,
                    width: 270,
                    height: 44,
                    anchor_x: 0,
                    configured: false,
                    hits: Vec::new(),
                });
            }
        } else if self.osd_win.is_some() {
            self.osd_win = None;
            self.maybe_shrink_pool();
        }

        // 2. Manage Toast notifications overlay lifecycle
        if !toasts.is_empty() {
            let needed_h: u32 = toasts
                .iter()
                .map(|t| if t.body.is_empty() { 72u32 } else { 96u32 })
                .sum::<u32>()
                .clamp(76, 420);
            let recreate = match &self.toast_win {
                None => true,
                Some(tw) => tw.height != needed_h,
            };
            if recreate {
                let wl_surf = self.compositor_state.create_surface(&self.qh);
                let layer = self.layer_shell.create_layer_surface(
                    &self.qh,
                    wl_surf,
                    Layer::Overlay,
                    Some("soberano-notify"),
                    None,
                );
                let pos = cfg.notif.popup_position.as_str();
                let anchor = match pos {
                    "bottom-right" => Anchor::BOTTOM | Anchor::RIGHT,
                    "top-left" => Anchor::TOP | Anchor::LEFT,
                    "bottom-left" => Anchor::BOTTOM | Anchor::LEFT,
                    _ => Anchor::TOP | Anchor::RIGHT,
                };
                let bar_offset = cfg.bar_thickness() as i32 + cfg.inset_edge_px + 10;
                layer.set_anchor(anchor);
                layer.set_size(360, needed_h);
                if pos.starts_with("bottom") {
                    layer.set_margin(0, 14, bar_offset, 14);
                } else {
                    layer.set_margin(bar_offset, 14, 0, 14);
                }
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                layer.commit();
                self.toast_win = Some(OverlaySurface {
                    layer,
                    width: 360,
                    height: needed_h,
                    anchor_x: 0,
                    configured: false,
                    hits: Vec::new(),
                });
            }
        } else if self.toast_win.is_some() {
            self.toast_win = None;
            self.maybe_shrink_pool();
        }

        // 3. Manage Interactive Popup + 4-byte Click-Outside Backdrop lifecycle
        if popup != ActivePopup::None {
            let (pw, ph) = match &popup {
                ActivePopup::Calendar { .. } => (304u32, 306u32),
                ActivePopup::Notifications => (368u32, 396u32),
                ActivePopup::Media => (316u32, 152u32),
                ActivePopup::Network => (316u32, 182u32),
                ActivePopup::ControlCenter => (400u32, 456u32),
                ActivePopup::TrayMenu { submenu_id, .. } => {
                    let h_calc = self
                        .state
                        .lock()
                        .map(|s| {
                            let (list, extra_hdr): (&[state::TrayMenuEntry], u32) =
                                if let Some(sid) = submenu_id {
                                    let sub = s
                                        .tray_menu_entries
                                        .iter()
                                        .find(|e| e.id == *sid)
                                        .map(|e| e.children.as_slice())
                                        .unwrap_or(&s.tray_menu_entries);
                                    (sub, 36u32)
                                } else {
                                    (&s.tray_menu_entries, 0u32)
                                };
                            if list.is_empty() {
                                (48 + extra_hdr).clamp(48, 460)
                            } else {
                                let sum: u32 = list
                                    .iter()
                                    .take(18)
                                    .map(|e| if e.separator { 10u32 } else { 28u32 })
                                    .sum();
                                (sum + 18 + extra_hdr).clamp(48, 460)
                            }
                        })
                        .unwrap_or(56);
                    (268u32, h_calc)
                }
                ActivePopup::None => (0, 0),
            };
            let (anchor_x, popup_mon) = self
                .state
                .lock()
                .map(|s| (s.popup_anchor_x, s.popup_monitor.clone()))
                .unwrap_or((0, String::new()));
            let recreate = match &self.popup_win {
                None => true,
                Some(p) => p.width != pw || p.height != ph || p.anchor_x != anchor_x,
            };
            if recreate {
                // Drop old popup & backdrop first so creation order STRICTLY guarantees
                // `popup_win` is always stacked ABOVE `backdrop_win` on `Layer::Overlay`.
                self.popup_win = None;
                self.backdrop_win = None;

                let target_output = self
                    .bars
                    .iter()
                    .find(|b| !popup_mon.is_empty() && b.output_name == popup_mon)
                    .or_else(|| self.bars.first())
                    .map(|b| b.output.clone());

                // 3a. Full-monitor transparent click-outside catcher (created FIRST -> beneath popup)
                let bg_surf = self.compositor_state.create_surface(&self.qh);
                let bg_layer = self.layer_shell.create_layer_surface(
                    &self.qh,
                    bg_surf,
                    Layer::Overlay,
                    Some("soberano-popup-backdrop"),
                    target_output.as_ref(),
                );
                bg_layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
                bg_layer.set_size(0, 0);
                bg_layer.set_exclusive_zone(-1);
                bg_layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                let bg_vp = self
                    .viewporter
                    .as_ref()
                    .map(|vp| vp.get_viewport(bg_layer.wl_surface(), &self.qh, ()));
                bg_layer.commit();
                self.backdrop_win = Some(BackdropSurface {
                    viewport: bg_vp,
                    layer: bg_layer,
                    width: 0,
                    height: 0,
                    configured: false,
                });

                // 3b. Interactive Popup surface (created SECOND -> strictly above backdrop)
                let wl_surf = self.compositor_state.create_surface(&self.qh);
                let layer = self.layer_shell.create_layer_surface(
                    &self.qh,
                    wl_surf,
                    Layer::Overlay,
                    Some("soberano-popup"),
                    target_output.as_ref(),
                );
                let bar_offset = cfg.bar_thickness() as i32 + cfg.inset_edge_px + 8;
                let mon_w = self
                    .bars
                    .iter()
                    .find(|b| !popup_mon.is_empty() && b.output_name == popup_mon)
                    .or_else(|| self.bars.first())
                    .map(|b| b.width as i32)
                    .unwrap_or(1920);
                let left_margin = if anchor_x > 0 && mon_w > pw as i32 + 24 {
                    (anchor_x - (pw as i32 / 2)).clamp(12, mon_w - pw as i32 - 12)
                } else {
                    (mon_w - pw as i32 - 14).max(12)
                };
                layer.set_size(pw, ph);
                match cfg.location {
                    BarLocation::Bottom => {
                        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
                        layer.set_margin(0, 0, bar_offset, left_margin);
                    }
                    BarLocation::Left => {
                        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                        layer.set_margin(14, 0, 14, bar_offset);
                    }
                    BarLocation::Right => {
                        layer.set_anchor(Anchor::TOP | Anchor::RIGHT);
                        layer.set_margin(14, bar_offset, 14, 0);
                    }
                    BarLocation::Top => {
                        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                        layer.set_margin(bar_offset, 0, 0, left_margin);
                    }
                }
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                layer.commit();
                self.popup_win = Some(OverlaySurface {
                    layer,
                    width: pw,
                    height: ph,
                    anchor_x,
                    configured: false,
                    hits: Vec::new(),
                });
            }
        } else if self.popup_win.is_some() || self.backdrop_win.is_some() {
            self.popup_win = None;
            self.backdrop_win = None;
            self.maybe_shrink_pool();
        }

        // 4. Manage Hover Tooltip overlay (only when no popup is open)
        if popup == ActivePopup::None {
            if let Some((ref ttxt, tx, _)) = tooltip {
                if !ttxt.trim().is_empty() && self.tooltip_win.is_none() {
                    let wl_surf = self.compositor_state.create_surface(&self.qh);
                    let layer = self.layer_shell.create_layer_surface(
                        &self.qh,
                        wl_surf,
                        Layer::Overlay,
                        Some("soberano-tooltip"),
                        None,
                    );
                    let bar_offset = cfg.bar_thickness() as i32 + cfg.inset_edge_px + 6;
                    let mon_w = self.bars.first().map(|b| b.width as i32).unwrap_or(1920);
                    let est_w = ((ttxt.chars().count() as i32) * 8 + 28).clamp(80, 440) as u32;
                    let left_m = (tx - (est_w as i32 / 2)).clamp(8, (mon_w - est_w as i32 - 8).max(8));
                    match cfg.location {
                        BarLocation::Bottom => {
                            layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
                            layer.set_margin(0, 0, bar_offset, left_m);
                        }
                        BarLocation::Left => {
                            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                            layer.set_margin(left_m, 0, 0, bar_offset);
                        }
                        BarLocation::Right => {
                            layer.set_anchor(Anchor::TOP | Anchor::RIGHT);
                            layer.set_margin(left_m, bar_offset, 0, 0);
                        }
                        BarLocation::Top => {
                            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                            layer.set_margin(bar_offset, 0, 0, left_m);
                        }
                    }
                    layer.set_size(est_w, 32);
                    layer.set_exclusive_zone(-1);
                    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                    layer.commit();
                    self.tooltip_win = Some(OverlaySurface {
                        layer,
                        width: est_w,
                        height: 32,
                        anchor_x: 0,
                        configured: false,
                        hits: Vec::new(),
                    });
                }
            } else if self.tooltip_win.is_some() {
                self.tooltip_win = None;
            }
        } else if self.tooltip_win.is_some() {
            self.tooltip_win = None;
        }

        if rev == self.last_drawn_rev {
            return;
        }
        self.last_drawn_rev = rev;
        self.redraw_all_configured();
    }

    fn redraw_all_configured(&mut self) {
        let Ok(st) = self.state.lock() else { return };

        for bar in &mut self.bars {
            if !bar.configured || bar.width == 0 || bar.height == 0 {
                continue;
            }
            let out_name = bar.output_name.clone();
            let w = bar.width;
            let h = bar.height;
            let mut new_hits = Vec::new();
            draw_to_shm(&mut self.pool, bar.layer.wl_surface(), w, h, |cr| {
                new_hits = render_bar(cr, &st, &mut self.icons, &out_name, w, h);
            });
            bar.hits = new_hits;
        }

        if let (Some(osd_win), Some(ref osd)) = (&mut self.osd_win, &st.osd) {
            if osd_win.configured {
                let w = osd_win.width;
                let h = osd_win.height;
                draw_to_shm(&mut self.pool, osd_win.layer.wl_surface(), w, h, |cr| {
                    render_osd(cr, &st.config.palette, &st.config.font_family, osd, w, h);
                });
            }
        }

        let toasts = st.active_toasts();
        if let Some(tw) = &mut self.toast_win {
            if tw.configured && !toasts.is_empty() {
                let w = tw.width;
                let h = tw.height;
                let mut thits = Vec::new();
                draw_to_shm(&mut self.pool, tw.layer.wl_surface(), w, h, |cr| {
                    thits = render_toasts(
                        cr,
                        &st.config.palette,
                        &st.config.font_family,
                        &toasts,
                        w,
                        h,
                    );
                });
                tw.hits = thits;
            }
        }

        if let Some(pw) = &mut self.popup_win {
            if pw.configured && st.popup != ActivePopup::None {
                let w = pw.width;
                let h = pw.height;
                let mut phits = Vec::new();
                draw_to_shm(&mut self.pool, pw.layer.wl_surface(), w, h, |cr| {
                    phits = render_popup(cr, &st, w, h);
                });
                pw.hits = phits;
            }
        }

        if let (Some(ttw), Some((ref ttxt, _, _))) = (&mut self.tooltip_win, &st.hover_tooltip) {
            if ttw.configured && !ttxt.is_empty() {
                let w = ttw.width;
                let h = ttw.height;
                draw_to_shm(&mut self.pool, ttw.layer.wl_surface(), w, h, |cr| {
                    let _ = render_tooltip(cr, &st.config.palette, &st.config.font_family, ttxt);
                });
            }
        }
        drop(st);
        self.maybe_shrink_pool();
    }

    fn commit_backdrop(&mut self) {
        let Some(bg) = &self.backdrop_win else { return };
        if !bg.configured || bg.width == 0 || bg.height == 0 {
            return;
        }
        let surf = bg.layer.wl_surface();
        if let Some(ref vp) = bg.viewport {
            // 4-byte 1x1 transparent buffer scaled across the full monitor via wp_viewporter
            if let Ok((buffer, canvas)) =
                self.pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888)
            {
                canvas[..4].fill(0);
                vp.set_destination(bg.width as i32, bg.height as i32);
                surf.damage_buffer(0, 0, 1, 1);
                let _ = buffer.attach_to(surf);
                surf.commit();
            }
        } else {
            let w = bg.width;
            let h = bg.height;
            let stride = (w as i32) * 4;
            if let Ok((buffer, canvas)) =
                self.pool.create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888)
            {
                canvas.fill(0);
                surf.damage_buffer(0, 0, w as i32, h as i32);
                let _ = buffer.attach_to(surf);
                surf.commit();
            }
        }
    }

    fn redraw_surface_by_id(&mut self, sid: &ObjectId) {
        if self
            .backdrop_win
            .as_ref()
            .is_some_and(|bg| bg.layer.wl_surface().id() == *sid)
        {
            self.commit_backdrop();
            return;
        }

        let Ok(st) = self.state.lock() else { return };

        for bar in &mut self.bars {
            if bar.layer.wl_surface().id() == *sid && bar.configured && bar.width > 0 && bar.height > 0 {
                let out_name = bar.output_name.clone();
                let w = bar.width;
                let h = bar.height;
                let mut new_hits = Vec::new();
                draw_to_shm(&mut self.pool, bar.layer.wl_surface(), w, h, |cr| {
                    new_hits = render_bar(cr, &st, &mut self.icons, &out_name, w, h);
                });
                bar.hits = new_hits;
                drop(st);
                self.maybe_shrink_pool();
                return;
            }
        }

        if let (Some(osd_win), Some(ref osd)) = (&mut self.osd_win, &st.osd) {
            if osd_win.layer.wl_surface().id() == *sid && osd_win.configured {
                let w = osd_win.width;
                let h = osd_win.height;
                draw_to_shm(&mut self.pool, osd_win.layer.wl_surface(), w, h, |cr| {
                    render_osd(cr, &st.config.palette, &st.config.font_family, osd, w, h);
                });
                drop(st);
                self.maybe_shrink_pool();
                return;
            }
        }

        if let Some(tw) = &mut self.toast_win {
            if tw.layer.wl_surface().id() == *sid && tw.configured {
                let toasts = st.active_toasts();
                if !toasts.is_empty() {
                    let w = tw.width;
                    let h = tw.height;
                    let mut thits = Vec::new();
                    draw_to_shm(&mut self.pool, tw.layer.wl_surface(), w, h, |cr| {
                        thits = render_toasts(
                            cr,
                            &st.config.palette,
                            &st.config.font_family,
                            &toasts,
                            w,
                            h,
                        );
                    });
                    tw.hits = thits;
                }
                drop(st);
                self.maybe_shrink_pool();
                return;
            }
        }

        if let Some(pw) = &mut self.popup_win {
            if pw.layer.wl_surface().id() == *sid && pw.configured && st.popup != ActivePopup::None {
                let w = pw.width;
                let h = pw.height;
                let mut phits = Vec::new();
                draw_to_shm(&mut self.pool, pw.layer.wl_surface(), w, h, |cr| {
                    phits = render_popup(cr, &st, w, h);
                });
                pw.hits = phits;
                drop(st);
                self.maybe_shrink_pool();
                return;
            }
        }

        if let (Some(ttw), Some((ref ttxt, _, _))) = (&mut self.tooltip_win, &st.hover_tooltip) {
            if ttw.layer.wl_surface().id() == *sid && ttw.configured && !ttxt.is_empty() {
                let w = ttw.width;
                let h = ttw.height;
                draw_to_shm(&mut self.pool, ttw.layer.wl_surface(), w, h, |cr| {
                    let _ = render_tooltip(cr, &st.config.palette, &st.config.font_family, ttxt);
                });
                drop(st);
                self.maybe_shrink_pool();
            }
        }
    }

    fn handle_module_click(&mut self, id: &str, button: u32, click_x: i32, mon: &str) {
        let cfg = match self.state.lock() {
            Ok(s) => s.config.clone(),
            Err(_) => return,
        };

        // Custom modules obey TOML click commands
        if let Some(cm) = cfg.custom_modules.get(id) {
            let cmd = match button {
                BTN_RIGHT => &cm.right_click,
                BTN_MIDDLE => &cm.middle_click,
                _ => &cm.left_click,
            };
            spawn_shell_detached(cmd);
            return;
        }

        // Configured explicit module clicks take priority
        if let Some(mv) = cfg.modules.get(id) {
            let cmd = match button {
                BTN_RIGHT => &mv.right_click,
                BTN_MIDDLE => &mv.middle_click,
                _ => &mv.left_click,
            };
            if !cmd.is_empty() {
                spawn_shell_detached(cmd);
                return;
            }
        }

        match id {
            "dashboard" => {
                let cmd = match button {
                    BTN_RIGHT => &cfg.dashboard_right,
                    BTN_MIDDLE => &cfg.dashboard_middle,
                    _ => &cfg.dashboard_left,
                };
                spawn_shell_detached(cmd);
            }
            "clock" => {
                if let Ok(mut st) = self.state.lock() {
                    let now = Local::now();
                    st.popup = if matches!(st.popup, ActivePopup::Calendar { .. }) {
                        ActivePopup::None
                    } else {
                        st.popup_anchor_x = click_x;
                        st.popup_monitor = mon.to_string();
                        ActivePopup::Calendar {
                            year: now.year(),
                            month: now.month(),
                        }
                    };
                    st.bump();
                }
                self.ping.ping();
            }
            "notifications" => {
                if button == BTN_MIDDLE {
                    if let Ok(mut st) = self.state.lock() {
                        st.dnd = !st.dnd;
                        st.bump();
                    }
                    self.ping.ping();
                } else {
                    if let Ok(mut st) = self.state.lock() {
                        if st.popup == ActivePopup::Notifications {
                            st.popup = ActivePopup::None;
                        } else {
                            for n in &mut st.notifications {
                                n.read = true;
                                n.toast_visible = false;
                            }
                            st.popup_anchor_x = click_x;
                            st.popup_monitor = mon.to_string();
                            st.popup = ActivePopup::Notifications;
                        }
                        st.bump();
                    }
                    self.ping.ping();
                }
            }
            "volume" => match button {
                BTN_MIDDLE => toggle_mute(&self.state, &self.ping, false),
                _ => spawn_shell_detached("$HOME/.local/bin/soberano-audio"),
            },
            "microphone" => match button {
                BTN_LEFT | BTN_MIDDLE => toggle_mute(&self.state, &self.ping, true),
                _ => spawn_shell_detached("$HOME/.local/bin/soberano-audio"),
            },
            "media" => match button {
                BTN_RIGHT => {
                    if let Ok(mut st) = self.state.lock() {
                        st.popup = if st.popup == ActivePopup::Media {
                            ActivePopup::None
                        } else {
                            st.popup_anchor_x = click_x;
                            st.popup_monitor = mon.to_string();
                            ActivePopup::Media
                        };
                        st.bump();
                    }
                    self.ping.ping();
                }
                _ => {
                    self.dbus_tx.send(DbusCmd::MediaPlayPause);
                }
            },
            "network" | "netstat" => {
                if button == BTN_RIGHT {
                    spawn_shell_detached("kitty --class float_monitor -e nmtui");
                } else {
                    if let Ok(mut st) = self.state.lock() {
                        st.popup = if st.popup == ActivePopup::Network {
                            ActivePopup::None
                        } else {
                            st.popup_anchor_x = click_x;
                            st.popup_monitor = mon.to_string();
                            ActivePopup::Network
                        };
                        st.bump();
                    }
                    self.ping.ping();
                }
            }
            "cpu" | "ram" | "storage" => {
                if button == BTN_RIGHT {
                    spawn_shell_detached("kitty --class float_monitor -e btop");
                } else {
                    spawn_shell_detached("$HOME/dotfiles/scripts/soberano-hardware-menu-rs");
                }
            }
            "control-center" => {
                if let Ok(mut st) = self.state.lock() {
                    st.popup = if st.popup == ActivePopup::ControlCenter {
                        ActivePopup::None
                    } else {
                        st.popup_anchor_x = click_x;
                        st.popup_monitor = mon.to_string();
                        ActivePopup::ControlCenter
                    };
                    st.hover_popup_action = None;
                    st.bump();
                }
                self.ping.ping();
            }
            _ => {}
        }
    }

    fn handle_popup_action(&mut self, action: &str) {
        if let Some(id_s) = action.strip_prefix("toast-dismiss:") {
            if let Ok(id) = id_s.parse::<u32>() {
                if let Ok(mut st) = self.state.lock() {
                    for n in &mut st.notifications {
                        if n.id == id {
                            n.toast_visible = false;
                            n.read = true;
                        }
                    }
                    st.bump();
                }
                self.dbus_tx.send(DbusCmd::CloseNotification { id, reason: 2 });
                self.ping.ping();
            }
            return;
        }
        if let Some(id_s) = action.strip_prefix("notif-remove:") {
            if let Ok(id) = id_s.parse::<u32>() {
                if let Ok(mut st) = self.state.lock() {
                    st.notifications.retain(|n| n.id != id);
                    st.bump();
                }
                self.ping.ping();
            }
            return;
        }
        if let Some(sub_s) = action.strip_prefix("tray-submenu:") {
            if let Ok(sub_id) = sub_s.parse::<i32>() {
                if let Ok(mut st) = self.state.lock() {
                    if let ActivePopup::TrayMenu { item_key, x, .. } = st.popup.clone() {
                        st.popup = ActivePopup::TrayMenu {
                            item_key,
                            x,
                            submenu_id: Some(sub_id),
                        };
                        st.hover_popup_action = None;
                        st.bump();
                    }
                }
                self.ping.ping();
            }
            return;
        }
        if action == "tray-submenu-back" {
            if let Ok(mut st) = self.state.lock() {
                if let ActivePopup::TrayMenu { item_key, x, .. } = st.popup.clone() {
                    st.popup = ActivePopup::TrayMenu {
                        item_key,
                        x,
                        submenu_id: None,
                    };
                    st.hover_popup_action = None;
                    st.bump();
                }
            }
            self.ping.ping();
            return;
        }
        if let Some(mid_s) = action.strip_prefix("tray-menu:") {
            if let Ok(menu_id) = mid_s.parse::<i32>() {
                let key = self.state.lock().ok().and_then(|mut s| {
                    let k = match &s.popup {
                        ActivePopup::TrayMenu { item_key, .. } => Some(item_key.clone()),
                        _ => None,
                    };
                    s.popup = ActivePopup::None;
                    s.hover_popup_action = None;
                    s.bump();
                    k
                });
                if let Some(k) = key {
                    self.dbus_tx.send(DbusCmd::TrayMenuClick { key: k, menu_id });
                }
                self.ping.ping();
            }
            return;
        }

        match action {
            "cal-prev" | "cal-next" => {
                if let Ok(mut st) = self.state.lock() {
                    if let ActivePopup::Calendar { year, month } = st.popup {
                        let (ny, nm) = if action == "cal-prev" {
                            if month == 1 { (year - 1, 12) } else { (year, month - 1) }
                        } else if month == 12 {
                            (year + 1, 1)
                        } else {
                            (year, month + 1)
                        };
                        st.popup = ActivePopup::Calendar { year: ny, month: nm };
                        st.bump();
                    }
                }
                self.ping.ping();
            }
            "notif-dnd" => {
                if let Ok(mut st) = self.state.lock() {
                    st.dnd = !st.dnd;
                    st.bump();
                }
                self.ping.ping();
            }
            "notif-clear" => {
                if let Ok(mut st) = self.state.lock() {
                    st.notifications.clear();
                    st.bump();
                }
                self.ping.ping();
            }
            "media-prev" => {
                self.dbus_tx.send(DbusCmd::MediaPrev);
            }
            "media-toggle" => {
                self.dbus_tx.send(DbusCmd::MediaPlayPause);
            }
            "media-next" => {
                self.dbus_tx.send(DbusCmd::MediaNext);
            }
            "popup-close" => {
                if let Ok(mut st) = self.state.lock() {
                    st.popup = ActivePopup::None;
                    st.hover_popup_action = None;
                    st.bump();
                }
                self.ping.ping();
            }
            "net-open" => {
                if let Ok(mut st) = self.state.lock() {
                    st.popup = ActivePopup::None;
                    st.bump();
                }
                spawn_shell_detached("kitty --class float_monitor -e nmtui");
                self.ping.ping();
            }
            "cc-wifi" => toggle_wifi(&self.state, &self.ping),
            "cc-bluetooth" => toggle_bluetooth(&self.state, &self.ping),
            "cc-night" => toggle_night_mode(&self.state, &self.ping),
            "cc-focus" => {
                if let Ok(mut st) = self.state.lock() {
                    st.dnd = !st.dnd;
                    st.bump();
                }
                self.ping.ping();
            }
            "cc-lock" | "cc-logout" | "cc-reboot" | "cc-poweroff" => {
                let cmd = match action {
                    "cc-lock" => cfg_dashboard_session_cmd(&self.state, "lock"),
                    "cc-logout" => cfg_dashboard_session_cmd(&self.state, "logout"),
                    "cc-reboot" => cfg_dashboard_session_cmd(&self.state, "reboot"),
                    _ => cfg_dashboard_session_cmd(&self.state, "poweroff"),
                };
                if !cmd.is_empty() {
                    spawn_shell_detached(&cmd);
                }
                if let Ok(mut st) = self.state.lock() {
                    st.popup = ActivePopup::None;
                    st.hover_popup_action = None;
                    st.bump();
                }
                self.ping.ping();
            }
            _ => {
                if let Some(pct_s) = action.strip_prefix("cc-vol-set:") {
                    if let Ok(pct) = pct_s.parse::<u32>() {
                        set_volume_percent(&self.state, &self.ping, pct);
                        return;
                    }
                }
                if let Some(pct_s) = action.strip_prefix("cc-bri-set:") {
                    if let Ok(pct) = pct_s.parse::<u32>() {
                        set_brightness_percent(&self.state, &self.ping, pct);
                        return;
                    }
                }
            }
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.create_bar_for_output(output);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.create_bar_for_output(output);
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.bars.retain(|b| b.output.id() != output.id());
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let sid = layer.wl_surface().id();
        self.bars.retain(|b| b.layer.wl_surface().id() != sid);
        if self.osd_win.as_ref().is_some_and(|w| w.layer.wl_surface().id() == sid) {
            self.osd_win = None;
        }
        if self.toast_win.as_ref().is_some_and(|w| w.layer.wl_surface().id() == sid) {
            self.toast_win = None;
        }
        if self.popup_win.as_ref().is_some_and(|w| w.layer.wl_surface().id() == sid) {
            self.popup_win = None;
            self.backdrop_win = None;
            if let Ok(mut st) = self.state.lock() {
                st.popup = ActivePopup::None;
            }
        }
        if self.backdrop_win.as_ref().is_some_and(|w| w.layer.wl_surface().id() == sid) {
            self.backdrop_win = None;
            self.popup_win = None;
            if let Ok(mut st) = self.state.lock() {
                st.popup = ActivePopup::None;
            }
        }
        if self.tooltip_win.as_ref().is_some_and(|w| w.layer.wl_surface().id() == sid) {
            self.tooltip_win = None;
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let sid = layer.wl_surface().id();
        let (cw, ch) = configure.new_size;

        for bar in &mut self.bars {
            if bar.layer.wl_surface().id() == sid {
                if cw > 0 {
                    bar.width = cw;
                }
                if ch > 0 {
                    bar.height = ch;
                }
                bar.configured = true;
            }
        }
        if let Some(bg) = &mut self.backdrop_win {
            if bg.layer.wl_surface().id() == sid {
                bg.width = if cw > 0 { cw } else { 1920 };
                bg.height = if ch > 0 { ch } else { 1080 };
                bg.configured = true;
            }
        }
        for ov in [&mut self.osd_win, &mut self.toast_win, &mut self.popup_win, &mut self.tooltip_win] {
            if let Some(w) = ov {
                if w.layer.wl_surface().id() == sid {
                    if cw > 0 {
                        w.width = cw;
                    }
                    if ch > 0 {
                        w.height = ch;
                    }
                    w.configured = true;
                }
            }
        }
        self.redraw_surface_by_id(&sid);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(p) = self.seat_state.get_pointer(qh, &seat) {
                if let Some(ref mgr) = self.cursor_shape_mgr {
                    self.cursor_shape_dev = Some(mgr.get_pointer(&p, qh, GlobalData));
                }
                self.pointer = Some(p);
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(k) = self.seat_state.get_keyboard(qh, &seat, None) {
                self.keyboard = Some(k);
            }
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(dev) = self.cursor_shape_dev.take() {
                dev.destroy();
            }
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
        if capability == Capability::Keyboard {
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            let sid = ev.surface.id();
            let (px, py) = ev.position;

            let on_backdrop = self
                .backdrop_win
                .as_ref()
                .is_some_and(|bg| bg.layer.wl_surface().id() == sid);

            // Check popup / toast hits first
            let popup_hit = self
                .popup_win
                .as_ref()
                .filter(|w| w.layer.wl_surface().id() == sid)
                .and_then(|w| w.hits.iter().find(|h| h.contains(px, py)).map(|h| h.target.clone()));
            let toast_hit = self
                .toast_win
                .as_ref()
                .filter(|w| w.layer.wl_surface().id() == sid)
                .and_then(|w| w.hits.iter().find(|h| h.contains(px, py)).map(|h| h.target.clone()));

            let bar_match = self.bars.iter().find(|b| b.layer.wl_surface().id() == sid).map(|b| {
                let hit = b.hits.iter().find(|h| h.contains(px, py)).map(|h| h.target.clone());
                (b.output_name.clone(), hit)
            });

            match ev.kind {
                PointerEventKind::Leave { .. } => {
                    self.pointer_is_hand = false;
                    let on_popup = self
                        .popup_win
                        .as_ref()
                        .is_some_and(|w| w.layer.wl_surface().id() == sid);
                    if bar_match.is_some() || on_popup {
                        if let Ok(mut st) = self.state.lock() {
                            if st.hover_module.is_some()
                                || st.hover_workspace.is_some()
                                || st.hover_tray_key.is_some()
                                || st.hover_popup_action.is_some()
                                || st.hover_tooltip.is_some()
                            {
                                st.hover_module = None;
                                st.hover_workspace = None;
                                st.hover_tray_key = None;
                                st.hover_popup_action = None;
                                st.hover_tooltip = None;
                                st.bump();
                            }
                        }
                        self.ping.ping();
                    }
                }
                PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. } => {
                    if let PointerEventKind::Enter { serial } = ev.kind {
                        self.last_enter_serial = serial;
                    }
                    let want_hand = popup_hit.is_some()
                        || toast_hit.is_some()
                        || bar_match.as_ref().and_then(|(_, h)| h.as_ref()).is_some();
                    if let Some(ref dev) = self.cursor_shape_dev {
                        if want_hand != self.pointer_is_hand || matches!(ev.kind, PointerEventKind::Enter { .. }) {
                            dev.set_shape(
                                self.last_enter_serial,
                                if want_hand {
                                    CursorShape::Pointer
                                } else {
                                    CursorShape::Default
                                },
                            );
                            self.pointer_is_hand = want_hand;
                        }
                    }

                    if on_backdrop {
                        if let Ok(mut st) = self.state.lock() {
                            if st.hover_popup_action.is_some() {
                                st.hover_popup_action = None;
                                st.bump();
                                drop(st);
                                self.ping.ping();
                            }
                        }
                        continue;
                    }
                    let new_popup_act = match popup_hit {
                        Some(HitTarget::PopupAction { action }) => Some(action),
                        _ => None,
                    };
                    if let Some((mon, hit)) = bar_match {
                        let (new_mod, new_ws, new_tray, new_tip) = match hit {
                            Some(HitTarget::Module { id, tooltip }) => {
                                let tip = if tooltip.is_empty() {
                                    None
                                } else {
                                    Some((tooltip, px as i32, mon))
                                };
                                (Some(id), None, None, tip)
                            }
                            Some(HitTarget::Workspace { id }) => (None, Some(id), None, None),
                            Some(HitTarget::TrayItem { key, title }) => {
                                let tip = if title.is_empty() {
                                    None
                                } else {
                                    Some((title, px as i32, mon))
                                };
                                (None, None, Some(key), tip)
                            }
                            _ => (None, None, None, None),
                        };
                        if let Ok(mut st) = self.state.lock() {
                            if st.hover_module != new_mod
                                || st.hover_workspace != new_ws
                                || st.hover_tray_key != new_tray
                            {
                                st.hover_module = new_mod;
                                st.hover_workspace = new_ws;
                                st.hover_tray_key = new_tray;
                                st.hover_tooltip = new_tip;
                                st.bump();
                                drop(st);
                                self.ping.ping();
                            }
                        }
                    } else if self
                        .popup_win
                        .as_ref()
                        .is_some_and(|w| w.layer.wl_surface().id() == sid)
                    {
                        if let Ok(mut st) = self.state.lock() {
                            if st.hover_popup_action != new_popup_act {
                                st.hover_popup_action = new_popup_act;
                                st.bump();
                                drop(st);
                                self.ping.ping();
                            }
                        }
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    // Clicking anywhere outside an open popup hits the transparent full-screen backdrop
                    if on_backdrop {
                        if let Ok(mut st) = self.state.lock() {
                            if st.popup != ActivePopup::None {
                                st.popup = ActivePopup::None;
                                st.hover_popup_action = None;
                                st.bump();
                            }
                        }
                        self.ping.ping();
                        continue;
                    }
                    if let Some(HitTarget::PopupAction { action }) = popup_hit.or(toast_hit) {
                        self.handle_popup_action(&action);
                        continue;
                    }
                    if let Some((mon, hit)) = bar_match {
                        match hit {
                            Some(HitTarget::Workspace { id }) => {
                                hypr_switch_workspace_id(id);
                                if let Ok(mut st) = self.state.lock() {
                                    st.focused_workspace = id;
                                    st.active_workspace_by_monitor.insert(mon, id);
                                    for (wid, ws) in &mut st.workspaces {
                                        ws.active = *wid == id;
                                    }
                                    st.popup = ActivePopup::None;
                                    st.bump();
                                }
                                self.ping.ping();
                            }
                            Some(HitTarget::Module { id, .. }) => {
                                self.handle_module_click(&id, button, px as i32, &mon);
                            }
                            Some(HitTarget::TrayItem { key, .. }) => {
                                if button == BTN_RIGHT {
                                    let already_same = self.state.lock().ok().is_some_and(|st| {
                                        matches!(
                                            &st.popup,
                                            ActivePopup::TrayMenu { item_key, .. } if item_key == &key
                                        )
                                    });
                                    if already_same {
                                        if let Ok(mut st) = self.state.lock() {
                                            st.popup = ActivePopup::None;
                                            st.hover_popup_action = None;
                                            st.bump();
                                        }
                                        self.ping.ping();
                                    } else {
                                        // Fetch DBusMenu entries first on the D-Bus thread and publish
                                        // the popup atomically at its exact final height (0 resize race).
                                        self.dbus_tx.send(DbusCmd::TrayFetchMenu {
                                            key,
                                            x: px as i32,
                                            mon,
                                        });
                                    }
                                } else {
                                    let was_other_popup = self.state.lock().ok().is_some_and(|st| {
                                        st.popup != ActivePopup::None
                                            && !matches!(
                                                &st.popup,
                                                ActivePopup::TrayMenu { item_key, .. } if item_key == &key
                                            )
                                    });
                                    if was_other_popup {
                                        if let Ok(mut st) = self.state.lock() {
                                            st.popup = ActivePopup::None;
                                            st.hover_popup_action = None;
                                            st.bump();
                                        }
                                        self.ping.ping();
                                    }
                                    self.dbus_tx.send(DbusCmd::TrayActivate {
                                        key,
                                        x: px as i32,
                                        y: py as i32,
                                        mon,
                                    });
                                }
                            }
                            _ => {
                                // Click on empty bar area closes any open popup
                                if let Ok(mut st) = self.state.lock() {
                                    if st.popup != ActivePopup::None {
                                        st.popup = ActivePopup::None;
                                        st.hover_popup_action = None;
                                        st.bump();
                                        drop(st);
                                        self.ping.ping();
                                    }
                                }
                            }
                        }
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let dy = if vertical.discrete != 0 {
                        vertical.discrete as f64
                    } else {
                        vertical.absolute
                    };
                    if dy.abs() < 0.01 || self.last_scroll_at.elapsed() < Duration::from_millis(65) {
                        continue;
                    }
                    self.last_scroll_at = Instant::now();
                    if let Some((_, hit)) = bar_match {
                        match hit {
                            Some(HitTarget::Workspace { .. }) => {
                                if dy < 0.0 {
                                    hypr_switch_workspace_rel("r-1");
                                } else {
                                    hypr_switch_workspace_rel("r+1");
                                }
                            }
                            Some(HitTarget::Module { id, .. }) if id == "volume" => {
                                adjust_volume(&self.state, &self.ping, if dy < 0.0 { 5 } else { -5 });
                            }
                            Some(HitTarget::Module { id, .. }) if id == "media" => {
                                self.dbus_tx.send(if dy < 0.0 {
                                    DbusCmd::MediaPrev
                                } else {
                                    DbusCmd::MediaNext
                                });
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, surface: &wl_surface::WlSurface, _: u32) {
        // Clicking any other window moves keyboard focus away from a live popup: auto-dismiss!
        if self
            .popup_win
            .as_ref()
            .is_some_and(|w| w.configured && w.layer.wl_surface().id() == surface.id())
        {
            if let Ok(mut st) = self.state.lock() {
                if st.popup != ActivePopup::None {
                    st.popup = ActivePopup::None;
                    st.hover_popup_action = None;
                    st.bump();
                    drop(st);
                    self.ping.ping();
                }
            }
        }
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if event.keysym == Keysym::Escape {
            if let Ok(mut st) = self.state.lock() {
                if st.popup != ActivePopup::None {
                    st.popup = ActivePopup::None;
                    st.bump();
                    drop(st);
                    self.ping.ping();
                }
            }
        }
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: RawModifiers, _: u32) {}
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);
delegate_noop!(App: ignore WpViewporter);
delegate_noop!(App: ignore WpViewport);

fn print_help() {
    println!("soberano-bar-rs — Native Wayland Shell (Bar, Notifications, Systray, Popups, OSD)");
    println!("Usage: soberano-bar-rs [COMMAND|FLAG]");
    println!("  (no args)              Run native Wayland shell daemon (0 GTK4, 0 GPU FDs)");
    println!("  --check                Validate config.toml + Matugen palette without Wayland");
    println!("  --version, -V          Show version");
    println!("  --help, -h             Show this help");
    println!("  reload                 Live-reload config, theme DNA and palette on running bar");
    println!("  osd <kind> <pct> [m]   Trigger floating OSD (volume|mic|brightness)");
    println!("  toggle-notifications   Toggle Notification Center popup");
    println!("  toggle-calendar        Toggle Calendar popup");
    println!("  dnd                    Toggle Do-Not-Disturb mode");
    println!("  toggle-control-center  Toggle Atrium Control Center popup");
}

fn cfg_dashboard_session_cmd(state: &Mutex<ShellState>, kind: &str) -> String {
    state
        .lock()
        .map(|st| match kind {
            "lock" => st.config.dashboard_lock.clone(),
            "logout" => st.config.dashboard_logout.clone(),
            "reboot" => st.config.dashboard_reboot.clone(),
            _ => st.config.dashboard_poweroff.clone(),
        })
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(first) = args.first().map(|s| s.as_str()) {
        match first {
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("soberano-bar-rs {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--check" => {
                let cfg = load_live_config();
                println!(
                    "soberano-bar-rs OK | location={:?} thickness={}px dna={:?} font=\"{}\" accent={} layouts={} custom={}",
                    cfg.location,
                    cfg.bar_thickness(),
                    cfg.theme_dna,
                    cfg.font_family,
                    cfg.palette.accent.to_hex(),
                    cfg.layouts.len(),
                    cfg.custom_modules.len()
                );
                return ExitCode::SUCCESS;
            }
            "reload" | "toggle-notifications" | "toggle-calendar" | "toggle-control-center"
            | "control-center" | "dnd" | "osd" | "status" | "tray-menu" | "close-popup" => {
                let joined = args.join(" ");
                return match send_control_command(&joined) {
                    Ok(reply) => {
                        if !reply.is_empty() {
                            print!("{reply}");
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("soberano-bar-rs: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            other => {
                eprintln!("soberano-bar-rs: argumento desconhecido '{other}' (use --help)");
                return ExitCode::from(2);
            }
        }
    }

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("soberano-bar-rs: falha ao conectar ao Wayland: {e}");
            return ExitCode::FAILURE;
        }
    };

    let (globals, event_queue) = match registry_queue_init::<App>(&conn) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("soberano-bar-rs: registry_queue_init falhou: {e}");
            return ExitCode::FAILURE;
        }
    };
    let qh = event_queue.handle();

    let compositor_state = match CompositorState::bind(&globals, &qh) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("soberano-bar-rs: wl_compositor indisponível: {e}");
            return ExitCode::FAILURE;
        }
    };
    let layer_shell = match LayerShell::bind(&globals, &qh) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("soberano-bar-rs: zwlr_layer_shell_v1 indisponível: {e}");
            return ExitCode::FAILURE;
        }
    };
    let shm = match Shm::bind(&globals, &qh) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("soberano-bar-rs: wl_shm indisponível: {e}");
            return ExitCode::FAILURE;
        }
    };
    let pool = match SlotPool::new(1920 * 64 * 4, &shm) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("soberano-bar-rs: falha ao criar wl_shm SlotPool: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut event_loop: EventLoop<App> = match EventLoop::try_new() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("soberano-bar-rs: calloop falhou: {e}");
            return ExitCode::FAILURE;
        }
    };
    let loop_handle = event_loop.handle();

    let (ping, ping_source) = match make_ping() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("soberano-bar-rs: calloop ping falhou: {e}");
            return ExitCode::FAILURE;
        }
    };

    let init_cfg = load_live_config();
    let applied_location = init_cfg.location;
    let applied_thickness = init_cfg.bar_thickness();
    let applied_inset_edge = init_cfg.inset_edge_px;
    let applied_inset_ends = init_cfg.inset_ends_px;
    let applied_exclusive = init_cfg.exclusive;

    let state = Arc::new(Mutex::new(ShellState::new(init_cfg)));

    // Spawn all zero-GTK4 reactive workers
    let dbus_tx = spawn_dbus_runtime(Arc::clone(&state), ping.clone());
    spawn_hyprland_watcher(Arc::clone(&state), ping.clone());
    spawn_system_poller(Arc::clone(&state), ping.clone());
    spawn_weather_poller(Arc::clone(&state), ping.clone());
    spawn_custom_workers(Arc::clone(&state), ping.clone());
    spawn_cava_worker(Arc::clone(&state), ping.clone());
    spawn_config_watcher(Arc::clone(&state), ping.clone());
    spawn_control_socket(Arc::clone(&state), ping.clone(), dbus_tx.clone());

    let cursor_shape_mgr = globals
        .bind::<WpCursorShapeManagerV1, _, _>(&qh, 1..=2, GlobalData)
        .ok();
    let viewporter = globals
        .bind::<WpViewporter, _, _>(&qh, 1..=1, ())
        .ok();

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor_state,
        layer_shell,
        shm,
        pool,
        qh: qh.clone(),
        cursor_shape_mgr,
        cursor_shape_dev: None,
        viewporter,
        last_enter_serial: 0,
        pointer_is_hand: false,
        pointer: None,
        keyboard: None,
        bars: Vec::new(),
        osd_win: None,
        toast_win: None,
        backdrop_win: None,
        popup_win: None,
        tooltip_win: None,
        state: Arc::clone(&state),
        icons: IconCache::new(),
        dbus_tx,
        ping: ping.clone(),
        last_drawn_rev: 0,
        last_scroll_at: Instant::now(),
        applied_location,
        applied_thickness,
        applied_inset_edge,
        applied_inset_ends,
        applied_exclusive,
    };

    if let Err(e) = WaylandSource::new(conn, event_queue).insert(loop_handle.clone()) {
        eprintln!("soberano-bar-rs: falha ao registrar WaylandSource: {e}");
        return ExitCode::FAILURE;
    }

    let _ = loop_handle.insert_source(ping_source, |_, _, app: &mut App| {
        app.sync_overlays_and_redraw();
    });

    // Lightweight 1-second tick for clock display and OSD/Toast expiration
    let _ = loop_handle.insert_source(
        Timer::from_duration(Duration::from_secs(1)),
        |_, _, app: &mut App| {
            let needs_redraw = if let Ok(mut st) = app.state.lock() {
                let expired = st.expire_transient();
                let show_sec = matches!(st.popup, ActivePopup::Calendar { .. });
                let sec = Local::now().format("%S").to_string();
                if expired || show_sec || sec == "00" {
                    st.bump();
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if needs_redraw {
                app.sync_overlays_and_redraw();
            }
            TimeoutAction::ToDuration(Duration::from_secs(1))
        },
    );

    loop {
        if let Err(e) = event_loop.dispatch(Duration::from_millis(500), &mut app) {
            eprintln!("soberano-bar-rs: dispatch erro: {e}");
            break;
        }
    }
    ExitCode::SUCCESS
}
