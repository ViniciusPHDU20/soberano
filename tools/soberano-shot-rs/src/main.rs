mod canvas;
mod capture;
mod style;

use canvas::{Annotation, RgbaColor, Tool};
use capture::CapturedFrame;
use gtk4::cairo;
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, Button, CssProvider, DrawingArea, Entry,
    EventControllerKey, EventControllerMotion, EventControllerScroll, EventControllerScrollFlags,
    GestureClick, GestureDrag, Label, Orientation, Picture, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;

const APP_ID: &str = "org.soberano.shot";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
enum ShotMode {
    AreaEdit,
    AreaCopy,
    FullEdit,
    FullCopy,
    PickColor,
    SaveOutput(PathBuf),
    PinFile(PathBuf),
}

#[derive(Clone, Debug)]
struct CliOpts {
    mode: ShotMode,
    output_name: Option<String>,
}

fn print_help() {
    println!(
        "soberano-shot-rs {VERSION} — Captura Wayland, Conta-Gotas, Editor Vetorial e Pin\n\
         \n\
         Uso:\n\
           soberano-shot-rs [--area|--edit]      Seleciona área congelada e abre editor vetorial\n\
           soberano-shot-rs --full               Captura tela inteira no editor vetorial\n\
           soberano-shot-rs --copy               Seleciona área congelada e copia PNG ao clipboard\n\
           soberano-shot-rs --full-copy          Captura tela inteira direto para o clipboard\n\
           soberano-shot-rs --pick               Conta-gotas congelado com lupa 11x11 (HEX/RGB/HSL)\n\
           soberano-shot-rs --output <arquivo>   Salva captura da tela inteira em PNG (headless)\n\
           soberano-shot-rs --pin <arquivo.png>  Abre janela flutuante fixada com a imagem\n\
           --monitor <NOME>                      Seleciona saída Wayland específica (ex: DP-1)\n\
           -h, --help                            Exibe esta ajuda\n\
           -V, --version                         Exibe a versão"
    );
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<CliOpts>, String> {
    let mut mode = ShotMode::AreaEdit;
    let mut output_name = None;
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("soberano-shot-rs {VERSION}");
                return Ok(None);
            }
            "--area" | "--edit" | "--swappy" => mode = ShotMode::AreaEdit,
            "--copy" | "--fast" => mode = ShotMode::AreaCopy,
            "--full" | "--full-swappy" => mode = ShotMode::FullEdit,
            "--full-copy" => mode = ShotMode::FullCopy,
            "--pick" | "--color" | "--picker" => mode = ShotMode::PickColor,
            "-o" | "--output" => {
                let p = it
                    .next()
                    .ok_or_else(|| "Faltou o caminho do arquivo após --output".to_string())?;
                mode = ShotMode::SaveOutput(PathBuf::from(p));
            }
            "--pin" => {
                let p = it
                    .next()
                    .ok_or_else(|| "Faltou o caminho da imagem após --pin".to_string())?;
                mode = ShotMode::PinFile(PathBuf::from(p));
            }
            "--monitor" | "-m" => {
                output_name = it.next();
            }
            _ => {}
        }
    }
    Ok(Some(CliOpts { mode, output_name }))
}

fn timestamp_slug() -> String {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

fn default_save_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dir = PathBuf::from(home).join("Pictures/Screenshots");
    let _ = fs::create_dir_all(&dir);
    dir.join(format!("soberano-{}.png", timestamp_slug()))
}

