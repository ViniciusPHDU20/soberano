//! Pure-CPU SVG icon rasterizer (`librsvg-2`) and PangoCairo text renderer (`pangocairo-1.0`).
//! Links zero GTK4/GDK/EGL/Vulkan libraries (`0 GPU FDs`).

use crate::config::{data_dir, home_dir, Rgba};
use cairo::{Context, Format, ImageSurface};
use glib::translate::{from_glib_full, ToGlibPtr};
use pango::Layout;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::ptr;

#[repr(C)]
struct RsvgRectangle {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[link(name = "rsvg-2")]
extern "C" {
    fn rsvg_handle_new_from_data(
        data: *const u8,
        data_len: usize,
        error: *mut *mut c_void,
    ) -> *mut c_void;
    fn rsvg_handle_render_document(
        handle: *mut c_void,
        cr: *mut c_void,
        viewport: *const RsvgRectangle,
        error: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_unref(object: *mut c_void);
}

#[link(name = "glib-2.0")]
extern "C" {
    fn g_error_free(err: *mut c_void);
}

#[link(name = "cairo")]
extern "C" {
    fn cairo_image_surface_create_from_png(
        filename: *const libc::c_char,
    ) -> *mut cairo::ffi::cairo_surface_t;
}

#[link(name = "pangocairo-1.0")]
extern "C" {
    fn pango_cairo_create_layout(cr: *mut c_void) -> *mut pango::ffi::PangoLayout;
    fn pango_cairo_update_layout(cr: *mut c_void, layout: *mut pango::ffi::PangoLayout);
    fn pango_cairo_show_layout(cr: *mut c_void, layout: *mut pango::ffi::PangoLayout);
}

/// Creates a Pango `Layout` bound to a Cairo `Context` using `libpangocairo-1.0`.
pub fn create_pango_layout(cr: &Context) -> Layout {
    unsafe {
        let raw = pango_cairo_create_layout(cr.to_raw_none() as *mut c_void);
        from_glib_full(raw)
    }
}

pub fn update_pango_layout(cr: &Context, layout: &Layout) {
    unsafe {
        pango_cairo_update_layout(
            cr.to_raw_none() as *mut c_void,
            layout.to_glib_none().0,
        );
    }
}

pub fn show_pango_layout(cr: &Context, layout: &Layout) {
    unsafe {
        pango_cairo_show_layout(
            cr.to_raw_none() as *mut c_void,
            layout.to_glib_none().0,
        );
    }
}

pub struct IconCache {
    search_dirs: Vec<PathBuf>,
    path_cache: HashMap<String, Option<PathBuf>>,
    surface_cache: HashMap<(String, u32, String), Option<ImageSurface>>,
}

impl IconCache {
    pub fn new() -> Self {
        let home = home_dir();
        let data = data_dir();
        let mut dirs = vec![
            home.join("dotfiles/config/wayle/icons"),
            data.join("wayle/icons/hicolor/scalable/actions"),
            data.join("icons/hicolor/scalable/apps"),
            data.join("icons/hicolor/scalable/status"),
            data.join("icons/hicolor/256x256/apps"),
            data.join("icons/hicolor/128x128/apps"),
            data.join("icons/hicolor/64x64/apps"),
            data.join("icons/hicolor/48x48/apps"),
            data.join("icons/hicolor/32x32/apps"),
            data.join("icons/hicolor/24x24/apps"),
            data.join("icons/hicolor/22x22/apps"),
            PathBuf::from("/usr/share/icons/Papirus/24x24/panel"),
            PathBuf::from("/usr/share/icons/Papirus/24x24/apps"),
            PathBuf::from("/usr/share/icons/Papirus/32x32/apps"),
            PathBuf::from("/usr/share/icons/Papirus/48x48/apps"),
            PathBuf::from("/usr/share/icons/Papirus/symbolic/status"),
            PathBuf::from("/usr/share/icons/hicolor/scalable/apps"),
            PathBuf::from("/usr/share/icons/hicolor/scalable/status"),
            PathBuf::from("/usr/share/icons/hicolor/256x256/apps"),
            PathBuf::from("/usr/share/icons/hicolor/128x128/apps"),
            PathBuf::from("/usr/share/icons/hicolor/64x64/apps"),
            PathBuf::from("/usr/share/icons/hicolor/48x48/apps"),
            PathBuf::from("/usr/share/icons/hicolor/32x32/apps"),
            PathBuf::from("/usr/share/icons/hicolor/24x24/apps"),
            PathBuf::from("/usr/share/icons/hicolor/22x22/apps"),
            PathBuf::from("/usr/share/icons/Adwaita/symbolic/status"),
            PathBuf::from("/usr/share/icons/Adwaita/symbolic/actions"),
            PathBuf::from("/usr/share/icons/Adwaita/symbolic/devices"),
            PathBuf::from("/usr/share/icons/Adwaita/symbolic/apps"),
            PathBuf::from("/usr/share/pixmaps"),
        ];
        // Include installed GitHub Store theme custom icon folders
        if let Ok(entries) = fs::read_dir(data.join("soberano/themes")) {
            for ent in entries.flatten() {
                let p = ent.path().join("icons");
                if p.is_dir() {
                    dirs.insert(1, p);
                }
            }
        }
        Self {
            search_dirs: dirs,
            path_cache: HashMap::new(),
            surface_cache: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.path_cache.clear();
        self.surface_cache.clear();
        #[cfg(target_env = "gnu")]
        unsafe {
            libc::malloc_trim(0);
        }
    }

    fn resolve_svg_path(&mut self, name: &str, extra_dir: Option<&str>) -> Option<PathBuf> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let direct = PathBuf::from(trimmed);
        if direct.is_absolute() && direct.is_file() {
            return Some(direct);
        }
        let cache_key = match extra_dir {
            Some(d) if !d.is_empty() => format!("{d}::{trimmed}"),
            _ => trimmed.to_string(),
        };
        if let Some(cached) = self.path_cache.get(&cache_key) {
            return cached.clone();
        }

        let mut candidates = Vec::new();
        if trimmed.ends_with(".svg") || trimmed.ends_with(".png") {
            candidates.push(trimmed.to_string());
        } else {
            candidates.push(format!("{trimmed}.svg"));
            candidates.push(format!("{trimmed}.png"));
            if !trimmed.ends_with("-symbolic") {
                candidates.push(format!("{trimmed}-symbolic.svg"));
            }
        }

        let mut dirs = Vec::new();
        if let Some(d) = extra_dir {
            if !d.is_empty() {
                dirs.push(PathBuf::from(d));
            }
        }
        dirs.extend(self.search_dirs.iter().cloned());

        let mut found = None;
        'outer: for dir in &dirs {
            for cand in &candidates {
                let p = dir.join(cand);
                if p.is_file() {
                    found = Some(p);
                    break 'outer;
                }
            }
        }
        self.path_cache.insert(cache_key, found.clone());
        found
    }

    /// Rasterizes an SVG icon into a cached ARGB32 `ImageSurface` tinted with `tint`
    /// when the icon is symbolic (replaces `currentColor` and monochrome dark fills).
    pub fn get_icon(
        &mut self,
        name: &str,
        size: u32,
        tint: Rgba,
        extra_dir: Option<&str>,
    ) -> Option<ImageSurface> {
        let size = size.clamp(8, 96);
        let hex = tint.to_hex();
        let key = (name.to_string(), size, hex.clone());
        if let Some(cached) = self.surface_cache.get(&key) {
            return cached.clone();
        }
        // Keep cache bounded
        if self.surface_cache.len() > 96 {
            self.surface_cache.clear();
            #[cfg(target_env = "gnu")]
            unsafe {
                libc::malloc_trim(0);
            }
        }

        let path = self.resolve_svg_path(name, extra_dir);
        let is_sym = name.contains("symbolic") || name.starts_with("cm-");
        let surf = path.and_then(|p| {
            let is_png = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            if is_png {
                rasterize_png_file(&p, size)
            } else {
                rasterize_svg_file(&p, size, &hex, is_sym)
            }
        });
        self.surface_cache.insert(key, surf.clone());
        surf
    }
}

fn rasterize_png_file(path: &PathBuf, size: u32) -> Option<ImageSurface> {
    let cpath = std::ffi::CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let src = unsafe {
        let raw = cairo_image_surface_create_from_png(cpath.as_ptr());
        ImageSurface::from_raw_full(raw).ok()?
    };
    src.status().ok()?;
    let sw = src.width() as f64;
    let sh = src.height() as f64;
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let dst = ImageSurface::create(Format::ARgb32, size as i32, size as i32).ok()?;
    let cr = Context::new(&dst).ok()?;
    let scale = (size as f64 / sw).min(size as f64 / sh);
    let ox = (size as f64 - sw * scale) * 0.5;
    let oy = (size as f64 - sh * scale) * 0.5;
    cr.translate(ox, oy);
    cr.scale(scale, scale);
    let _ = cr.set_source_surface(&src, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Best);
    let _ = cr.paint();
    Some(dst)
}

fn rasterize_svg_file(
    path: &PathBuf,
    size: u32,
    tint_hex: &str,
    is_symbolic: bool,
) -> Option<ImageSurface> {
    let raw = fs::read_to_string(path).ok()?;
    let prepared = if is_symbolic {
        let mut s = raw
            .replace("currentColor", tint_hex)
            .replace("currentcolor", tint_hex);
        // Inject root color/fill fallback for SVGs relying on inherited stroke/fill
        if let Some(pos) = s.find("<svg") {
            if let Some(gt) = s[pos..].find('>') {
                let insert_at = pos + gt;
                s.insert_str(
                    insert_at,
                    &format!(" style=\"color:{tint_hex};\""),
                );
            }
        }
        s
    } else {
        raw
    };

    let bytes = prepared.as_bytes();
    let surface = ImageSurface::create(Format::ARgb32, size as i32, size as i32).ok()?;
    let cr = Context::new(&surface).ok()?;

    unsafe {
        let mut err: *mut c_void = ptr::null_mut();
        let handle = rsvg_handle_new_from_data(bytes.as_ptr(), bytes.len(), &mut err);
        if !err.is_null() {
            g_error_free(err);
        }
        if handle.is_null() {
            return None;
        }
        let vp = RsvgRectangle {
            x: 0.0,
            y: 0.0,
            width: size as f64,
            height: size as f64,
        };
        let mut rerr: *mut c_void = ptr::null_mut();
        let ok = rsvg_handle_render_document(
            handle,
            cr.to_raw_none() as *mut c_void,
            &vp,
            &mut rerr,
        );
        if !rerr.is_null() {
            g_error_free(rerr);
        }
        g_object_unref(handle);
        if ok == 0 {
            return None;
        }
    }
    Some(surface)
}

/// Fallback crisp Nerd Font glyph when an SVG icon is missing.
pub fn fallback_glyph(module_id: &str) -> &'static str {
    match module_id {
        "dashboard" => "󰣇",
        "clock" => "󰥔",
        "cpu" => "󰻠",
        "ram" => "󰍛",
        "storage" => "󰋊",
        "volume" => "󰕾",
        "microphone" => "󰍬",
        "network" => "󰤨",
        "netstat" => "󰛳",
        "weather" => "󰖐",
        "media" => "󰎈",
        "notifications" => "󰂚",
        "battery" => "󰁹",
        "custom-updates" => "󰚰",
        _ => "󰘳",
    }
}