fn wl_copy_bytes(mime: &str, bytes: &[u8]) -> bool {
    let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(bytes);
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args([
            "-a",
            "Soberano Shot",
            "-i",
            "camera-photo",
            "-t",
            "2000",
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn play_shot_sound() {
    if let Ok(home) = env::var("HOME") {
        let bin = PathBuf::from(home).join("dotfiles/scripts/soberano-soundd-rs");
        if bin.is_file() {
            let _ = Command::new(bin)
                .args(["--play", "shot"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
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

    let opts = match parse_args(env::args()) {
        Ok(Some(o)) => o,
        Ok(None) => return,
        Err(e) => {
            eprintln!("Erro: {e}");
            std::process::exit(2);
        }
    };

    // Fast non-GUI modes execute synchronously without initializing GTK4
    match &opts.mode {
        ShotMode::SaveOutput(path) => {
            let frame = match capture::capture_output(opts.output_name.as_deref()) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("Erro na captura Wayland: {e}");
                    std::process::exit(1);
                }
            };
            let png = match canvas::export_png_bytes(&frame, &[]) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Erro ao codificar PNG: {e}");
                    std::process::exit(1);
                }
            };
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            if let Err(e) = fs::write(path, &png) {
                eprintln!("Erro ao salvar {}: {e}", path.display());
                std::process::exit(1);
            }
            println!("{}", path.display());
            return;
        }
        ShotMode::FullCopy => {
            play_shot_sound();
            let frame = match capture::capture_output(opts.output_name.as_deref()) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("Erro na captura Wayland: {e}");
                    std::process::exit(1);
                }
            };
            match canvas::export_png_bytes(&frame, &[]) {
                Ok(png) => {
                    wl_copy_bytes("image/png", &png);
                    notify(
                        "Captura de Tela",
                        &format!(
                            "Tela cheia ({}×{}) copiada para o clipboard!",
                            frame.width, frame.height
                        ),
                    );
                }
                Err(e) => {
                    eprintln!("Erro ao codificar PNG: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        ShotMode::PinFile(path) => {
            let path_clone = path.clone();
            let app = Application::builder()
                .application_id("org.soberano.shotpin")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            app.connect_activate(move |app| {
                load_css();
                open_pin_window(app, &path_clone);
            });
            app.run_with_args::<&str>(&[]);
            return;
        }
        _ => {}
    }

    // Freeze screen BEFORE opening any overlay window so menus/animations stay frozen!
    let frame = match capture::capture_output(opts.output_name.as_deref()) {
        Ok(f) => Rc::new(f),
        Err(e) => {
            eprintln!("Erro na captura Wayland: {e}");
            notify("Soberano Shot", &format!("Falha na captura: {e}"));
            std::process::exit(1);
        }
    };

    let mode = opts.mode.clone();
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| {
        load_css();
        match mode {
            ShotMode::FullEdit => {
                play_shot_sound();
                open_editor_window(app, Rc::clone(&frame));
            }
            ShotMode::AreaEdit => {
                open_selection_overlay(app, Rc::clone(&frame), false);
            }
            ShotMode::AreaCopy => {
                open_selection_overlay(app, Rc::clone(&frame), true);
            }
            ShotMode::PickColor => {
                open_color_picker_overlay(app, Rc::clone(&frame));
            }
            _ => {}
        }
    });

    app.run_with_args::<&str>(&[]);
}

fn load_css() {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
    let css = style::build_css();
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

/// Fullscreen frozen selection overlay with live loupe & instant action hotkeys.
fn open_selection_overlay(app: &Application, frame: Rc<CapturedFrame>, copy_only: bool) {
    let base_surf = match canvas::create_base_surface(&frame) {
        Ok(s) => Rc::new(s),
        Err(e) => {
            eprintln!("Cairo surface: {e}");
            app.quit();
            return;
        }
    };
    let (ar, ag, ab) = style::active_accent_rgb();

    let win = Window::builder()
        .application(app)
        .title("Soberano Shot Select")
        .decorated(false)
        .build();
    win.add_css_class("shot-overlay");
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-shot-select"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);

    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_cursor_from_name(Some("crosshair"));

    let cursor_pos = Rc::new(Cell::new((frame.logical_width * 0.5, frame.logical_height * 0.5)));
    let drag_start: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let drag_cur: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));

    // Helper: convert widget coordinates -> native image pixel crop rect
    let compute_crop = {
        let frame = Rc::clone(&frame);
        move |w: f64, h: f64, x0: f64, y0: f64, x1: f64, y1: f64| -> (u32, u32, u32, u32) {
            let sx = frame.width as f64 / w.max(1.0);
            let sy = frame.height as f64 / h.max(1.0);
            let rx0 = (x0.min(x1).max(0.0) * sx).round() as u32;
            let ry0 = (y0.min(y1).max(0.0) * sy).round() as u32;
            let rx1 = (x0.max(x1).min(w) * sx).round() as u32;
            let ry1 = (y0.max(y1).min(h) * sy).round() as u32;
            (rx0, ry0, rx1.saturating_sub(rx0).max(1), ry1.saturating_sub(ry0).max(1))
        }
    };

    // Draw frozen screen + dimmed mask + selection rectangle + live loupe
    {
        let frame = Rc::clone(&frame);
        let base_surf = Rc::clone(&base_surf);
        let cursor_pos = Rc::clone(&cursor_pos);
        let drag_start = Rc::clone(&drag_start);
        let drag_cur = Rc::clone(&drag_cur);

        area.set_draw_func(move |_, cr, w, h| {
            let wf = w.max(1) as f64;
            let hf = h.max(1) as f64;
            let sx = wf / frame.width as f64;
            let sy = hf / frame.height as f64;

            let _ = cr.save();
            cr.scale(sx, sy);
            let _ = cr.set_source_surface(&*base_surf, 0.0, 0.0);
            let _ = cr.paint();
            let _ = cr.restore();

            // Dim outside selection
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
            if let (Some((x0, y0)), Some((x1, y1))) = (drag_start.get(), drag_cur.get()) {
                let rx = x0.min(x1);
                let ry = y0.min(y1);
                let rw = (x1 - x0).abs();
                let rh = (y1 - y0).abs();

                cr.new_path();
                cr.rectangle(0.0, 0.0, wf, ry);
                cr.rectangle(0.0, ry + rh, wf, hf - (ry + rh));
                cr.rectangle(0.0, ry, rx, rh);
                cr.rectangle(rx + rw, ry, wf - (rx + rw), rh);
                let _ = cr.fill();

                // Accent selection border
                cr.set_source_rgba(ar, ag, ab, 0.96);
                cr.set_line_width(2.0);
                cr.new_path();
                cr.rectangle(rx + 0.5, ry + 0.5, rw, rh);
                let _ = cr.stroke();

                // Dimension pill
                let pw = (rw * frame.width as f64 / wf).round() as u32;
                let ph = (rh * frame.height as f64 / hf).round() as u32;
                let dim_txt = format!("{pw} × {ph} px");
                draw_pill(cr, rx, (ry - 30.0).max(8.0), &dim_txt, ar, ag, ab);
            } else {
                cr.new_path();
                cr.rectangle(0.0, 0.0, wf, hf);
                let _ = cr.fill();

                let hint = if copy_only {
                    "Arraste para copiar área  •  F tela cheia  •  Esc cancelar"
                } else {
                    "Arraste para anotar área  •  F tela cheia  •  C copiar  •  Esc cancelar"
                };
                draw_pill(cr, (wf - 440.0).max(20.0) * 0.5, 22.0, hint, ar, ag, ab);
            }

            // Live mini loupe near cursor
            let (cx, cy) = cursor_pos.get();
            let px = ((cx * frame.width as f64 / wf).round() as u32).min(frame.width.saturating_sub(1));
            let py = ((cy * frame.height as f64 / hf).round() as u32).min(frame.height.saturating_sub(1));
            draw_loupe(cr, &frame, cx, cy, wf, hf, px, py, 9, ar, ag, ab, false);
        });
    }

    // Track mouse motion
    let motion = EventControllerMotion::new();
    {
        let cursor_pos = Rc::clone(&cursor_pos);
        let area = area.clone();
        motion.connect_motion(move |_, x, y| {
            cursor_pos.set((x, y));
            area.queue_draw();
        });
    }
    area.add_controller(motion);

    // Drag gesture to select rectangle
    let drag = GestureDrag::new();
    {
        let drag_start = Rc::clone(&drag_start);
        let drag_cur = Rc::clone(&drag_cur);
        let area = area.clone();
        drag.connect_drag_begin(move |_, x, y| {
            drag_start.set(Some((x, y)));
            drag_cur.set(Some((x, y)));
            area.queue_draw();
        });
    }
    {
        let drag_start = Rc::clone(&drag_start);
        let drag_cur = Rc::clone(&drag_cur);
        let cursor_pos = Rc::clone(&cursor_pos);
        let area = area.clone();
        drag.connect_drag_update(move |_, ox, oy| {
            if let Some((sx, sy)) = drag_start.get() {
                let nx = sx + ox;
                let ny = sy + oy;
                drag_cur.set(Some((nx, ny)));
                cursor_pos.set((nx, ny));
                area.queue_draw();
            }
        });
    }
    {
        let drag_start = Rc::clone(&drag_start);
        let drag_cur = Rc::clone(&drag_cur);
        let frame = Rc::clone(&frame);
        let area_ref = area.clone();
        let win_ref = win.clone();
        let app_ref = app.clone();
        let compute_crop = compute_crop.clone();

        drag.connect_drag_end(move |_, ox, oy| {
            let Some((sx, sy)) = drag_start.get() else {
                return;
            };
            let ex = sx + ox;
            let ey = sy + oy;
            drag_cur.set(Some((ex, ey)));
            if (ex - sx).abs() < 6.0 || (ey - sy).abs() < 6.0 {
                drag_start.set(None);
                drag_cur.set(None);
                area_ref.queue_draw();
                return;
            }
            let (cx, cy, cw, ch) = compute_crop(
                area_ref.width() as f64,
                area_ref.height() as f64,
                sx,
                sy,
                ex,
                ey,
            );
            let cropped = Rc::new(frame.crop(cx, cy, cw, ch));
            play_shot_sound();
            win_ref.close();
            if copy_only {
                if let Ok(png) = canvas::export_png_bytes(&cropped, &[]) {
                    wl_copy_bytes("image/png", &png);
                    notify(
                        "Captura de Tela",
                        &format!("Área ({cw}×{ch}) copiada para o clipboard!"),
                    );
                }
                app_ref.quit();
            } else {
                open_editor_window(&app_ref, cropped);
            }
        });
    }
    area.add_controller(drag);

    // Keyboard shortcuts inside selector
    let keys = EventControllerKey::new();
    {
        let app = app.clone();
        let win = win.clone();
        let frame = Rc::clone(&frame);
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => {
                    app.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::f | gdk::Key::F => {
                    play_shot_sound();
                    win.close();
                    if copy_only {
                        if let Ok(png) = canvas::export_png_bytes(&frame, &[]) {
                            wl_copy_bytes("image/png", &png);
                            notify("Captura de Tela", "Tela cheia copiada para o clipboard!");
                        }
                        app.quit();
                    } else {
                        open_editor_window(&app, Rc::clone(&frame));
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::c | gdk::Key::C => {
                    play_shot_sound();
                    if let Ok(png) = canvas::export_png_bytes(&frame, &[]) {
                        wl_copy_bytes("image/png", &png);
                        notify("Captura de Tela", "Tela cheia copiada para o clipboard!");
                    }
                    app.quit();
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(keys);

    win.set_child(Some(&area));
    win.present();
}

/// Fullscreen frozen Color Picker with 11x11 pixel loupe (replaces `hyprpicker`).
fn open_color_picker_overlay(app: &Application, frame: Rc<CapturedFrame>) {
    let base_surf = match canvas::create_base_surface(&frame) {
        Ok(s) => Rc::new(s),
        Err(e) => {
            eprintln!("Cairo surface: {e}");
            app.quit();
            return;
        }
    };
    let (ar, ag, ab) = style::active_accent_rgb();

    let win = Window::builder()
        .application(app)
        .title("Soberano Color Picker")
        .decorated(false)
        .build();
    win.add_css_class("shot-overlay");
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("soberano-shot-picker"));
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Top, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);

    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_cursor_from_name(Some("crosshair"));

    let cursor_pos = Rc::new(Cell::new((frame.logical_width * 0.5, frame.logical_height * 0.5)));

    {
        let frame = Rc::clone(&frame);
        let base_surf = Rc::clone(&base_surf);
        let cursor_pos = Rc::clone(&cursor_pos);
        area.set_draw_func(move |_, cr, w, h| {
            let wf = w.max(1) as f64;
            let hf = h.max(1) as f64;
            let sx = wf / frame.width as f64;
            let sy = hf / frame.height as f64;

            let _ = cr.save();
            cr.scale(sx, sy);
            let _ = cr.set_source_surface(&*base_surf, 0.0, 0.0);
            let _ = cr.paint();
            let _ = cr.restore();

            let (cx, cy) = cursor_pos.get();
            let px = ((cx * frame.width as f64 / wf).round() as u32).min(frame.width.saturating_sub(1));
            let py = ((cy * frame.height as f64 / hf).round() as u32).min(frame.height.saturating_sub(1));
            draw_loupe(cr, &frame, cx, cy, wf, hf, px, py, 11, ar, ag, ab, true);
            draw_pill(
                cr,
                (wf - 460.0).max(20.0) * 0.5,
                22.0,
                "Clique/Enter: copiar HEX  •  R: RGB  •  H: HSL  •  Esc: cancelar",
                ar,
                ag,
                ab,
            );
        });
    }

    let motion = EventControllerMotion::new();
    {
        let cursor_pos = Rc::clone(&cursor_pos);
        let area = area.clone();
        motion.connect_motion(move |_, x, y| {
            cursor_pos.set((x, y));
            area.queue_draw();
        });
    }
    area.add_controller(motion);

    let pick_and_quit = {
        let app = app.clone();
        let frame = Rc::clone(&frame);
        let area = area.clone();
        let cursor_pos = Rc::clone(&cursor_pos);
        Rc::new(move |fmt: char| {
            let (cx, cy) = cursor_pos.get();
            let wf = area.width().max(1) as f64;
            let hf = area.height().max(1) as f64;
            let px = ((cx * frame.width as f64 / wf).round() as u32).min(frame.width.saturating_sub(1));
            let py = ((cy * frame.height as f64 / hf).round() as u32).min(frame.height.saturating_sub(1));
            let [r, g, b, _] = frame.pixel_rgba(px, py);
            let value = match fmt {
                'r' => format!("rgb({r}, {g}, {b})"),
                'h' => {
                    let (h, s, l) = canvas::rgb_to_hsl(r, g, b);
                    format!("hsl({h}, {s}%, {l}%)")
                }
                _ => canvas::rgb_to_hex(r, g, b),
            };
            wl_copy_bytes("text/plain;charset=utf-8", value.as_bytes());
            println!("{value}");
            notify("Conta-Gotas Soberano", &format!("Cor copiada: {value}"));
            app.quit();
        })
    };

    let click = GestureClick::new();
    {
        let pick = Rc::clone(&pick_and_quit);
        click.connect_released(move |_, _, _, _| {
            pick('x');
        });
    }
    area.add_controller(click);

    let keys = EventControllerKey::new();
    {
        let app = app.clone();
        let pick = Rc::clone(&pick_and_quit);
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => {
                    app.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    pick('x');
                    return glib::Propagation::Stop;
                }
                gdk::Key::r | gdk::Key::R => {
                    pick('r');
                    return glib::Propagation::Stop;
                }
                gdk::Key::h | gdk::Key::H => {
                    pick('h');
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(keys);

    win.set_child(Some(&area));
    win.present();
}

/// Integrated Vector Annotation Editor window (replaces `swappy`).
fn open_editor_window(app: &Application, frame: Rc<CapturedFrame>) {
    let base_surf = match canvas::create_base_surface(&frame) {
        Ok(s) => Rc::new(s),
        Err(e) => {
            eprintln!("Cairo surface: {e}");
            app.quit();
            return;
        }
    };

    let init_w = (frame.width as i32 + 48).clamp(840, 1480);
    let init_h = (frame.height as i32 + 128).clamp(560, 920);

    let win = Window::builder()
        .application(app)
        .title("Soberano Shot — Editor Vetorial")
        .default_width(init_w)
        .default_height(init_h)
        .build();
    win.add_css_class("shot-editor");

    let shot_layout = soberano_theme_style::read_tool_layout("shot");
    let is_rail = matches!(shot_layout.as_str(), "rail" | "rail-right");
    let is_dual_studio = matches!(shot_layout.as_str(), "studio-split" | "flipped-studio");
    let is_pill = matches!(shot_layout.as_str(), "compact" | "bottom-pill" | "minimal");

    let root = GtkBox::new(
        if is_rail || is_dual_studio {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        if is_pill { 6 } else { 8 },
    );
    root.add_css_class("shot-shell");
    root.set_margin_top(8);
    root.set_margin_bottom(8);
    root.set_margin_start(8);
    root.set_margin_end(8);

    // State
    let (ar, ag, ab) = style::active_accent_rgb();
    let active_tool = Rc::new(Cell::new(Tool::Arrow));
    let active_color = Rc::new(Cell::new(RgbaColor::new(ar, ag, ab, 1.0)));
    let stroke_width = Rc::new(Cell::new(4.0_f64));
    let annotations: Rc<RefCell<Vec<Annotation>>> = Rc::new(RefCell::new(Vec::new()));
    let redo_stack: Rc<RefCell<Vec<Annotation>>> = Rc::new(RefCell::new(Vec::new()));
    let live_preview: Rc<RefCell<Option<Annotation>>> = Rc::new(RefCell::new(None));
    let step_counter = Rc::new(Cell::new(1u32));

    // Primary Toolbar (or Left/Right Tools Rail in rail / dual-studio modes)
    let toolbar = GtkBox::new(
        if is_rail || is_dual_studio {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        },
        if is_pill {
            2
        } else if shot_layout == "wide-dock" {
            8
        } else {
            4
        },
    );
    toolbar.add_css_class("shot-toolbar");
    if is_pill {
        toolbar.set_halign(Align::Center);
    } else if is_rail || is_dual_studio {
        toolbar.set_width_request(132);
        toolbar.set_valign(Align::Fill);
    }

    // Secondary Actions/Colors Bar (used in studio-split & flipped-studio dual-bar modes!)
    let action_bar = GtkBox::new(Orientation::Horizontal, 6);
    action_bar.add_css_class("shot-toolbar");
    let actions_target: &GtkBox = if is_dual_studio { &action_bar } else { &toolbar };

    let tool_defs = [
        (Tool::Arrow, "↗ Seta"),
        (Tool::Rect, "▢ Caixa"),
        (Tool::Ellipse, "◯ Elipse"),
        (Tool::Freehand, "✎ Pincel"),
        (Tool::Highlight, "🖍 Marca"),
        (Tool::Blur, "▦ Blur"),
        (Tool::Step, "① Passo"),
        (Tool::Text, "T Texto"),
    ];
    let mut tool_buttons: Vec<(Tool, Button)> = Vec::new();
    for (t, lbl) in tool_defs {
        let b = Button::with_label(lbl);
        b.add_css_class("shot-tool");
        if t == Tool::Arrow {
            b.add_css_class("active");
        }
        toolbar.append(&b);
        tool_buttons.push((t, b));
    }

    let text_entry = Entry::new();
    text_entry.add_css_class("shot-text-input");
    text_entry.set_placeholder_text(Some("Texto da etiqueta (clique no canvas)..."));
    text_entry.set_width_chars(22);
    text_entry.set_visible(false);
    actions_target.append(&text_entry);

    let spacer = GtkBox::new(
        if is_rail && !is_dual_studio {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        },
        0,
    );
    if is_rail && !is_dual_studio {
        spacer.set_vexpand(true);
    } else if !is_pill {
        spacer.set_hexpand(true);
    }
    actions_target.append(&spacer);

    // Palette buttons
    let palette = [
        ("●", RgbaColor::new(ar, ag, ab, 1.0), "Accent"),
        ("●", RgbaColor::new(0.98, 0.28, 0.40, 1.0), "Vermelho"),
        ("●", RgbaColor::new(1.00, 0.72, 0.05, 1.0), "Âmbar"),
        ("●", RgbaColor::new(0.18, 0.80, 0.65, 1.0), "Verde"),
        ("●", RgbaColor::new(0.97, 0.98, 1.00, 1.0), "Branco"),
    ];
    for (_, col, tip) in palette {
        let da = DrawingArea::new();
        da.set_content_width(16);
        da.set_content_height(16);
        da.set_draw_func(move |_, cr, w, h| {
            cr.new_path();
            cr.arc(w as f64 * 0.5, h as f64 * 0.5, 6.5, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(col.r, col.g, col.b);
            let _ = cr.fill();
        });
        let b = Button::new();
        b.set_child(Some(&da));
        b.add_css_class("shot-tool");
        b.set_tooltip_text(Some(tip));
        let active_color = Rc::clone(&active_color);
        b.connect_clicked(move |_| {
            active_color.set(col);
        });
        actions_target.append(&b);
    }

    // Width toggle S/M/L
    let btn_size = Button::with_label("M");
    btn_size.add_css_class("shot-tool");
    btn_size.set_tooltip_text(Some("Espessura do traço (S / M / L)"));
    {
        let stroke_width = Rc::clone(&stroke_width);
        let btn_ref = btn_size.clone();
        btn_size.connect_clicked(move |_| {
            let cur = stroke_width.get();
            let (next, lbl) = if cur < 3.0 {
                (4.0, "M")
            } else if cur < 6.0 {
                (7.5, "L")
            } else {
                (2.2, "S")
            };
            stroke_width.set(next);
            btn_ref.set_label(lbl);
        });
    }
    actions_target.append(&btn_size);

    let btn_undo = Button::with_label("↶");
    btn_undo.add_css_class("shot-tool");
    btn_undo.set_tooltip_text(Some("Desfazer (Ctrl+Z)"));
    let btn_redo = Button::with_label("↷");
    btn_redo.add_css_class("shot-tool");
    btn_redo.set_tooltip_text(Some("Refazer (Ctrl+Y)"));
    let btn_pin = Button::with_label("📌 Pin");
    btn_pin.add_css_class("shot-tool");
    let btn_save = Button::with_label("💾 Salvar");
    btn_save.add_css_class("shot-tool");
    let btn_copy = Button::with_label("📋 Copiar");
    btn_copy.add_css_class("shot-primary");

    for b in [&btn_undo, &btn_redo, &btn_pin, &btn_save, &btn_copy] {
        actions_target.append(b);
    }

    // Canvas
    let canvas_area = DrawingArea::new();
    canvas_area.set_hexpand(true);
    canvas_area.set_vexpand(true);
    canvas_area.set_cursor_from_name(Some("crosshair"));

    // Status bar
    let status_lbl = Label::new(Some(&format!(
        "{}×{} px  •  Ctrl+C copiar  •  Ctrl+S salvar  •  Ctrl+P fixar  •  Ctrl+Z desfazer  •  Esc fechar",
        frame.width, frame.height
    )));
    status_lbl.add_css_class("shot-status");
    status_lbl.set_halign(Align::Start);

    if shot_layout == "minimal" {
        status_lbl.set_visible(false);
    }

    match shot_layout.as_str() {
        "bottom" | "bottom-pill" => {
            root.append(&canvas_area);
            root.append(&toolbar);
            root.append(&status_lbl);
        }
        "rail" => {
            let right_col = GtkBox::new(Orientation::Vertical, 6);
            right_col.set_hexpand(true);
            right_col.set_vexpand(true);
            right_col.append(&canvas_area);
            right_col.append(&status_lbl);
            root.append(&toolbar);
            root.append(&right_col);
        }
        "rail-right" => {
            let left_col = GtkBox::new(Orientation::Vertical, 6);
            left_col.set_hexpand(true);
            left_col.set_vexpand(true);
            left_col.append(&canvas_area);
            left_col.append(&status_lbl);
            root.append(&left_col);
            root.append(&toolbar);
        }
        "studio-split" => {
            let right_col = GtkBox::new(Orientation::Vertical, 6);
            right_col.set_hexpand(true);
            right_col.set_vexpand(true);
            right_col.append(&action_bar);
            right_col.append(&canvas_area);
            right_col.append(&status_lbl);
            root.append(&toolbar);
            root.append(&right_col);
        }
        "flipped-studio" => {
            let left_col = GtkBox::new(Orientation::Vertical, 6);
            left_col.set_hexpand(true);
            left_col.set_vexpand(true);
            left_col.append(&canvas_area);
            left_col.append(&action_bar);
            left_col.append(&status_lbl);
            root.append(&left_col);
            root.append(&toolbar);
        }
        _ => {
            root.append(&toolbar);
            root.append(&canvas_area);
            root.append(&status_lbl);
        }
    }

    win.set_child(Some(&root));

    // Wire tool button active states
    let tool_buttons_rc = Rc::new(tool_buttons);
    let select_tool: Rc<dyn Fn(Tool)> = {
        let active_tool = Rc::clone(&active_tool);
        let tool_buttons_rc = Rc::clone(&tool_buttons_rc);
        let text_entry = text_entry.clone();
        Rc::new(move |t: Tool| {
            active_tool.set(t);
            for (bt, btn) in tool_buttons_rc.iter() {
                if *bt == t {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }
            text_entry.set_visible(t == Tool::Text);
            if t == Tool::Text {
                text_entry.grab_focus();
            }
        })
    };
    for (t, btn) in tool_buttons_rc.iter() {
        let sel = Rc::clone(&select_tool);
        let t = *t;
        btn.connect_clicked(move |_| sel(t));
    }

    // Transform helper between widget space and native image pixels
    let widget_to_img = {
        let frame = Rc::clone(&frame);
        let canvas_area = canvas_area.clone();
        Rc::new(move |wx: f64, wy: f64| -> (f64, f64) {
            let aw = canvas_area.width().max(1) as f64;
            let ah = canvas_area.height().max(1) as f64;
            let fw = frame.width as f64;
            let fh = frame.height as f64;
            let scale = (aw / fw).min(ah / fh).min(1.0);
            let dw = fw * scale;
            let dh = fh * scale;
            let ox = (aw - dw) * 0.5;
            let oy = (ah - dh) * 0.5;
            (
                ((wx - ox) / scale).clamp(0.0, fw),
                ((wy - oy) / scale).clamp(0.0, fh),
            )
        })
    };

    // Render loop
    {
        let frame = Rc::clone(&frame);
        let base_surf = Rc::clone(&base_surf);
        let annotations = Rc::clone(&annotations);
        let live_preview = Rc::clone(&live_preview);
        canvas_area.set_draw_func(move |_, cr, w, h| {
            let aw = w.max(1) as f64;
            let ah = h.max(1) as f64;
            let fw = frame.width as f64;
            let fh = frame.height as f64;
            let scale = (aw / fw).min(ah / fh).min(1.0);
            let dw = fw * scale;
            let dh = fh * scale;
            let ox = (aw - dw) * 0.5;
            let oy = (ah - dh) * 0.5;

            cr.set_source_rgba(0.04, 0.05, 0.07, 0.55);
            cr.new_path();
            cr.rectangle(0.0, 0.0, aw, ah);
            let _ = cr.fill();

            let _ = cr.save();
            cr.translate(ox, oy);
            cr.scale(scale, scale);
            canvas::render_annotated(
                cr,
                &base_surf,
                &frame,
                &annotations.borrow(),
                live_preview.borrow().as_ref(),
            );
            let _ = cr.restore();
        });
    }

    // Drawing gestures
    let drag_origin = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
    let drag = GestureDrag::new();
    {
        let widget_to_img = Rc::clone(&widget_to_img);
        let drag_origin = Rc::clone(&drag_origin);
        let active_tool = Rc::clone(&active_tool);
        let active_color = Rc::clone(&active_color);
        let stroke_width = Rc::clone(&stroke_width);
        let annotations = Rc::clone(&annotations);
        let redo_stack = Rc::clone(&redo_stack);
        let live_preview = Rc::clone(&live_preview);
        let step_counter = Rc::clone(&step_counter);
        let text_entry = text_entry.clone();
        let canvas_area = canvas_area.clone();

        drag.connect_drag_begin(move |_, wx, wy| {
            let (ix, iy) = widget_to_img(wx, wy);
            drag_origin.set((wx, wy));
            let col = active_color.get();
            let sw = stroke_width.get();
            match active_tool.get() {
                Tool::Step => {
                    let n = step_counter.get();
                    step_counter.set(n + 1);
                    annotations.borrow_mut().push(Annotation::Step {
                        x: ix,
                        y: iy,
                        number: n,
                        color: col,
                        radius: (sw * 3.4).max(14.0),
                    });
                    redo_stack.borrow_mut().clear();
                    canvas_area.queue_draw();
                }
                Tool::Text => {
                    let txt = text_entry.text().trim().to_string();
                    if !txt.is_empty() {
                        annotations.borrow_mut().push(Annotation::Text {
                            x: ix,
                            y: iy,
                            text: txt,
                            color: col,
                            size: (sw * 4.5).max(18.0),
                        });
                        redo_stack.borrow_mut().clear();
                        canvas_area.queue_draw();
                    }
                }
                Tool::Freehand | Tool::Highlight => {
                    *live_preview.borrow_mut() = Some(Annotation::Freehand {
                        points: vec![(ix, iy)],
                        color: col,
                        width: sw,
                        highlight: active_tool.get() == Tool::Highlight,
                    });
                }
                Tool::Arrow => {
                    *live_preview.borrow_mut() = Some(Annotation::Arrow {
                        x0: ix,
                        y0: iy,
                        x1: ix,
                        y1: iy,
                        color: col,
                        width: sw,
                    });
                }
                Tool::Rect => {
                    *live_preview.borrow_mut() = Some(Annotation::Rect {
                        x0: ix,
                        y0: iy,
                        x1: ix,
                        y1: iy,
                        color: col,
                        width: sw,
                    });
                }
                Tool::Ellipse => {
                    *live_preview.borrow_mut() = Some(Annotation::Ellipse {
                        x0: ix,
                        y0: iy,
                        x1: ix,
                        y1: iy,
                        color: col,
                        width: sw,
                    });
                }
                Tool::Blur => {
                    *live_preview.borrow_mut() = Some(Annotation::Blur {
                        x0: ix,
                        y0: iy,
                        x1: ix,
                        y1: iy,
                        block_size: (sw * 3.0) as u32 + 6,
                    });
                }
            }
        });
    }
    {
        let widget_to_img = Rc::clone(&widget_to_img);
        let drag_origin = Rc::clone(&drag_origin);
        let live_preview = Rc::clone(&live_preview);
        let canvas_area = canvas_area.clone();

        drag.connect_drag_update(move |_, ox, oy| {
            let (sx, sy) = drag_origin.get();
            let (ix, iy) = widget_to_img(sx + ox, sy + oy);
            if let Some(prev) = live_preview.borrow_mut().as_mut() {
                match prev {
                    Annotation::Arrow { x1, y1, .. }
                    | Annotation::Rect { x1, y1, .. }
                    | Annotation::Ellipse { x1, y1, .. }
                    | Annotation::Blur { x1, y1, .. } => {
                        *x1 = ix;
                        *y1 = iy;
                    }
                    Annotation::Freehand { points, .. } => {
                        points.push((ix, iy));
                    }
                    _ => {}
                }
                canvas_area.queue_draw();
            }
        });
    }
    {
        let annotations = Rc::clone(&annotations);
        let redo_stack = Rc::clone(&redo_stack);
        let live_preview = Rc::clone(&live_preview);
        let canvas_area = canvas_area.clone();
        drag.connect_drag_end(move |_, _, _| {
            if let Some(ann) = live_preview.borrow_mut().take() {
                annotations.borrow_mut().push(ann);
                redo_stack.borrow_mut().clear();
                canvas_area.queue_draw();
            }
        });
    }
    canvas_area.add_controller(drag);

    // Undo / Redo / Copy / Save / Pin actions
    let do_undo: Rc<dyn Fn()> = {
        let annotations = Rc::clone(&annotations);
        let redo_stack = Rc::clone(&redo_stack);
        let canvas_area = canvas_area.clone();
        Rc::new(move || {
            if let Some(last) = annotations.borrow_mut().pop() {
                redo_stack.borrow_mut().push(last);
                canvas_area.queue_draw();
            }
        })
    };
    let do_redo: Rc<dyn Fn()> = {
        let annotations = Rc::clone(&annotations);
        let redo_stack = Rc::clone(&redo_stack);
        let canvas_area = canvas_area.clone();
        Rc::new(move || {
            if let Some(item) = redo_stack.borrow_mut().pop() {
                annotations.borrow_mut().push(item);
                canvas_area.queue_draw();
            }
        })
    };
    let do_copy: Rc<dyn Fn()> = {
        let frame = Rc::clone(&frame);
        let annotations = Rc::clone(&annotations);
        let app = app.clone();
        Rc::new(move || {
            if let Ok(png) = canvas::export_png_bytes(&frame, &annotations.borrow()) {
                wl_copy_bytes("image/png", &png);
                notify("Soberano Shot", "Imagem anotada copiada para o clipboard!");
                app.quit();
            }
        })
    };
    let do_save: Rc<dyn Fn()> = {
        let frame = Rc::clone(&frame);
        let annotations = Rc::clone(&annotations);
        let status_lbl = status_lbl.clone();
        Rc::new(move || {
            if let Ok(png) = canvas::export_png_bytes(&frame, &annotations.borrow()) {
                let path = default_save_path();
                if fs::write(&path, &png).is_ok() {
                    let msg = format!("Salvo em {}", path.display());
                    status_lbl.set_text(&msg);
                    notify("Soberano Shot", &msg);
                }
            }
        })
    };
    let do_pin: Rc<dyn Fn()> = {
        let frame = Rc::clone(&frame);
        let annotations = Rc::clone(&annotations);
        let app = app.clone();
        Rc::new(move || {
            if let Ok(png) = canvas::export_png_bytes(&frame, &annotations.borrow()) {
                let pin_path =
                    PathBuf::from(format!("/tmp/soberano-shot-pin-{}.png", std::process::id()));
                if fs::write(&pin_path, &png).is_ok() {
                    if let Ok(exe) = env::current_exe() {
                        let _ = Command::new("setsid")
                            .arg("-f")
                            .arg(exe)
                            .arg("--pin")
                            .arg(&pin_path)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn();
                    }
                    app.quit();
                }
            }
        })
    };

    {
        let f = Rc::clone(&do_undo);
        btn_undo.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_redo);
        btn_redo.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_copy);
        btn_copy.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_save);
        btn_save.connect_clicked(move |_| f());
    }
    {
        let f = Rc::clone(&do_pin);
        btn_pin.connect_clicked(move |_| f());
    }

    // Editor hotkeys
    let keys = EventControllerKey::new();
    {
        let app = app.clone();
        let text_entry = text_entry.clone();
        let select_tool = Rc::clone(&select_tool);
        let do_undo = Rc::clone(&do_undo);
        let do_redo = Rc::clone(&do_redo);
        let do_copy = Rc::clone(&do_copy);
        let do_save = Rc::clone(&do_save);
        let do_pin = Rc::clone(&do_pin);

        keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            if key == gdk::Key::Escape {
                app.quit();
                return glib::Propagation::Stop;
            }
            if ctrl {
                match key {
                    gdk::Key::z | gdk::Key::Z => {
                        do_undo();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::y | gdk::Key::Y => {
                        do_redo();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::c | gdk::Key::C => {
                        do_copy();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::s | gdk::Key::S => {
                        do_save();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::p | gdk::Key::P => {
                        do_pin();
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            if !text_entry.has_focus() {
                match key {
                    gdk::Key::a | gdk::Key::A => select_tool(Tool::Arrow),
                    gdk::Key::r | gdk::Key::R => select_tool(Tool::Rect),
                    gdk::Key::e | gdk::Key::E => select_tool(Tool::Ellipse),
                    gdk::Key::d | gdk::Key::D => select_tool(Tool::Freehand),
                    gdk::Key::h | gdk::Key::H => select_tool(Tool::Highlight),
                    gdk::Key::b | gdk::Key::B => select_tool(Tool::Blur),
                    gdk::Key::n | gdk::Key::N => select_tool(Tool::Step),
                    gdk::Key::t | gdk::Key::T => select_tool(Tool::Text),
                    _ => return glib::Propagation::Proceed,
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(keys);

    win.present();
}

/// Borderless floating pinned image window with scroll-wheel zoom.
fn open_pin_window(app: &Application, path: &PathBuf) {
    let Ok(pixbuf) = gdk_pixbuf::Pixbuf::from_file(path) else {
        eprintln!("Não foi possível abrir imagem: {}", path.display());
        app.quit();
        return;
    };
    let orig_w = pixbuf.width().max(64);
    let orig_h = pixbuf.height().max(64);
    let tex = gdk::Texture::for_pixbuf(&pixbuf);

    let win = Window::builder()
        .application(app)
        .title("Soberano Pin")
        .decorated(false)
        .default_width(orig_w.min(960))
        .default_height(orig_h.min(720))
        .build();
    win.add_css_class("shot-pin-frame");

    let pic = Picture::for_paintable(&tex);
    pic.set_can_shrink(true);
    pic.set_hexpand(true);
    pic.set_vexpand(true);

    let zoom = Rc::new(Cell::new(1.0_f64));
    let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
    {
        let zoom = Rc::clone(&zoom);
        let win_ref = win.clone();
        scroll.connect_scroll(move |_, _, dy| {
            let factor = if dy < 0.0 { 1.1 } else { 0.9 };
            let next = (zoom.get() * factor).clamp(0.25, 3.0);
            zoom.set(next);
            win_ref.set_default_size(
                ((orig_w as f64 * next).round() as i32).max(120),
                ((orig_h as f64 * next).round() as i32).max(90),
            );
            glib::Propagation::Stop
        });
    }
    pic.add_controller(scroll);

    let keys = EventControllerKey::new();
    {
        let app = app.clone();
        let path_c = path.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            if key == gdk::Key::Escape || key == gdk::Key::q || key == gdk::Key::Q {
                app.quit();
                return glib::Propagation::Stop;
            }
            if ctrl && (key == gdk::Key::c || key == gdk::Key::C) {
                if let Ok(bytes) = fs::read(&path_c) {
                    wl_copy_bytes("image/png", &bytes);
                    notify("Soberano Pin", "Imagem copiada para o clipboard!");
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    win.add_controller(keys);

    win.set_child(Some(&pic));
    win.present();
}

fn draw_pill(cr: &cairo::Context, x: f64, y: f64, text: &str, ar: f64, ag: f64, ab: f64) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(12.5);
    if let Ok(ext) = cr.text_extents(text) {
        let w = ext.width() + 20.0;
        let h = 24.0;
        cr.set_source_rgba(0.06, 0.07, 0.10, 0.86);
        cr.new_path();
        cr.rectangle(x, y, w, h);
        let _ = cr.fill();

        cr.set_source_rgba(ar, ag, ab, 0.90);
        cr.set_line_width(1.2);
        cr.new_path();
        cr.rectangle(x, y, w, h);
        let _ = cr.stroke();

        cr.set_source_rgb(0.95, 0.97, 1.0);
        cr.move_to(x + 10.0, y + 16.5);
        let _ = cr.show_text(text);
        cr.new_path();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_loupe(
    cr: &cairo::Context,
    frame: &CapturedFrame,
    cx: f64,
    cy: f64,
    wf: f64,
    hf: f64,
    px: u32,
    py: u32,
    grid: i32,
    ar: f64,
    ag: f64,
    ab: f64,
    detailed_color: bool,
) {
    let cell = 11.0;
    let box_sz = grid as f64 * cell;
    let info_h = if detailed_color { 56.0 } else { 24.0 };
    let total_h = box_sz + info_h;

    let lx = if cx + 24.0 + box_sz > wf - 8.0 {
        (cx - 24.0 - box_sz).max(8.0)
    } else {
        cx + 24.0
    };
    let ly = if cy + 24.0 + total_h > hf - 8.0 {
        (cy - 24.0 - total_h).max(8.0)
    } else {
        cy + 24.0
    };

    // Panel housing
    cr.set_source_rgba(0.06, 0.07, 0.10, 0.92);
    cr.new_path();
    cr.rectangle(lx - 4.0, ly - 4.0, box_sz + 8.0, total_h + 8.0);
    let _ = cr.fill();

    let half = grid / 2;
    for gy in 0..grid {
        for gx in 0..grid {
            let sx = (px as i32 + gx - half).clamp(0, frame.width as i32 - 1) as u32;
            let sy = (py as i32 + gy - half).clamp(0, frame.height as i32 - 1) as u32;
            let [r, g, b, _] = frame.pixel_rgba(sx, sy);
            cr.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
            cr.new_path();
            cr.rectangle(lx + gx as f64 * cell, ly + gy as f64 * cell, cell, cell);
            let _ = cr.fill();
        }
    }

    // Center crosshair pixel box
    cr.set_source_rgba(ar, ag, ab, 1.0);
    cr.set_line_width(1.6);
    cr.new_path();
    cr.rectangle(
        lx + half as f64 * cell,
        ly + half as f64 * cell,
        cell,
        cell,
    );
    let _ = cr.stroke();

    // Outer accent border
    cr.set_source_rgba(ar, ag, ab, 0.90);
    cr.set_line_width(1.5);
    cr.new_path();
    cr.rectangle(lx - 4.0, ly - 4.0, box_sz + 8.0, total_h + 8.0);
    let _ = cr.stroke();

    let [r, g, b, _] = frame.pixel_rgba(px, py);
    let hex = canvas::rgb_to_hex(r, g, b);

    cr.select_font_face("Monospace", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(11.5);

    if detailed_color {
        let (h, s, l) = canvas::rgb_to_hsl(r, g, b);
        cr.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        cr.new_path();
        cr.rectangle(lx + 2.0, ly + box_sz + 6.0, 22.0, 22.0);
        let _ = cr.fill();

        cr.set_source_rgb(0.95, 0.97, 1.0);
        cr.move_to(lx + 30.0, ly + box_sz + 18.0);
        let _ = cr.show_text(&hex);
        cr.new_path();

        cr.set_font_size(10.0);
        cr.set_source_rgba(0.84, 0.88, 0.94, 0.9);
        cr.move_to(lx + 2.0, ly + box_sz + 39.0);
        let _ = cr.show_text(&format!("rgb({r},{g},{b})"));
        cr.new_path();
        cr.move_to(lx + 2.0, ly + box_sz + 52.0);
        let _ = cr.show_text(&format!("hsl({h},{s}%,{l}%)"));
        cr.new_path();
    } else {
        cr.set_source_rgb(0.95, 0.97, 1.0);
        cr.move_to(lx + 4.0, ly + box_sz + 17.0);
        let _ = cr.show_text(&format!("{px},{py}  {hex}"));
        cr.new_path();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_modes() {
        assert_eq!(
            parse_args(["soberano-shot-rs".into(), "--pick".into()])
                .unwrap()
                .unwrap()
                .mode,
            ShotMode::PickColor
        );
        assert_eq!(
            parse_args([
                "soberano-shot-rs".into(),
                "--output".into(),
                "/tmp/a.png".into()
            ])
            .unwrap()
            .unwrap()
            .mode,
            ShotMode::SaveOutput(PathBuf::from("/tmp/a.png"))
        );
    }
}
