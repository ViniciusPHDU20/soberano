use crate::config::{BigPictureConfig, BigPictureLayout, HeroBackdropMood, IntroMode};
use crate::console_mode::{
    dedicated_session_status, exit_dedicated_session, install_dedicated_session_via_pkexec,
    list_heavy_background_apps, remove_dedicated_session_via_pkexec, terminate_background_app,
    ConsoleModeGuard, DedicatedSessionStatus,
};
use crate::gamepad::{
    spawn_gamepad_listener, ControllerInfo, GamepadEvent, GamepadHandle, PadAction,
};
use crate::intro::{make_beastie_emblem, ConsoleIntro};
use crate::steam::{
    discard_paused_staging, fetch_storage_snapshot, format_bytes, format_playtime, format_speed,
    launch_steam_game, logout_steam_account, open_game_folder, scan_steam_library_with_backend,
    spawn_fetch_art_stream, spawn_install_stream, spawn_qr_auth_stream, spawn_storage_move_stream,
    storage_add_library, storage_clean_cache, storage_mount_partition, storage_remove_library,
    uninstall_steam_game_headless, verify_steam_game_headless, GamePlatform, InstallEvent,
    InstallHandle, MoveEvent, QrAuthEvent, QrAuthHandle, SteamDrive, SteamGame, SteamSnapshot,
    StorageDriveDetail, StorageSnapshot,
};
use crate::style::{build_css, material_index, theme_fingerprint, CONSOLE_MATERIALS};
use crate::switcher::{
    cleanup_control_socket, close_window as hypr_close_window, discover_companion_tools,
    focus_or_launch_companion, focus_window as hypr_focus_window,
    focus_workspace as hypr_focus_workspace, move_window_to_workspace, query_switcher_snapshot,
    spawn_control_socket_listener, AppCategory, SwitcherSnapshot,
};
use crate::system::{
    open_audio_manager, open_theme_manager, play_ui_sound, read_telemetry, run_power_action,
    set_power_profile, set_volume_pct, toggle_mute, TelemetrySnapshot,
};
use crate::widgets::{
    make_layout_schematic, make_material_swatch, make_segmented_storage_bar, FillMeter, QrCanvas,
};
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf, gio, glib, Align, Application, ApplicationWindow, Box as GtkBox, Button,
    ContentFit, CssProvider, DropDown, Entry, EventControllerKey, FlowBox, GestureClick, Grid,
    Label, Orientation, Overflow, Overlay, Picture, Scale, ScrolledWindow, SelectionMode, Stack,
    StringList, Switch, Window,
};
use soberano_theme_style::{ThemeUiStyle, THEME_COUNT};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const INITIAL_VISIBLE_TILES: usize = 60;
const VISIBLE_TILES_STEP: usize = 60;

const APP_ID: &str = "org.soberano.bigpicture";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartDrawer {
    None,
    QuickAccess,
    Customize,
}

#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub windowed: bool,
    pub no_console_mode: bool,
    pub dedicated_session: bool,
    pub force_intro: bool,
    pub layout_override: Option<BigPictureLayout>,
    pub material_override: Option<String>,
    pub start_tab: Option<String>,
    pub open_qr_login: bool,
    pub open_storage_manager: bool,
    pub open_switcher: bool,
    pub start_drawer: StartDrawer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LibraryTab {
    All,
    Installed,
    Cloud,
    Recent,
    Favorites,
    Proton,
    Native,
}

impl LibraryTab {
    const ALL: &'static [LibraryTab] = &[
        Self::All,
        Self::Installed,
        Self::Cloud,
        Self::Recent,
        Self::Favorites,
        Self::Proton,
        Self::Native,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::Installed => "Instalados",
            Self::Cloud => "Nuvem",
            Self::Recent => "Recentes",
            Self::Favorites => "Favoritos",
            Self::Proton => "Proton",
            Self::Native => "Nativos",
        }
    }

    fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "instalados" | "installed" => Self::Installed,
            "nuvem" | "cloud" => Self::Cloud,
            "recentes" | "recent" => Self::Recent,
            "favoritos" | "favorites" | "fav" => Self::Favorites,
            "proton" | "windows" => Self::Proton,
            "nativos" | "native" | "linux" => Self::Native,
            _ => Self::All,
        }
    }
}

struct ActiveDownload {
    app_id: u32,
    game_name: String,
    drive: Option<PathBuf>,
    percent: f64,
    bytes_done: u64,
    bytes_total: u64,
    is_move: bool,
    handle: InstallHandle,
}

#[derive(Clone)]
struct PausedDownload {
    app_id: u32,
    game_name: String,
    drive: Option<PathBuf>,
    percent: f64,
    bytes_done: u64,
    bytes_total: u64,
}

struct AppState {
    window: ApplicationWindow,
    css_provider: CssProvider,
    cfg: RefCell<BigPictureConfig>,
    snapshot: RefCell<SteamSnapshot>,
    library_loading: Cell<bool>,
    online_sync_running: Cell<bool>,
    active_tab: RefCell<LibraryTab>,
    search_query: RefCell<String>,
    display_limit: Cell<usize>,
    filtered_ids: RefCell<Vec<u32>>,
    selected_idx: RefCell<usize>,
    tile_buttons: RefCell<Vec<(u32, Button)>>,
    tile_overlays: RefCell<HashMap<u32, (Overlay, i32, i32, bool)>>,
    art_fetch_in_flight: RefCell<HashSet<u32>>,
    texture_cache: RefCell<HashMap<(PathBuf, i32, i32, bool), gdk::Texture>>,
    last_theme_fp: RefCell<u64>,
    console_guard: RefCell<ConsoleModeGuard>,
    active_download: RefCell<Option<ActiveDownload>>,
    paused_download: RefCell<Option<PausedDownload>>,
    qr_handle: RefCell<Option<QrAuthHandle>>,
    pending_install_after_login: Cell<Option<u32>>,
    // Full-viewport backdrop
    bg_hero_picture: Picture,
    // Floating header widgets
    tab_buttons: Vec<(LibraryTab, Button)>,
    search_entry: Entry,
    lbl_console_badge: Label,
    lbl_controller: Label,
    lbl_gpu_mini: Label,
    lbl_power_mini: Label,
    lbl_vol_mini: Label,
    lbl_clock: Label,
    btn_account: Button,
    // Hero foreground block (switches cleanly between tall Cinema and compact Showcase/Grid/Shelf!)
    hero_spacer: GtkBox,
    hero_kicker: Label,
    hero_logo: Picture,
    hero_title: Label,
    hero_meta_box: GtkBox,
    btn_play: Button,
    btn_fav: Button,
    btn_details: Button,
    btn_folder: Button,
    // Integrated live CDN Download progress bar (0 external windows)
    dl_banner: GtkBox,
    dl_title_lbl: Label,
    dl_meta_lbl: Label,
    dl_status_lbl: Label,
    dl_meter: FillMeter,
    btn_dl_pause: Button,
    btn_dl_drive: Button,
    btn_dl_cancel: Button,
    // Library stage
    library_scroll: ScrolledWindow,
    library_host: GtkBox,
    active_hscroll: RefCell<Option<ScrolledWindow>>,
    // Dim backdrop + slide-over drawer
    dim_scrim: GtkBox,
    drawer_box: GtkBox,
    drawer_stack: Stack,
    drawer_tab_qa: Button,
    drawer_tab_ui: Button,
    // Quick Access meters, Steam Account & Console Pure Mode controls
    qa_account_lbl: Label,
    qa_account_btn: Button,
    qa_sync_btn: Button,
    qa_console_lbl: Label,
    qa_sess_lbl: Label,
    qa_sess_btn: Button,
    qa_heavy_apps_box: GtkBox,
    cpu_meter: FillMeter,
    ram_meter: FillMeter,
    gpu_meter: FillMeter,
    lbl_cpu_val: Label,
    lbl_ram_val: Label,
    lbl_gpu_val: Label,
    qa_drives_box: GtkBox,
    qa_vol_scale: Scale,
    qa_vol_lbl: Label,
    updating_vol_slider: Cell<bool>,
    qa_power_btns: Vec<(&'static str, Button)>,
    // Visual drawer controls
    layout_btns: Vec<(BigPictureLayout, Button)>,
    mat_btns: Vec<(&'static str, Button)>,
    swatch_areas: Vec<gtk4::DrawingArea>,
    // Centered Modals: Details, Keybinds, Steam Guard QR Auth, SSD Drive Picker & Storage Manager
    details_backdrop: GtkBox,
    details_body: GtkBox,
    keys_backdrop: GtkBox,
    qr_backdrop: GtkBox,
    qr_canvas: QrCanvas,
    qr_status_lbl: Label,
    drive_backdrop: GtkBox,
    drive_body: GtkBox,
    storage_backdrop: GtkBox,
    storage_body: GtkBox,
    storage_snapshot: RefCell<Option<StorageSnapshot>>,
    storage_selected_tab: RefCell<usize>,
    switcher_backdrop: GtkBox,
    switcher_body: GtkBox,
    switcher_snapshot: RefCell<SwitcherSnapshot>,
    switcher_space_filter: Cell<Option<i64>>,
    // Full-viewport 60 FPS Console Boot Intro overlay
    console_intro: ConsoleIntro,
    // Footer toast
    toast_lbl: Label,
    // Keep gamepad listener thread alive
    _gamepad_guard: RefCell<Option<GamepadHandle>>,
}

pub fn run_gui(opts: LaunchOptions) -> i32 {
    let app = Application::builder().application_id(APP_ID).build();
    let opts_rc = Rc::new(opts);
    app.connect_activate(move |app| build_ui(app, (*opts_rc).clone()));
    app.run_with_args::<&str>(&[]).get() as i32
}

/// Standalone floating keybinds HUD (`soberano-bigpicture-rs --keys`) bound to
/// `Super + K` / `Super + H` inside the 0%-Desktop Dedicated Console Session so
/// players can consult shortcuts and trigger quick actions even over a running game.
pub fn run_keys_hud() -> i32 {
    let app = Application::builder()
        .application_id("org.soberano.bigpicture.keys")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(build_keys_hud_window);
    app.run_with_args::<&str>(&[]).get() as i32
}

fn build_keys_hud_window(app: &Application) {
    let cfg = BigPictureConfig::load();
    let dedicated = std::env::var("SOBERANO_BIGPICTURE_SESSION").as_deref() == Ok("1");
    let css_provider = CssProvider::new();
    css_provider.load_from_string(&build_css(&cfg));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Atalhos — Soberano Big Picture")
        .default_width(860)
        .default_height(520)
        .resizable(false)
        .build();
    window.add_css_class("bp-window");

    let w_close = window.clone();
    let card = build_keybinds_card(dedicated, true, move || w_close.close());
    card.set_margin_top(14);
    card.set_margin_bottom(14);
    card.set_margin_start(14);
    card.set_margin_end(14);
    window.set_child(Some(&card));

    let key_ctl = EventControllerKey::new();
    key_ctl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let w_esc = window.clone();
    let card_k = card.clone();
    key_ctl.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Escape
            | gdk::Key::q
            | gdk::Key::Q
            | gdk::Key::h
            | gdk::Key::H
            | gdk::Key::question => {
                w_esc.close();
                glib::Propagation::Stop
            }
            gdk::Key::Left | gdk::Key::Up => {
                step_container_focus(&w_esc, card_k.upcast_ref(), -1);
                glib::Propagation::Stop
            }
            gdk::Key::Right | gdk::Key::Down => {
                step_container_focus(&w_esc, card_k.upcast_ref(), 1);
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                if !activate_focused_control(&w_esc, card_k.upcast_ref()) {
                    w_esc.close();
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    window.add_controller(key_ctl);

    // Full evdev gamepad support inside the standalone --keys HUD as well!
    let (pad_tx, pad_rx) = mpsc::channel::<GamepadEvent>();
    let pad_guard = Rc::new(RefCell::new(Some(spawn_gamepad_listener(pad_tx))));
    {
        let w_pad = window.clone();
        let card_pad = card.clone();
        let guard_keep = Rc::clone(&pad_guard);
        glib::timeout_add_local(Duration::from_millis(24), move || {
            if !w_pad.is_visible() {
                *guard_keep.borrow_mut() = None;
                return glib::ControlFlow::Break;
            }
            while let Ok(ev) = pad_rx.try_recv() {
                if !w_pad.is_active() {
                    continue;
                }
                if let GamepadEvent::Action(act) = ev {
                    match act {
                        PadAction::Back | PadAction::Shortcuts => w_pad.close(),
                        PadAction::Left | PadAction::Up => {
                            step_container_focus(&w_pad, card_pad.upcast_ref(), -1);
                        }
                        PadAction::Right | PadAction::Down => {
                            step_container_focus(&w_pad, card_pad.upcast_ref(), 1);
                        }
                        PadAction::Confirm => {
                            if !activate_focused_control(&w_pad, card_pad.upcast_ref()) {
                                w_pad.close();
                            }
                        }
                        _ => {}
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }
    {
        let guard_drop = Rc::clone(&pad_guard);
        window.connect_close_request(move |_| {
            *guard_drop.borrow_mut() = None;
            glib::Propagation::Proceed
        });
    }

    focus_first_control(&window, card.upcast_ref());
    window.present();
}

enum StartupMsg {
    Status(&'static str),
    Done(SteamSnapshot, TelemetrySnapshot),
}

fn build_ui(app: &Application, opts: LaunchOptions) {
    let mut cfg = BigPictureConfig::load();
    if let Some(l) = opts.layout_override {
        cfg.layout = l;
    }
    if let Some(ref m) = opts.material_override {
        cfg.material = m.clone();
    }

    // Engage Console Pure Mode automatically when enabled (stops desktop bar, HUD,
    // wallpaper daemon and Hyprland blur/shadows/shaders; restores everything on exit).
    let guard = if opts.dedicated_session {
        ConsoleModeGuard::engage(true)
    } else if !opts.no_console_mode && cfg.console_pure_mode {
        ConsoleModeGuard::engage(false)
    } else {
        ConsoleModeGuard::inactive(false)
    };

    let css_provider = CssProvider::new();
    css_provider.load_from_string(&build_css(&cfg));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    // Start empty so the window and 60 FPS Beastie boot intro present immediately
    // while Steam library scanning and initial PipeWire/GPU telemetry run off-thread.
    let snapshot = SteamSnapshot::default();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Big Picture")
        .default_width(1480)
        .default_height(880)
        .build();
    window.add_css_class("bp-window");
    if (cfg.start_fullscreen && !opts.windowed) || opts.dedicated_session {
        window.fullscreen();
    }

    // ── Root Full-Viewport Overlay ──────────────────────────────────────────
    let root_overlay = Overlay::new();
    root_overlay.set_hexpand(true);
    root_overlay.set_vexpand(true);

    // Layer 0: Full-bleed Hero Artwork Canvas
    let bg_hero_picture = Picture::new();
    bg_hero_picture.set_content_fit(ContentFit::Cover);
    bg_hero_picture.set_can_shrink(true);
    bg_hero_picture.set_hexpand(true);
    bg_hero_picture.set_vexpand(true);
    root_overlay.set_child(Some(&bg_hero_picture));

    // Layer 1 & 2: Seamless cinematic vertical + horizontal Matugen scrims
    let scrim_v = GtkBox::new(Orientation::Vertical, 0);
    scrim_v.add_css_class("bp-canvas-scrim-v");
    scrim_v.set_hexpand(true);
    scrim_v.set_vexpand(true);
    root_overlay.add_overlay(&scrim_v);

    let scrim_h = GtkBox::new(Orientation::Horizontal, 0);
    scrim_h.add_css_class("bp-canvas-scrim-h");
    scrim_h.set_hexpand(true);
    scrim_h.set_vexpand(true);
    root_overlay.add_overlay(&scrim_h);

    // Layer 3: Subtle Material / Soberano Texture Overlay
    let tex_layer = GtkBox::new(Orientation::Vertical, 0);
    tex_layer.add_css_class("bp-texture-layer");
    tex_layer.set_hexpand(true);
    tex_layer.set_vexpand(true);
    root_overlay.add_overlay(&tex_layer);

    // Layer 4: Foreground Interactive Console Layout
    let fg_root = GtkBox::new(Orientation::Vertical, 0);
    fg_root.set_hexpand(true);
    fg_root.set_vexpand(true);

    // ── Floating Minimalist Top Header ──────────────────────────────────────
    let topbar = GtkBox::new(Orientation::Horizontal, 14);
    topbar.add_css_class("bp-topbar");

    let brand_wrap = GtkBox::new(Orientation::Horizontal, 9);
    brand_wrap.set_valign(Align::Center);
    let brand_emblem = make_beastie_emblem(22);
    brand_emblem.set_valign(Align::Center);
    let brand = Label::new(Some("SOBERANO"));
    brand.add_css_class("bp-brand");
    brand_wrap.append(&brand_emblem);
    brand_wrap.append(&brand);
    topbar.append(&brand_wrap);

    let tabs_box = GtkBox::new(Orientation::Horizontal, 4);
    tabs_box.set_margin_start(10);
    let mut tab_buttons = Vec::new();
    for tab in LibraryTab::ALL {
        let btn = Button::with_label(tab.label());
        btn.add_css_class("bp-nav-tab");
        if *tab == LibraryTab::All {
            btn.add_css_class("active");
        }
        tabs_box.append(&btn);
        tab_buttons.push((*tab, btn));
    }
    topbar.append(&tabs_box);

    let btn_search_toggle = Button::with_label("⌕");
    btn_search_toggle.add_css_class("bp-chrome-btn");
    btn_search_toggle.set_tooltip_text(Some("Buscar jogo (/)"));
    let search_entry = Entry::new();
    search_entry.add_css_class("bp-search");
    search_entry.set_placeholder_text(Some("Filtrar biblioteca..."));
    search_entry.set_width_chars(20);
    search_entry.set_visible(false);
    topbar.append(&btn_search_toggle);
    topbar.append(&search_entry);

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    topbar.append(&spacer);

    let lbl_console_badge = Label::new(Some(if guard.is_dedicated() {
        "SESSÃO CONSOLE"
    } else {
        "CONSOLE PURO"
    }));
    lbl_console_badge.add_css_class("bp-meta-tag-accent");
    lbl_console_badge.set_valign(Align::Center);
    lbl_console_badge.set_visible(guard.is_active());
    topbar.append(&lbl_console_badge);

    let status_capsule = GtkBox::new(Orientation::Horizontal, 12);
    status_capsule.add_css_class("bp-status-capsule");
    status_capsule.set_valign(Align::Center);

    let lbl_controller = Label::new(Some("⌨"));
    lbl_controller.add_css_class("bp-status-item");
    let lbl_gpu_mini = Label::new(Some("GPU --°C"));
    lbl_gpu_mini.add_css_class("bp-status-item");
    let lbl_power_mini = Label::new(Some("BAL"));
    lbl_power_mini.add_css_class("bp-status-accent");
    let lbl_vol_mini = Label::new(Some("♪ --%"));
    lbl_vol_mini.add_css_class("bp-status-item");
    let lbl_clock = Label::new(Some("--:--"));
    lbl_clock.add_css_class("bp-clock");

    status_capsule.append(&lbl_controller);
    status_capsule.append(&lbl_gpu_mini);
    status_capsule.append(&lbl_power_mini);
    status_capsule.append(&lbl_vol_mini);
    status_capsule.append(&lbl_clock);

    let btn_account = Button::with_label("⬡ Entrar");
    btn_account.add_css_class("bp-account-btn");
    btn_account.set_tooltip_text(Some("Conectar conta Steam via QR Code para ver e baixar toda a biblioteca sem abrir o launcher"));

    let btn_open_switcher = Button::with_label("❖ Ativos");
    btn_open_switcher.add_css_class("bp-chrome-btn");
    btn_open_switcher.set_tooltip_text(Some("Alternador do Console — Jogos/Apps em execução e Espaços [F4 / Guide+LB]"));

    let btn_open_ui = Button::with_label("✦ Visual");
    btn_open_ui.add_css_class("bp-chrome-btn");
    btn_open_ui.set_tooltip_text(Some("Layouts, 12 Materiais e Tema [F2]"));
    let btn_open_qa = Button::with_label("☰ Sistema");
    btn_open_qa.add_css_class("bp-chrome-btn");
    btn_open_qa.set_tooltip_text(Some("Conta Steam, Console Puro, Energia, Áudio e Telemetria [F1]"));

    topbar.append(&status_capsule);
    topbar.append(&btn_account);
    topbar.append(&btn_open_switcher);
    topbar.append(&btn_open_ui);
    topbar.append(&btn_open_qa);
    fg_root.append(&topbar);

    // ── Center Stage (Explicit Spacer + Hero + Bounded Scrollable Catalog) ──
    let stage_col = GtkBox::new(Orientation::Vertical, 0);
    stage_col.set_vexpand(true);
    stage_col.set_hexpand(true);

    // Only expands in Cinema mode to float Hero softly above the single bottom carousel.
    // In Showcase/Grid/Shelf it collapses to 0 so the catalog gets 78-85% of the screen!
    let hero_spacer = GtkBox::new(Orientation::Vertical, 0);
    hero_spacer.set_vexpand(cfg.layout == BigPictureLayout::Cinema);
    stage_col.append(&hero_spacer);

    // Horizontal split inside Hero: Left = kicker + cropped logo/title + meta; Right = CTAs
    let hero_fg_box = GtkBox::new(Orientation::Horizontal, 24);
    hero_fg_box.set_valign(Align::Start);
    hero_fg_box.set_halign(Align::Fill);
    hero_fg_box.set_hexpand(true);
    hero_fg_box.set_vexpand(false);
    hero_fg_box.set_margin_start(44);
    hero_fg_box.set_margin_end(44);
    hero_fg_box.set_margin_top(10);
    hero_fg_box.set_margin_bottom(14);

    let hero_left = GtkBox::new(Orientation::Vertical, 6);
    hero_left.set_halign(Align::Start);
    hero_left.set_valign(Align::End);
    hero_left.set_hexpand(true);

    let hero_kicker = Label::new(Some("BIBLIOTECA STEAM"));
    hero_kicker.add_css_class("bp-hero-kicker");
    hero_kicker.set_halign(Align::Start);

    // Fixed compact box for tightly alpha-cropped game logo (NEVER expands vertically!)
    let hero_logo = Picture::new();
    hero_logo.set_content_fit(ContentFit::Contain);
    hero_logo.set_can_shrink(true);
    hero_logo.set_halign(Align::Start);
    hero_logo.set_valign(Align::Center);
    hero_logo.set_vexpand(false);
    hero_logo.set_hexpand(false);
    hero_logo.set_visible(false);

    let hero_title = Label::new(Some("Nenhum jogo Steam instalado"));
    hero_title.add_css_class("bp-hero-title");
    hero_title.set_halign(Align::Start);
    hero_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let hero_meta_box = GtkBox::new(Orientation::Horizontal, 8);
    hero_meta_box.set_halign(Align::Start);

    hero_left.append(&hero_kicker);
    hero_left.append(&hero_logo);
    hero_left.append(&hero_title);
    hero_left.append(&hero_meta_box);

    let hero_actions = GtkBox::new(Orientation::Horizontal, 10);
    hero_actions.set_valign(Align::End);
    hero_actions.set_halign(Align::End);
    let btn_play = Button::with_label("▶   JOGAR");
    btn_play.add_css_class("bp-play-btn");
    let btn_fav = Button::with_label("☆  Favoritar");
    btn_fav.add_css_class("bp-ghost-btn");
    let btn_details = Button::with_label("ⓘ  Detalhes");
    btn_details.add_css_class("bp-ghost-btn");
    let btn_folder = Button::with_label("Pasta");
    btn_folder.add_css_class("bp-ghost-btn");
    hero_actions.append(&btn_play);
    hero_actions.append(&btn_fav);
    hero_actions.append(&btn_details);
    hero_actions.append(&btn_folder);

    hero_fg_box.append(&hero_left);
    hero_fg_box.append(&hero_actions);
    stage_col.append(&hero_fg_box);

    // ── Integrated Live CDN Download HUD Banner (hidden when idle) ──────────
    let dl_banner = GtkBox::new(Orientation::Vertical, 6);
    dl_banner.add_css_class("bp-dl-banner");
    dl_banner.set_margin_start(44);
    dl_banner.set_margin_end(44);
    dl_banner.set_margin_bottom(10);
    dl_banner.set_visible(false);

    let dl_top = GtkBox::new(Orientation::Horizontal, 12);
    let dl_title_lbl = Label::new(Some("⬇ Baixando..."));
    dl_title_lbl.add_css_class("bp-swatch-title");
    dl_title_lbl.set_halign(Align::Start);
    dl_title_lbl.set_hexpand(true);
    let dl_meta_lbl = Label::new(Some("0%"));
    dl_meta_lbl.add_css_class("bp-meta-tag-accent");
    let btn_dl_pause = Button::with_label("⏸ Pausar");
    btn_dl_pause.add_css_class("bp-action-row");
    let btn_dl_drive = Button::with_label("⇄ Disco");
    btn_dl_drive.add_css_class("bp-action-row");
    btn_dl_drive.set_visible(false);
    let btn_dl_cancel = Button::with_label("✕ Cancelar");
    btn_dl_cancel.add_css_class("bp-danger-row");
    dl_top.append(&dl_title_lbl);
    dl_top.append(&dl_meta_lbl);
    dl_top.append(&btn_dl_pause);
    dl_top.append(&btn_dl_drive);
    dl_top.append(&btn_dl_cancel);

    let dl_meter = FillMeter::new(0.0);
    let dl_status_lbl = Label::new(Some("Conectando ao Steam CM..."));
    dl_status_lbl.add_css_class("bp-hint");
    dl_status_lbl.set_halign(Align::Start);
    dl_status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    dl_banner.append(&dl_top);
    dl_banner.append(&dl_meter.widget);
    dl_banner.append(&dl_status_lbl);
    stage_col.append(&dl_banner);

    let library_host = GtkBox::new(Orientation::Vertical, 14);
    library_host.set_margin_start(44);
    library_host.set_margin_end(44);
    library_host.set_margin_top(4);
    library_host.set_margin_bottom(14);

    let library_scroll = ScrolledWindow::builder()
        .child(&library_host)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .build();
    apply_layout_stage_sizing(cfg.layout, &hero_spacer, &hero_logo, &library_scroll);
    stage_col.append(&library_scroll);
    fg_root.append(&stage_col);

    // ── Whisper-Clean Floating Footer ───────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 4);
    footer.add_css_class("bp-footer");
    let hints = [
        ("A / Enter", "Jogar"),
        ("X", "Detalhes"),
        ("Y", "Favorito"),
        ("LB/RB", "Abas"),
        ("Start / F1", "Sistema"),
        ("Select / F2", "Visual"),
        ("L3 / F3", "Discos"),
        ("Guide+LB / F4", "Ativos"),
        ("R3 / Guide / ?", "Atalhos"),
        ("B / Esc", "Voltar"),
    ];
    for (k, desc) in hints {
        let kl = Label::new(Some(k));
        kl.add_css_class("bp-keycap");
        let dl = Label::new(Some(desc));
        dl.add_css_class("bp-keylabel");
        footer.append(&kl);
        footer.append(&dl);
    }
    let toast_lbl = Label::new(Some(""));
    toast_lbl.add_css_class("bp-meta-tag-accent");
    toast_lbl.set_halign(Align::End);
    toast_lbl.set_hexpand(true);
    toast_lbl.set_visible(false);
    footer.append(&toast_lbl);

    let btn_footer_keys = Button::with_label("? Atalhos");
    btn_footer_keys.add_css_class("bp-chrome-btn");
    btn_footer_keys.set_margin_start(10);
    btn_footer_keys.set_tooltip_text(Some("Consultar todos os atalhos do Controle, Teclado e Sessão [? ou H]"));
    footer.append(&btn_footer_keys);
    fg_root.append(&footer);

    root_overlay.add_overlay(&fg_root);

    // ── Layer 5: Dim Backdrop Scrim ─────────────────────────────────────────
    let dim_scrim = GtkBox::new(Orientation::Vertical, 0);
    dim_scrim.add_css_class("bp-dim-scrim");
    dim_scrim.set_hexpand(true);
    dim_scrim.set_vexpand(true);
    dim_scrim.set_visible(opts.start_drawer != StartDrawer::None);
    root_overlay.add_overlay(&dim_scrim);

    // ── Layer 6: Slide-Over Right Drawer (472px) ────────────────────────────
    let drawer_box = GtkBox::new(Orientation::Vertical, 14);
    drawer_box.add_css_class("bp-drawer");
    drawer_box.set_halign(Align::End);
    drawer_box.set_vexpand(true);
    drawer_box.set_size_request(472, -1);
    drawer_box.set_visible(opts.start_drawer != StartDrawer::None);

    let drawer_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let drawer_seg = GtkBox::new(Orientation::Horizontal, 4);
    drawer_seg.add_css_class("bp-seg-group");
    drawer_seg.set_hexpand(true);
    let drawer_tab_qa = Button::with_label("Sistema");
    drawer_tab_qa.add_css_class("bp-seg-btn");
    drawer_tab_qa.set_hexpand(true);
    let drawer_tab_ui = Button::with_label("Visual & Materiais");
    drawer_tab_ui.add_css_class("bp-seg-btn");
    drawer_tab_ui.set_hexpand(true);
    drawer_seg.append(&drawer_tab_qa);
    drawer_seg.append(&drawer_tab_ui);

    let btn_close_drawer = Button::with_label("✕");
    btn_close_drawer.add_css_class("bp-chrome-btn");
    drawer_hdr.append(&drawer_seg);
    drawer_hdr.append(&btn_close_drawer);
    drawer_box.append(&drawer_hdr);

    let drawer_stack = Stack::new();
    drawer_stack.set_vexpand(true);

    // ── Drawer Page A: Sistema (Conta Steam + Console Pure Mode + Telemetry + Power + Audio) ──
    let qa_col = GtkBox::new(Orientation::Vertical, 12);

    // Steam Account & Headless CDN Card (0 launcher windows!)
    let qa_acc_card = make_drawer_card("Conta Steam & Nuvem (Direto no Console)");
    let qa_account_lbl = Label::new(Some("Verificando backend soberano-steam-rs..."));
    qa_account_lbl.add_css_class("bp-hint");
    qa_account_lbl.set_wrap(true);
    qa_account_lbl.set_xalign(0.0);
    qa_acc_card.append(&qa_account_lbl);

    let qa_acc_btns = GtkBox::new(Orientation::Horizontal, 6);
    qa_acc_btns.set_homogeneous(true);
    let qa_account_btn = make_action_btn("Entrar Steam (QR)", false);
    let qa_sync_btn = make_action_btn("Sincronizar Nuvem", false);
    qa_acc_btns.append(&qa_account_btn);
    qa_acc_btns.append(&qa_sync_btn);
    qa_acc_card.append(&qa_acc_btns);
    qa_col.append(&qa_acc_card);

    // Console Pure Mode Control Card
    let qa_console_card = make_drawer_card("Modo Console Puro (Mínimo Bare-Metal)");
    let qa_console_lbl = Label::new(Some(&guard.summary()));
    qa_console_lbl.add_css_class("bp-hint");
    qa_console_lbl.set_wrap(true);
    qa_console_lbl.set_xalign(0.0);
    qa_console_card.append(&qa_console_lbl);

    let sw_console_pure = Switch::new();
    sw_console_pure.set_active(cfg.console_pure_mode);
    sw_console_pure.set_sensitive(!guard.is_dedicated());
    qa_console_card.append(&labeled_row(
        "Pausar barra/HUD/wallpaper ao abrir:",
        &sw_console_pure,
    ));

    let qa_sess_lbl = Label::new(Some(""));
    qa_sess_lbl.add_css_class("bp-hint");
    qa_sess_lbl.set_wrap(true);
    qa_sess_lbl.set_xalign(0.0);
    qa_console_card.append(&qa_sess_lbl);

    let qa_sess_btn = make_action_btn("Instalar Sessão de Login (0% Desktop)", false);
    qa_console_card.append(&qa_sess_btn);

    let qa_heavy_apps_box = GtkBox::new(Orientation::Vertical, 5);
    qa_console_card.append(&qa_heavy_apps_box);
    qa_col.append(&qa_console_card);

    // Telemetry Card
    let qa_tel_card = make_drawer_card("Telemetria em Tempo Real");
    let cpu_meter = FillMeter::new(0.0);
    let ram_meter = FillMeter::new(0.0);
    let gpu_meter = FillMeter::new(0.0);
    let lbl_cpu_val = Label::new(Some("0%"));
    lbl_cpu_val.add_css_class("bp-metric-val");
    let lbl_ram_val = Label::new(Some("-- / -- GiB"));
    lbl_ram_val.add_css_class("bp-metric-val");
    let lbl_gpu_val = Label::new(Some("--°C"));
    lbl_gpu_val.add_css_class("bp-metric-val");

    qa_tel_card.append(&meter_row("CPU", &lbl_cpu_val, &cpu_meter));
    qa_tel_card.append(&meter_row("Memória RAM", &lbl_ram_val, &ram_meter));
    qa_tel_card.append(&meter_row("GPU", &lbl_gpu_val, &gpu_meter));
    qa_col.append(&qa_tel_card);

    // Steam Storage Card
    let qa_drv_card = make_drawer_card("Armazenamento Steam");
    let qa_drives_box = GtkBox::new(Orientation::Vertical, 8);
    qa_drv_card.append(&qa_drives_box);
    let btn_open_storage = make_action_btn("💾 Gerenciar Discos & Mover Jogos [F3]", false);
    qa_drv_card.append(&btn_open_storage);
    let btn_open_switcher_qa = make_action_btn("❖ Alternador do Console (Apps & Espaços) [F4]", false);
    qa_drv_card.append(&btn_open_switcher_qa);
    qa_col.append(&qa_drv_card);

    // Power Profile Segmented Card
    let qa_pwr_card = make_drawer_card("Perfil de Energia Soberano");
    let pwr_seg = GtkBox::new(Orientation::Horizontal, 4);
    pwr_seg.add_css_class("bp-seg-group");
    pwr_seg.set_homogeneous(true);
    let power_specs = [
        ("eco", "Eco"),
        ("balanced", "Balanceado"),
        ("compute", "Computação"),
        ("game", "GameMode"),
    ];
    let mut qa_power_btns = Vec::new();
    for (id, lbl) in power_specs {
        let b = Button::with_label(lbl);
        b.add_css_class("bp-seg-btn");
        pwr_seg.append(&b);
        qa_power_btns.push((id, b));
    }
    qa_pwr_card.append(&pwr_seg);
    qa_col.append(&qa_pwr_card);

    // Audio PipeWire Card
    let qa_audio_card = make_drawer_card("Áudio PipeWire & Sons");
    let vol_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let vol_t = Label::new(Some("Volume de Saída"));
    vol_t.add_css_class("bp-hint");
    vol_t.set_halign(Align::Start);
    vol_t.set_hexpand(true);
    let qa_vol_lbl = Label::new(Some("--%"));
    qa_vol_lbl.add_css_class("bp-metric-val");
    vol_hdr.append(&vol_t);
    vol_hdr.append(&qa_vol_lbl);
    qa_audio_card.append(&vol_hdr);

    let vol_row = GtkBox::new(Orientation::Horizontal, 8);
    let qa_vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 150.0, 2.0);
    qa_vol_scale.set_draw_value(false);
    qa_vol_scale.set_hexpand(true);
    let btn_vol_mute = Button::with_label("Mudo");
    btn_vol_mute.add_css_class("bp-action-row");
    vol_row.append(&qa_vol_scale);
    vol_row.append(&btn_vol_mute);
    qa_audio_card.append(&vol_row);

    let btn_open_audio = Button::with_label("Abrir Mixer Áudio Soberano");
    btn_open_audio.add_css_class("bp-action-row");
    qa_audio_card.append(&btn_open_audio);

    let sfx_row = GtkBox::new(Orientation::Horizontal, 8);
    let sfx_lbl = Label::new(Some("Sons nativos de navegação"));
    sfx_lbl.add_css_class("bp-hint");
    sfx_lbl.set_halign(Align::Start);
    sfx_lbl.set_hexpand(true);
    let sw_sounds = Switch::new();
    sw_sounds.set_active(cfg.sounds_enabled);
    sfx_row.append(&sfx_lbl);
    sfx_row.append(&sw_sounds);
    qa_audio_card.append(&sfx_row);
    qa_col.append(&qa_audio_card);

    // Session & Power Card
    let qa_sys_card = make_drawer_card("Sessão & Energia");
    let sys_grid = Grid::new();
    sys_grid.set_row_spacing(6);
    sys_grid.set_column_spacing(6);
    sys_grid.set_column_homogeneous(true);
    let btn_rescan = make_action_btn("Reescanear Jogos", false);
    let btn_sync_quick = make_action_btn("Sincronizar Nuvem", false);
    let btn_toggle_fs = make_action_btn("Tela Cheia [F11]", false);
    let btn_exit_desktop = make_action_btn(
        if guard.is_dedicated() {
            "Sair da Sessão Console"
        } else {
            "Voltar ao Desktop"
        },
        false,
    );
    let btn_suspend = make_action_btn("Suspender", false);
    let btn_hibernate = make_action_btn("Hibernar", false);
    let btn_reboot = make_action_btn("Reiniciar PC", true);
    let btn_poweroff = make_action_btn("Desligar PC", true);
    let btn_drawer_keys = make_action_btn("? Ver Todos os Atalhos [H]", false);

    sys_grid.attach(&btn_rescan, 0, 0, 1, 1);
    sys_grid.attach(&btn_sync_quick, 1, 0, 1, 1);
    sys_grid.attach(&btn_toggle_fs, 0, 1, 1, 1);
    sys_grid.attach(&btn_exit_desktop, 1, 1, 1, 1);
    sys_grid.attach(&btn_suspend, 0, 2, 1, 1);
    sys_grid.attach(&btn_hibernate, 1, 2, 1, 1);
    sys_grid.attach(&btn_reboot, 0, 3, 1, 1);
    sys_grid.attach(&btn_poweroff, 1, 3, 1, 1);
    sys_grid.attach(&btn_drawer_keys, 0, 4, 2, 1);
    qa_sys_card.append(&sys_grid);
    qa_col.append(&qa_sys_card);

    let qa_scroll = ScrolledWindow::builder()
        .child(&qa_col)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .build();
    drawer_stack.add_named(&qa_scroll, Some("qa"));

    // ── Drawer Page B: Visual Layouts + 12 Cairo Swatch Materials + Theme ───
    let ui_col = GtkBox::new(Orientation::Vertical, 12);
    let mut swatch_areas = vec![brand_emblem];

    let lay_card = make_drawer_card("4 Layouts de Console");
    let lay_grid = Grid::new();
    lay_grid.set_row_spacing(7);
    lay_grid.set_column_spacing(7);
    lay_grid.set_column_homogeneous(true);
    let mut layout_btns = Vec::new();
    for (idx, lay) in BigPictureLayout::ALL.iter().enumerate() {
        let icon = make_layout_schematic(*lay);
        swatch_areas.push(icon.clone());
        let b = make_swatch_card_btn(&icon, lay.title(), lay.slug().to_uppercase().as_str());
        b.set_tooltip_text(Some(lay.summary()));
        if *lay == cfg.layout {
            b.add_css_class("active");
        }
        lay_grid.attach(&b, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        layout_btns.push((*lay, b));
    }
    lay_card.append(&lay_grid);
    ui_col.append(&lay_card);

    let mat_card = make_drawer_card("12 Materiais Táteis (100% Matugen)");
    let mat_grid = Grid::new();
    mat_grid.set_row_spacing(7);
    mat_grid.set_column_spacing(7);
    mat_grid.set_column_homogeneous(true);
    let mut mat_btns = Vec::new();
    for (idx, mat) in CONSOLE_MATERIALS.iter().enumerate() {
        let sw = make_material_swatch(mat.slug);
        swatch_areas.push(sw.clone());
        let b = make_swatch_card_btn(&sw, mat.title, mat.badge);
        b.set_tooltip_text(Some(mat.summary));
        if mat.slug.eq_ignore_ascii_case(&cfg.material) {
            b.add_css_class("active");
        }
        mat_grid.attach(&b, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        mat_btns.push((mat.slug, b));
    }
    mat_card.append(&mat_grid);
    ui_col.append(&mat_card);

    let thm_card = make_drawer_card("Arquitetura do Tema (Cores seguem Matugen)");
    let thm_note = Label::new(Some(
        "As cores acompanham automaticamente o wallpaper/Matugen do sistema. Abaixo você ajusta a geometria/fonte ou abre o Soberano Themes para trocar a paleta completa:",
    ));
    thm_note.add_css_class("bp-hint");
    thm_note.set_wrap(true);
    thm_note.set_xalign(0.0);
    thm_card.append(&thm_note);

    let mut theme_items = vec!["Seguir Tema Ativo do Soberano".to_string()];
    for id in 1..=THEME_COUNT {
        let st = ThemeUiStyle::for_theme(id);
        theme_items.push(format!("{:02} · {}", id, st.display_name));
    }
    let theme_refs: Vec<&str> = theme_items.iter().map(String::as_str).collect();
    let dd_theme = DropDown::new(Some(StringList::new(&theme_refs)), gtk4::Expression::NONE);
    dd_theme.set_selected(cfg.theme_override as u32);
    dd_theme.set_hexpand(true);
    thm_card.append(&dd_theme);

    let btn_open_themes = make_action_btn("Abrir Soberano Themes (49 temas + cores)", false);
    thm_card.append(&btn_open_themes);

    let mood_labels: Vec<&str> = HeroBackdropMood::ALL.iter().map(|m| m.title()).collect();
    let dd_mood = DropDown::from_strings(&mood_labels);
    dd_mood.set_selected(cfg.backdrop_mood.index());
    dd_mood.set_size_request(210, -1);
    thm_card.append(&labeled_row("Clima do Backdrop:", &dd_mood));

    let op_scale = Scale::with_range(Orientation::Horizontal, 65.0, 100.0, 1.0);
    op_scale.set_value(cfg.surface_opacity as f64);
    op_scale.set_draw_value(true);
    op_scale.set_size_request(210, -1);
    thm_card.append(&labeled_row("Opacidade:", &op_scale));

    let scale_labels = ["90% (Compacto)", "100% (1080p)", "115% (1440p)", "125% (TV 4K)"];
    let dd_scale = DropDown::from_strings(&scale_labels);
    let scale_idx = match cfg.ui_scale_pct {
        0..=94 => 0,
        95..=107 => 1,
        108..=120 => 2,
        _ => 3,
    };
    dd_scale.set_selected(scale_idx);
    dd_scale.set_size_request(210, -1);
    thm_card.append(&labeled_row("Escala 10-foot:", &dd_scale));

    let sw_glow = Switch::new();
    sw_glow.set_active(cfg.accent_glow);
    sw_glow.set_halign(Align::End);
    thm_card.append(&labeled_row("Brilho de Foco:", &sw_glow));

    let intro_labels: Vec<&str> = IntroMode::ALL.iter().map(|m| m.title()).collect();
    let dd_intro = DropDown::from_strings(&intro_labels);
    dd_intro.set_selected(cfg.intro_mode.index());
    dd_intro.set_size_request(210, -1);
    thm_card.append(&labeled_row("Abertura Console:", &dd_intro));

    let btn_test_intro = make_action_btn("Testar Abertura (Beastie 60 FPS)", false);
    thm_card.append(&btn_test_intro);
    ui_col.append(&thm_card);

    let ui_scroll = ScrolledWindow::builder()
        .child(&ui_col)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .build();
    drawer_stack.add_named(&ui_scroll, Some("ui"));
    drawer_box.append(&drawer_stack);
    root_overlay.add_overlay(&drawer_box);

    // ── Layer 7: Centered Game Details Modal ────────────────────────────────
    let details_backdrop = GtkBox::new(Orientation::Vertical, 0);
    details_backdrop.set_halign(Align::Center);
    details_backdrop.set_valign(Align::Center);
    details_backdrop.set_visible(false);
    let details_card = GtkBox::new(Orientation::Vertical, 14);
    details_card.add_css_class("bp-modal");
    details_card.set_size_request(560, -1);
    let details_body = GtkBox::new(Orientation::Vertical, 12);
    details_card.append(&details_body);
    details_backdrop.append(&details_card);
    root_overlay.add_overlay(&details_backdrop);

    // ── Layer 7b: Centered Console Keybinds Reference Modal ─────────────────
    let keys_backdrop = GtkBox::new(Orientation::Vertical, 0);
    keys_backdrop.set_halign(Align::Center);
    keys_backdrop.set_valign(Align::Center);
    keys_backdrop.set_visible(false);
    root_overlay.add_overlay(&keys_backdrop);

    // ── Layer 7c: Centered 10-Foot Steam Guard QR Code Login Modal ──────────
    let qr_backdrop = GtkBox::new(Orientation::Vertical, 0);
    qr_backdrop.set_halign(Align::Center);
    qr_backdrop.set_valign(Align::Center);
    qr_backdrop.set_visible(false);
    let qr_card = GtkBox::new(Orientation::Vertical, 14);
    qr_card.add_css_class("bp-modal");
    qr_card.set_size_request(460, -1);

    let qr_kicker = Label::new(Some("STEAM GUARD · 0 LAUNCHER NA TELA"));
    qr_kicker.add_css_class("bp-hero-kicker");
    qr_kicker.set_halign(Align::Center);
    let qr_title = Label::new(Some("Conectar Conta Steam via QR Code"));
    qr_title.add_css_class("bp-drawer-card-title");
    qr_title.set_halign(Align::Center);
    let qr_help = Label::new(Some(
        "Abra o app Steam Mobile no celular → Steam Guard → Escanear código QR.",
    ));
    qr_help.add_css_class("bp-hint");
    qr_help.set_wrap(true);
    qr_help.set_justify(gtk4::Justification::Center);

    let qr_canvas = QrCanvas::new(236);
    let qr_status_lbl = Label::new(Some("Conectando aos servidores Steam CM..."));
    qr_status_lbl.add_css_class("bp-metric-val");
    qr_status_lbl.set_wrap(true);
    qr_status_lbl.set_justify(gtk4::Justification::Center);

    let qr_btn_row = GtkBox::new(Orientation::Horizontal, 10);
    qr_btn_row.set_homogeneous(true);
    let qr_retry_btn = make_action_btn("Gerar Novo QR", false);
    let qr_cancel_btn = make_action_btn("Cancelar [Esc]", false);
    qr_btn_row.append(&qr_retry_btn);
    qr_btn_row.append(&qr_cancel_btn);

    qr_card.append(&qr_kicker);
    qr_card.append(&qr_title);
    qr_card.append(&qr_help);
    qr_card.append(&qr_canvas.widget);
    qr_card.append(&qr_status_lbl);
    qr_card.append(&qr_btn_row);
    qr_backdrop.append(&qr_card);
    root_overlay.add_overlay(&qr_backdrop);

    // ── Layer 7d: Centered SSD / Drive Picker Modal for Cloud Installs ──────
    let drive_backdrop = GtkBox::new(Orientation::Vertical, 0);
    drive_backdrop.set_halign(Align::Center);
    drive_backdrop.set_valign(Align::Center);
    drive_backdrop.set_visible(false);
    let drive_card = GtkBox::new(Orientation::Vertical, 14);
    drive_card.add_css_class("bp-modal");
    drive_card.set_size_request(520, -1);
    let drive_body = GtkBox::new(Orientation::Vertical, 10);
    drive_card.append(&drive_body);
    drive_backdrop.append(&drive_card);
    root_overlay.add_overlay(&drive_backdrop);

    // ── Layer 7e: Centered 10-Foot Steam Storage Manager Modal ──────────────
    let storage_backdrop = GtkBox::new(Orientation::Vertical, 0);
    storage_backdrop.set_halign(Align::Center);
    storage_backdrop.set_valign(Align::Center);
    storage_backdrop.set_visible(false);
    let storage_card = GtkBox::new(Orientation::Vertical, 12);
    storage_card.add_css_class("bp-modal");
    storage_card.set_size_request(960, 650);
    let storage_body = GtkBox::new(Orientation::Vertical, 12);
    storage_body.set_vexpand(true);
    storage_card.append(&storage_body);
    storage_backdrop.append(&storage_card);
    root_overlay.add_overlay(&storage_backdrop);

    // ── Layer 7f: Centered 10-Foot Console Switcher Modal (PS5/SteamOS style) ─
    let switcher_backdrop = GtkBox::new(Orientation::Vertical, 0);
    switcher_backdrop.set_halign(Align::Center);
    switcher_backdrop.set_valign(Align::Center);
    switcher_backdrop.set_visible(false);
    let switcher_card = GtkBox::new(Orientation::Vertical, 12);
    switcher_card.add_css_class("bp-modal");
    switcher_card.set_size_request(980, 620);
    let switcher_body = GtkBox::new(Orientation::Vertical, 12);
    switcher_body.set_vexpand(true);
    switcher_card.append(&switcher_body);
    switcher_backdrop.append(&switcher_card);
    root_overlay.add_overlay(&switcher_backdrop);

    // ── Layer 8: Full-Viewport 60 FPS Vector Beastie Console Boot Intro ─────
    let console_intro = ConsoleIntro::new();
    root_overlay.add_overlay(&console_intro.widget);

    window.set_child(Some(&root_overlay));

    let state = Rc::new(AppState {
        window: window.clone(),
        css_provider,
        cfg: RefCell::new(cfg),
        snapshot: RefCell::new(snapshot),
        library_loading: Cell::new(true),
        online_sync_running: Cell::new(false),
        active_tab: RefCell::new(LibraryTab::All),
        search_query: RefCell::new(String::new()),
        display_limit: Cell::new(INITIAL_VISIBLE_TILES),
        filtered_ids: RefCell::new(Vec::new()),
        selected_idx: RefCell::new(0),
        tile_buttons: RefCell::new(Vec::new()),
        tile_overlays: RefCell::new(HashMap::new()),
        art_fetch_in_flight: RefCell::new(HashSet::new()),
        texture_cache: RefCell::new(HashMap::new()),
        last_theme_fp: RefCell::new(theme_fingerprint()),
        console_guard: RefCell::new(guard),
        active_download: RefCell::new(None),
        paused_download: RefCell::new(None),
        qr_handle: RefCell::new(None),
        pending_install_after_login: Cell::new(None),
        bg_hero_picture,
        tab_buttons,
        search_entry,
        lbl_console_badge,
        lbl_controller,
        lbl_gpu_mini,
        lbl_power_mini,
        lbl_vol_mini,
        lbl_clock,
        btn_account,
        hero_spacer,
        hero_kicker,
        hero_logo,
        hero_title,
        hero_meta_box,
        btn_play,
        btn_fav,
        btn_details,
        btn_folder,
        dl_banner,
        dl_title_lbl,
        dl_meta_lbl,
        dl_status_lbl,
        dl_meter,
        btn_dl_pause: btn_dl_pause.clone(),
        btn_dl_drive: btn_dl_drive.clone(),
        btn_dl_cancel: btn_dl_cancel.clone(),
        library_scroll,
        library_host,
        active_hscroll: RefCell::new(None),
        dim_scrim,
        drawer_box,
        drawer_stack,
        drawer_tab_qa,
        drawer_tab_ui,
        qa_account_lbl,
        qa_account_btn,
        qa_sync_btn,
        qa_console_lbl,
        qa_sess_lbl,
        qa_sess_btn,
        qa_heavy_apps_box,
        cpu_meter,
        ram_meter,
        gpu_meter,
        lbl_cpu_val,
        lbl_ram_val,
        lbl_gpu_val,
        qa_drives_box,
        qa_vol_scale,
        qa_vol_lbl,
        updating_vol_slider: Cell::new(false),
        qa_power_btns,
        layout_btns,
        mat_btns,
        swatch_areas,
        details_backdrop,
        details_body,
        keys_backdrop,
        qr_backdrop,
        qr_canvas,
        qr_status_lbl,
        drive_backdrop,
        drive_body,
        storage_backdrop,
        storage_body,
        storage_snapshot: RefCell::new(None),
        storage_selected_tab: RefCell::new(0),
        switcher_backdrop,
        switcher_body,
        switcher_snapshot: RefCell::new(SwitcherSnapshot::default()),
        switcher_space_filter: Cell::new(None),
        console_intro,
        toast_lbl,
        _gamepad_guard: RefCell::new(None),
    });

    // Populate the reusable Console Keybinds modal inside Layer 7b
    {
        let st_close = Rc::clone(&state);
        let ded = state.console_guard.borrow().is_dedicated();
        let card = build_keybinds_card(ded, false, move || {
            st_close.keys_backdrop.set_visible(false);
            st_close.dim_scrim.set_visible(any_overlay_visible(&st_close));
            play_ui_sound("close", st_close.cfg.borrow().sounds_enabled);
        });
        card.set_size_request(860, -1);
        state.keys_backdrop.append(&card);
    }

    match opts.start_drawer {
        StartDrawer::QuickAccess => set_drawer_page(&state, Some("qa")),
        StartDrawer::Customize => set_drawer_page(&state, Some("ui")),
        StartDrawer::None => set_drawer_page(&state, None),
    }

    if let Some(ref tab_slug) = opts.start_tab {
        let initial_tab = LibraryTab::from_slug(tab_slug);
        *state.active_tab.borrow_mut() = initial_tab;
        for (t, btn) in &state.tab_buttons {
            if *t == initial_tab {
                btn.add_css_class("active");
            } else {
                btn.remove_css_class("active");
            }
        }
    }

    rebuild_library_view(&state);
    refresh_dedicated_session_ui(&state);
    refresh_account_ui(&state);

    if opts.open_qr_login {
        let st_qr = Rc::clone(&state);
        glib::timeout_add_local_once(Duration::from_millis(350), move || {
            open_qr_login_modal(&st_qr);
        });
    } else if opts.open_storage_manager {
        let st_st = Rc::clone(&state);
        glib::timeout_add_local_once(Duration::from_millis(350), move || {
            open_storage_manager_modal(&st_st);
        });
    } else if opts.open_switcher {
        let st_sw = Rc::clone(&state);
        glib::timeout_add_local_once(Duration::from_millis(350), move || {
            open_switcher_modal(&st_sw);
        });
    }

    // Control socket listener for `soberano-bigpicture-rs --switcher` (Super+Tab)
    {
        let (ctl_tx, ctl_rx) = mpsc::channel::<String>();
        spawn_control_socket_listener(move |cmd| {
            let _ = ctl_tx.send(cmd);
        });
        let st_ctl = Rc::clone(&state);
        glib::timeout_add_local(Duration::from_millis(40), move || {
            while let Ok(cmd) = ctl_rx.try_recv() {
                if cmd == "switcher" {
                    if st_ctl.console_intro.is_active() {
                        st_ctl.console_intro.skip();
                    }
                    st_ctl.window.present();
                    if st_ctl.switcher_backdrop.is_visible() {
                        close_switcher_modal(&st_ctl);
                    } else {
                        open_switcher_modal(&st_ctl);
                    }
                } else if cmd == "focus" {
                    st_ctl.window.present();
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Storage Manager & Console Switcher triggers
    {
        let st = Rc::clone(&state);
        btn_open_storage.connect_clicked(move |_| {
            set_drawer_page(&st, None);
            open_storage_manager_modal(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_switcher.connect_clicked(move |_| {
            toggle_switcher_modal(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_switcher_qa.connect_clicked(move |_| {
            set_drawer_page(&st, None);
            open_switcher_modal(&st);
        });
    }

    // Guarantee clean desktop restoration & child process teardown when window closes!
    {
        let st = Rc::clone(&state);
        window.connect_close_request(move |_| {
            cleanup_control_socket();
            let qr_taken = st.qr_handle.borrow_mut().take();
            if let Some(h) = qr_taken {
                h.cancel();
            }
            let dl_taken = st.active_download.borrow_mut().take();
            if let Some(dl) = dl_taken {
                dl.handle.cancel();
            }
            let dedicated = st.console_guard.borrow().is_dedicated();
            st.console_guard.borrow_mut().restore_now();
            if dedicated {
                exit_dedicated_session();
            }
            glib::Propagation::Proceed
        });
    }

    // Topbar Steam Account button, QR modal actions, download cancel & Sistema account buttons
    {
        let st = Rc::clone(&state);
        state.btn_account.connect_clicked(move |_| {
            let (logged_in, has_backend) = {
                let snap = st.snapshot.borrow();
                (snap.logged_in, snap.has_soberano_steam)
            };
            if !has_backend {
                show_toast(
                    &st,
                    "Módulo opcional soberano-steam-rs necessário para conta Steam e downloads integrados.",
                );
                return;
            }
            if logged_in {
                refresh_heavy_apps_ui(&st);
                set_drawer_page(&st, Some("qa"));
                play_ui_sound("open", st.cfg.borrow().sounds_enabled);
            } else {
                st.pending_install_after_login.set(None);
                open_qr_login_modal(&st);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        qr_retry_btn.connect_clicked(move |_| open_qr_login_modal(&st));
    }
    {
        let st = Rc::clone(&state);
        qr_cancel_btn.connect_clicked(move |_| close_qr_login_modal(&st));
    }
    {
        let st = Rc::clone(&state);
        btn_dl_pause.connect_clicked(move |_| toggle_pause_resume_download(&st));
    }
    {
        let st = Rc::clone(&state);
        btn_dl_drive.connect_clicked(move |_| switch_paused_download_drive(&st));
    }
    {
        let st = Rc::clone(&state);
        btn_dl_cancel.connect_clicked(move |_| cancel_active_download(&st));
    }
    {
        let st = Rc::clone(&state);
        state.qa_account_btn.connect_clicked(move |_| {
            let (logged_in, has_backend) = {
                let snap = st.snapshot.borrow();
                (snap.logged_in, snap.has_soberano_steam)
            };
            if !has_backend {
                show_toast(
                    &st,
                    "Módulo opcional soberano-steam-rs não encontrado no sistema.",
                );
                return;
            }
            if logged_in {
                let st_out = Rc::clone(&st);
                st.qa_account_btn.set_sensitive(false);
                let (tx, rx) = mpsc::channel::<Result<(), String>>();
                thread::spawn(move || {
                    let _ = tx.send(logout_steam_account());
                });
                glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
                    Ok(Ok(())) => {
                        st_out.qa_account_btn.set_sensitive(true);
                        show_toast(&st_out, "Conta Steam desconectada.");
                        trigger_library_refresh(&st_out, false, false);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        st_out.qa_account_btn.set_sensitive(true);
                        show_toast(&st_out, &e);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        st_out.qa_account_btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                });
            } else {
                set_drawer_page(&st, None);
                st.pending_install_after_login.set(None);
                open_qr_login_modal(&st);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        state.qa_sync_btn.connect_clicked(move |_| {
            let (logged_in, has_backend) = {
                let snap = st.snapshot.borrow();
                (snap.logged_in, snap.has_soberano_steam)
            };
            if !has_backend {
                show_toast(&st, "Instale o módulo soberano-steam-rs para sincronizar a nuvem.");
                return;
            }
            if !logged_in {
                set_drawer_page(&st, None);
                open_qr_login_modal(&st);
            } else {
                trigger_library_refresh(&st, true, true);
            }
        });
    }

    // Dedicated Wayland session (0% desktop) installer / remover via Polkit
    {
        let st = Rc::clone(&state);
        state.qa_sess_btn.connect_clicked(move |_| {
            if st.console_guard.borrow().is_dedicated() {
                st.window.close();
                return;
            }
            let current = dedicated_session_status();
            let removing = current == DedicatedSessionStatus::Installed;
            st.qa_sess_btn.set_sensitive(false);
            st.qa_sess_btn.set_label(if removing {
                "Removendo sessão..."
            } else {
                "Aguardando Polkit..."
            });
            let (tx, rx) = mpsc::channel::<Result<&'static str, String>>();
            thread::spawn(move || {
                let res = if removing {
                    remove_dedicated_session_via_pkexec()
                        .map(|()| "Sessão dedicada removida da tela de login.")
                } else {
                    install_dedicated_session_via_pkexec()
                        .map(|()| "Sessão dedicada instalada! Use Tab ou clique em BIG PICTURE no Greeter.")
                };
                let _ = tx.send(res);
            });
            let st_poll = Rc::clone(&st);
            glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
                Ok(res) => {
                    st_poll.qa_sess_btn.set_sensitive(true);
                    refresh_dedicated_session_ui(&st_poll);
                    match res {
                        Ok(msg) => {
                            play_ui_sound("theme", st_poll.cfg.borrow().sounds_enabled);
                            show_toast(&st_poll, msg);
                        }
                        Err(e) => show_toast(&st_poll, &e),
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    st_poll.qa_sess_btn.set_sensitive(true);
                    refresh_dedicated_session_ui(&st_poll);
                    glib::ControlFlow::Break
                }
            });
        });
    }

    // Console Pure Mode live switch
    {
        let st = Rc::clone(&state);
        sw_console_pure.connect_state_set(move |_, active| {
            st.cfg.borrow_mut().console_pure_mode = active;
            st.cfg.borrow().save();
            if active {
                *st.console_guard.borrow_mut() = ConsoleModeGuard::engage(false);
            } else {
                st.console_guard.borrow_mut().restore_now();
            }
            let summary = st.console_guard.borrow().summary();
            let is_act = st.console_guard.borrow().is_active();
            st.qa_console_lbl.set_text(&summary);
            st.lbl_console_badge.set_visible(is_act);
            show_toast(
                &st,
                if active {
                    "Modo Console Puro ativado (desktop pausado)."
                } else {
                    "Desktop restaurado em 2º plano."
                },
            );
            glib::Propagation::Proceed
        });
    }

    // Click dimmed backdrop to dismiss drawer, details, keybinds, QR or drive modal
    {
        let st = Rc::clone(&state);
        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            close_all_modals(&st);
            set_drawer_page(&st, None);
            play_ui_sound("close", st.cfg.borrow().sounds_enabled);
        });
        state.dim_scrim.add_controller(click);
    }

    // Keybinds modal triggers (footer button + Sistema drawer button)
    {
        let st = Rc::clone(&state);
        btn_footer_keys.connect_clicked(move |_| toggle_keys_modal(&st));
    }
    {
        let st = Rc::clone(&state);
        btn_drawer_keys.connect_clicked(move |_| {
            set_drawer_page(&st, None);
            toggle_keys_modal(&st);
        });
    }

    // Search toggle & live filter
    {
        let st = Rc::clone(&state);
        btn_search_toggle.connect_clicked(move |_| {
            let show = !gtk4::prelude::WidgetExt::is_visible(&st.search_entry);
            st.search_entry.set_visible(show);
            if show {
                st.search_entry.grab_focus();
            } else {
                st.search_entry.set_text("");
            }
        });
    }
    {
        let st = Rc::clone(&state);
        state.search_entry.connect_changed(move |e| {
            *st.search_query.borrow_mut() = e.text().to_string();
            st.display_limit.set(INITIAL_VISIBLE_TILES);
            *st.selected_idx.borrow_mut() = 0;
            rebuild_library_view(&st);
        });
    }

    // Tabs
    for (tab, btn) in &state.tab_buttons {
        let st = Rc::clone(&state);
        let t = *tab;
        btn.connect_clicked(move |_| set_active_tab(&st, t));
    }

    // Hero actions
    {
        let st = Rc::clone(&state);
        state.btn_play.connect_clicked(move |_| primary_action_selected_game(&st));
    }
    {
        let st = Rc::clone(&state);
        state.btn_fav.connect_clicked(move |_| toggle_selected_favorite(&st));
    }
    {
        let st = Rc::clone(&state);
        state.btn_details.connect_clicked(move |_| open_selected_details(&st));
    }
    {
        let st = Rc::clone(&state);
        state.btn_folder.connect_clicked(move |_| {
            if let Some(g) = selected_game(&st) {
                if let Err(e) = open_game_folder(&g.install_dir) {
                    show_toast(&st, &e);
                }
            }
        });
    }

    // Drawer toggles
    {
        let st = Rc::clone(&state);
        btn_open_qa.connect_clicked(move |_| {
            refresh_heavy_apps_ui(&st);
            toggle_drawer(&st, "qa");
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_ui.connect_clicked(move |_| toggle_drawer(&st, "ui"));
    }
    {
        let st = Rc::clone(&state);
        state.drawer_tab_qa.connect_clicked(move |_| {
            refresh_heavy_apps_ui(&st);
            set_drawer_page(&st, Some("qa"));
        });
    }
    {
        let st = Rc::clone(&state);
        state.drawer_tab_ui.connect_clicked(move |_| set_drawer_page(&st, Some("ui")));
    }
    {
        let st = Rc::clone(&state);
        btn_close_drawer.connect_clicked(move |_| set_drawer_page(&st, None));
    }

    // Power profiles
    for (id, btn) in &state.qa_power_btns {
        let st = Rc::clone(&state);
        let flag = match *id {
            "eco" => "--eco",
            "compute" => "--compute",
            "game" => "--game",
            _ => "--balanced",
        };
        btn.connect_clicked(move |_| {
            play_ui_sound("theme", st.cfg.borrow().sounds_enabled);
            match set_power_profile(flag) {
                Ok(msg) => show_toast(&st, &msg),
                Err(e) => show_toast(&st, &e),
            }
        });
    }

    // Real interactive PipeWire Volume Slider + Mute
    {
        let st = Rc::clone(&state);
        state.qa_vol_scale.connect_value_changed(move |sc| {
            if st.updating_vol_slider.get() {
                return;
            }
            let pct = sc.value().round().clamp(0.0, 150.0) as u8;
            st.qa_vol_lbl.set_text(&format!("{pct}%"));
            st.lbl_vol_mini.set_text(&format!("♪ {pct}%"));
            set_volume_pct(pct);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_vol_mute.connect_clicked(move |_| {
            toggle_mute();
            play_ui_sound("mute", st.cfg.borrow().sounds_enabled);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_audio.connect_clicked(move |_| {
            play_ui_sound("open", st.cfg.borrow().sounds_enabled);
            open_audio_manager();
        });
    }
    {
        let st = Rc::clone(&state);
        sw_sounds.connect_state_set(move |_, active| {
            st.cfg.borrow_mut().sounds_enabled = active;
            st.cfg.borrow().save();
            glib::Propagation::Proceed
        });
    }

    // Session & power controls
    {
        let st = Rc::clone(&state);
        btn_rescan.connect_clicked(move |_| {
            trigger_library_refresh(&st, false, true);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_sync_quick.connect_clicked(move |_| {
            let (logged_in, has_backend) = {
                let snap = st.snapshot.borrow();
                (snap.logged_in, snap.has_soberano_steam)
            };
            if !has_backend {
                show_toast(&st, "Instale o módulo soberano-steam-rs para sincronizar a nuvem.");
            } else if !logged_in {
                set_drawer_page(&st, None);
                open_qr_login_modal(&st);
            } else {
                trigger_library_refresh(&st, true, true);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        btn_toggle_fs.connect_clicked(move |_| {
            if st.window.is_fullscreen() {
                st.window.unfullscreen();
            } else {
                st.window.fullscreen();
            }
        });
    }
    {
        let w = window.clone();
        btn_exit_desktop.connect_clicked(move |_| w.close());
    }
    {
        let st = Rc::clone(&state);
        btn_suspend.connect_clicked(move |_| confirm_power_action(&st, "Suspender PC", "suspend"));
    }
    {
        let st = Rc::clone(&state);
        btn_hibernate
            .connect_clicked(move |_| confirm_power_action(&st, "Hibernar PC", "hibernate"));
    }
    {
        let st = Rc::clone(&state);
        btn_reboot.connect_clicked(move |_| confirm_power_action(&st, "Reiniciar PC", "reboot"));
    }
    {
        let st = Rc::clone(&state);
        btn_poweroff.connect_clicked(move |_| confirm_power_action(&st, "Desligar PC", "poweroff"));
    }

    // Layouts, Materials & Refinement live handlers
    for (lay, btn) in &state.layout_btns {
        let st = Rc::clone(&state);
        let target_lay = *lay;
        btn.connect_clicked(move |_| {
            st.cfg.borrow_mut().layout = target_lay;
            st.cfg.borrow().save();
            apply_layout_stage_sizing(
                target_lay,
                &st.hero_spacer,
                &st.hero_logo,
                &st.library_scroll,
            );
            reload_styles(&st);
            sync_appearance_buttons(&st);
            rebuild_library_view(&st);
            play_ui_sound("theme", st.cfg.borrow().sounds_enabled);
            show_toast(&st, &format!("Layout: {}", target_lay.title()));
        });
    }
    for (slug, btn) in &state.mat_btns {
        let st = Rc::clone(&state);
        let target_slug = (*slug).to_string();
        btn.connect_clicked(move |_| {
            st.cfg.borrow_mut().material = target_slug.clone();
            st.cfg.borrow().save();
            reload_styles(&st);
            sync_appearance_buttons(&st);
            play_ui_sound("theme", st.cfg.borrow().sounds_enabled);
            let idx = material_index(&target_slug) as usize;
            let title = CONSOLE_MATERIALS.get(idx).map(|m| m.title).unwrap_or(&target_slug);
            show_toast(&st, &format!("Material: {title}"));
        });
    }
    {
        let st = Rc::clone(&state);
        dd_theme.connect_selected_notify(move |dd| {
            st.cfg.borrow_mut().theme_override = dd.selected() as u8;
            st.cfg.borrow().save();
            reload_styles(&st);
            play_ui_sound("theme", st.cfg.borrow().sounds_enabled);
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_themes.connect_clicked(move |_| {
            play_ui_sound("open", st.cfg.borrow().sounds_enabled);
            open_theme_manager();
        });
    }
    {
        let st = Rc::clone(&state);
        dd_mood.connect_selected_notify(move |dd| {
            st.cfg.borrow_mut().backdrop_mood = HeroBackdropMood::from_index(dd.selected());
            st.cfg.borrow().save();
            reload_styles(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        op_scale.connect_value_changed(move |sc| {
            st.cfg.borrow_mut().surface_opacity = sc.value().round().clamp(65.0, 100.0) as u8;
            st.cfg.borrow().save();
            reload_styles(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        dd_scale.connect_selected_notify(move |dd| {
            let pct = match dd.selected() {
                0 => 90,
                1 => 100,
                2 => 115,
                _ => 125,
            };
            st.cfg.borrow_mut().ui_scale_pct = pct;
            st.cfg.borrow().save();
            reload_styles(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        sw_glow.connect_state_set(move |_, active| {
            st.cfg.borrow_mut().accent_glow = active;
            st.cfg.borrow().save();
            reload_styles(&st);
            glib::Propagation::Proceed
        });
    }
    {
        let st = Rc::clone(&state);
        dd_intro.connect_selected_notify(move |dd| {
            st.cfg.borrow_mut().intro_mode = IntroMode::from_index(dd.selected());
            st.cfg.borrow().save();
        });
    }
    {
        let st = Rc::clone(&state);
        btn_test_intro.connect_clicked(move |_| {
            set_drawer_page(&st, None);
            let ded = st.console_guard.borrow().is_dedicated();
            let sfx = st.cfg.borrow().sounds_enabled;
            let count = st.snapshot.borrow().games.len();
            let ready_msg = if count > 0 {
                format!("{count} jogos prontos · Controles evdev ativos")
            } else {
                "Sessão Console pronta · Controles evdev ativos".to_string()
            };
            st.console_intro
                .start(ded, sfx, "Verificando áudio PipeWire e controles...");
            let st_done = Rc::clone(&st);
            glib::timeout_add_local_once(Duration::from_millis(1200), move || {
                st_done.console_intro.set_status(&ready_msg, true);
            });
        });
    }

    // Keyboard navigation (1:1 mirror of Gamepad). Capture phase guarantees arrows,
    // Enter, Space and Tab always drive 10-foot console navigation even when a GTK
    // button holds focus (while still yielding to search entry & interactive drawers).
    let key_ctl = EventControllerKey::new();
    key_ctl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let st = Rc::clone(&state);
        key_ctl.connect_key_pressed(move |_, key, _, _| {
            if st.console_intro.is_active() {
                st.console_intro.skip();
                return glib::Propagation::Stop;
            }
            if st.search_entry.has_focus() {
                if key == gdk::Key::Escape {
                    st.search_entry.set_text("");
                    st.search_entry.set_visible(false);
                    gtk4::prelude::GtkWindowExt::set_focus(
                        &st.window,
                        Option::<&gtk4::Widget>::None,
                    );
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::Return {
                    gtk4::prelude::GtkWindowExt::set_focus(
                        &st.window,
                        Option::<&gtk4::Widget>::None,
                    );
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            if (st.drawer_box.is_visible()
                || st.drive_backdrop.is_visible()
                || st.storage_backdrop.is_visible()
                || st.switcher_backdrop.is_visible())
                && !matches!(
                    key,
                    gdk::Key::Escape
                        | gdk::Key::F1
                        | gdk::Key::F2
                        | gdk::Key::F3
                        | gdk::Key::F4
                        | gdk::Key::F11
                )
            {
                return glib::Propagation::Proceed;
            }

            match key {
                gdk::Key::Left | gdk::Key::a | gdk::Key::A => {
                    dispatch_pad_action(&st, PadAction::Left);
                    glib::Propagation::Stop
                }
                gdk::Key::Right | gdk::Key::d | gdk::Key::D => {
                    dispatch_pad_action(&st, PadAction::Right);
                    glib::Propagation::Stop
                }
                gdk::Key::Up | gdk::Key::w | gdk::Key::W => {
                    dispatch_pad_action(&st, PadAction::Up);
                    glib::Propagation::Stop
                }
                gdk::Key::Down | gdk::Key::s | gdk::Key::S => {
                    dispatch_pad_action(&st, PadAction::Down);
                    glib::Propagation::Stop
                }
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                    dispatch_pad_action(&st, PadAction::Confirm);
                    glib::Propagation::Stop
                }
                gdk::Key::Escape | gdk::Key::BackSpace => {
                    dispatch_pad_action(&st, PadAction::Back);
                    glib::Propagation::Stop
                }
                gdk::Key::x | gdk::Key::X | gdk::Key::i | gdk::Key::I => {
                    dispatch_pad_action(&st, PadAction::Info);
                    glib::Propagation::Stop
                }
                gdk::Key::y | gdk::Key::Y | gdk::Key::f | gdk::Key::F => {
                    dispatch_pad_action(&st, PadAction::Favorite);
                    glib::Propagation::Stop
                }
                gdk::Key::q | gdk::Key::Q | gdk::Key::bracketleft => {
                    dispatch_pad_action(&st, PadAction::PrevTab);
                    glib::Propagation::Stop
                }
                gdk::Key::e | gdk::Key::E | gdk::Key::bracketright | gdk::Key::Tab => {
                    dispatch_pad_action(&st, PadAction::NextTab);
                    glib::Propagation::Stop
                }
                gdk::Key::F1 => {
                    refresh_heavy_apps_ui(&st);
                    dispatch_pad_action(&st, PadAction::QuickAccess);
                    glib::Propagation::Stop
                }
                gdk::Key::F2 => {
                    dispatch_pad_action(&st, PadAction::Appearance);
                    glib::Propagation::Stop
                }
                gdk::Key::F3 => {
                    if st.storage_backdrop.is_visible() {
                        st.storage_backdrop.set_visible(false);
                        st.dim_scrim.set_visible(any_overlay_visible(&st));
                        play_ui_sound("close", st.cfg.borrow().sounds_enabled);
                    } else {
                        open_storage_manager_modal(&st);
                    }
                    glib::Propagation::Stop
                }
                gdk::Key::F4 => {
                    toggle_switcher_modal(&st);
                    glib::Propagation::Stop
                }
                gdk::Key::question | gdk::Key::h | gdk::Key::H => {
                    toggle_keys_modal(&st);
                    glib::Propagation::Stop
                }
                gdk::Key::F11 => {
                    if st.window.is_fullscreen() {
                        st.window.unfullscreen();
                    } else {
                        st.window.fullscreen();
                    }
                    glib::Propagation::Stop
                }
                gdk::Key::slash => {
                    st.search_entry.set_visible(true);
                    st.search_entry.grab_focus();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_ctl);

    // Background Linux evdev gamepad engine
    let (pad_tx, pad_rx) = mpsc::channel::<GamepadEvent>();
    *state._gamepad_guard.borrow_mut() = Some(spawn_gamepad_listener(pad_tx));
    {
        let st = Rc::clone(&state);
        glib::timeout_add_local(Duration::from_millis(24), move || {
            while let Ok(ev) = pad_rx.try_recv() {
                match ev {
                    GamepadEvent::Action(act) => dispatch_pad_action(&st, act),
                    GamepadEvent::StatusChanged(info) => update_controller_badge(&st, info),
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Async startup preparation: runs PipeWire/GPU telemetry warm-up and full
    // multi-drive + cloud Steam library scan off the main thread while the 60 FPS
    // Beastie boot intro plays (zero blank delay, smooth readiness readout).
    let (init_tx, init_rx) = mpsc::channel::<StartupMsg>();
    thread::spawn(move || {
        let _ = init_tx.send(StartupMsg::Status("Preparando áudio PipeWire e telemetria..."));
        let initial_tel = read_telemetry();
        let _ = init_tx.send(StartupMsg::Status("Escaneando biblioteca Steam (local + nuvem)..."));
        let snap = scan_steam_library_with_backend(false);
        let _ = init_tx.send(StartupMsg::Done(snap, initial_tel));
    });
    {
        let st = Rc::clone(&state);
        glib::timeout_add_local(Duration::from_millis(24), move || {
            loop {
                match init_rx.try_recv() {
                    Ok(StartupMsg::Status(msg)) => {
                        st.console_intro.set_status(msg, false);
                    }
                    Ok(StartupMsg::Done(snap, tel)) => {
                        let installed = snap.games.iter().filter(|g| g.installed).count();
                        let total = snap.games.len();
                        let should_online_sync = snap.logged_in && !snap.online_synced;
                        st.library_loading.set(false);
                        *st.snapshot.borrow_mut() = snap;
                        rebuild_library_view(&st);
                        refresh_drives_ui(&st);
                        refresh_account_ui(&st);
                        apply_telemetry(&st, &tel);
                        refresh_heavy_apps_ui(&st);
                        let ready_msg = if total > 0 {
                            format!("{installed} instalados · {total} na biblioteca · Controles ativos")
                        } else {
                            "Pronto · Modo Console ativo".to_string()
                        };
                        st.console_intro.set_status(&ready_msg, true);
                        if should_online_sync {
                            trigger_library_refresh(&st, true, false);
                        }
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        st.library_loading.set(false);
                        st.console_intro.set_status("Pronto", true);
                        return glib::ControlFlow::Break;
                    }
                }
            }
        });
    }

    // Background telemetry + live Matugen theme watcher
    let (tel_tx, tel_rx) = mpsc::channel::<TelemetrySnapshot>();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(2));
        let snap = read_telemetry();
        if tel_tx.send(snap).is_err() {
            break;
        }
    });
    {
        let st = Rc::clone(&state);
        glib::timeout_add_local(Duration::from_millis(450), move || {
            while let Ok(snap) = tel_rx.try_recv() {
                apply_telemetry(&st, &snap);
            }
            let fp = theme_fingerprint();
            if fp != *st.last_theme_fp.borrow() {
                *st.last_theme_fp.borrow_mut() = fp;
                reload_styles(&st);
            }
            glib::ControlFlow::Continue
        });
    }

    if state
        .cfg
        .borrow()
        .intro_mode
        .should_play(opts.dedicated_session, opts.force_intro)
    {
        let sfx = state.cfg.borrow().sounds_enabled;
        state.console_intro.start(
            opts.dedicated_session,
            sfx,
            "Inicializando sessão console...",
        );
    }

    window.present();
}

/// Applies strict, mathematically bounded heights for each of the 4 layouts so
/// the game catalog is ALWAYS 100% visible and scrollable on 1080p, 1440p and 4K.
fn apply_layout_stage_sizing(
    layout: BigPictureLayout,
    hero_spacer: &GtkBox,
    hero_logo: &Picture,
    library_scroll: &ScrolledWindow,
) {
    match layout {
        BigPictureLayout::Cinema => {
            hero_spacer.set_vexpand(true);
            hero_logo.set_size_request(340, 88);
            library_scroll.set_vexpand(false);
            library_scroll.set_vscrollbar_policy(gtk4::PolicyType::Never);
            library_scroll.set_min_content_height(344);
        }
        BigPictureLayout::Showcase => {
            hero_spacer.set_vexpand(false);
            hero_logo.set_size_request(260, 62);
            library_scroll.set_vexpand(true);
            library_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            library_scroll.set_min_content_height(640);
        }
        BigPictureLayout::Grid => {
            hero_spacer.set_vexpand(false);
            hero_logo.set_size_request(220, 52);
            library_scroll.set_vexpand(true);
            library_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            library_scroll.set_min_content_height(680);
        }
        BigPictureLayout::Shelf => {
            hero_spacer.set_vexpand(false);
            hero_logo.set_size_request(240, 56);
            library_scroll.set_vexpand(true);
            library_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            library_scroll.set_min_content_height(660);
        }
    }
}

/// Recursively collects visible, sensitive 10-foot interactive controls inside a modal
/// or drawer container (skipping hidden widgets and inactive `gtk4::Stack` pages).
fn collect_focusable_controls(root: &gtk4::Widget, out: &mut Vec<gtk4::Widget>) {
    if !root.is_visible() || !root.is_sensitive() {
        return;
    }
    if root.is::<Button>()
        || root.is::<gtk4::ToggleButton>()
        || root.is::<Switch>()
        || root.is::<Scale>()
        || root.is::<gtk4::CheckButton>()
    {
        if root.is_focusable() {
            out.push(root.clone());
        }
        return;
    }
    if let Some(stack) = root.downcast_ref::<Stack>() {
        if let Some(vis) = stack.visible_child() {
            collect_focusable_controls(&vis, out);
        }
        return;
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        collect_focusable_controls(&w, out);
        child = w.next_sibling();
    }
}

fn scroll_widget_into_view(target: &gtk4::Widget) {
    let mut cur = target.parent();
    while let Some(parent) = cur {
        if let Some(sw) = parent.downcast_ref::<ScrolledWindow>() {
            if let Some(child) = sw.child() {
                if let Some(bounds) = target.compute_bounds(&child) {
                    let vadj = sw.vadjustment();
                    let top = bounds.y() as f64;
                    let bot = (bounds.y() + bounds.height()) as f64;
                    let cur_v = vadj.value();
                    let page = vadj.page_size();
                    if page > 1.0 {
                        if top < cur_v + 24.0 {
                            vadj.set_value((top - 24.0).max(vadj.lower()));
                        } else if bot > cur_v + page - 24.0 {
                            let max_v = (vadj.upper() - page).max(vadj.lower());
                            vadj.set_value((bot - page + 24.0).min(max_v));
                        }
                    }
                }
            }
            break;
        }
        cur = parent.parent();
    }
}

fn focus_first_control(window: &ApplicationWindow, container: &gtk4::Widget) {
    let mut controls = Vec::new();
    collect_focusable_controls(container, &mut controls);
    if let Some(first) = controls.first() {
        first.grab_focus();
        scroll_widget_into_view(first);
    } else {
        gtk4::prelude::GtkWindowExt::set_focus(window, Option::<&gtk4::Widget>::None);
    }
}

fn step_container_focus(window: &ApplicationWindow, container: &gtk4::Widget, delta: isize) -> bool {
    let mut controls = Vec::new();
    collect_focusable_controls(container, &mut controls);
    if controls.is_empty() {
        return false;
    }
    let focused = gtk4::prelude::GtkWindowExt::focus(window);
    let cur_idx = focused
        .as_ref()
        .and_then(|f| controls.iter().position(|w| w == f));
    let len = controls.len() as isize;
    let next_idx = match cur_idx {
        Some(i) => ((i as isize + delta).rem_euclid(len)) as usize,
        None => {
            if delta >= 0 {
                0
            } else {
                controls.len() - 1
            }
        }
    };
    let target = &controls[next_idx];
    target.grab_focus();
    scroll_widget_into_view(target);
    true
}

fn activate_focused_control(window: &ApplicationWindow, container: &gtk4::Widget) -> bool {
    let mut controls = Vec::new();
    collect_focusable_controls(container, &mut controls);
    if controls.is_empty() {
        return false;
    }
    let focused = gtk4::prelude::GtkWindowExt::focus(window)
        .filter(|f| controls.iter().any(|w| w == f))
        .unwrap_or_else(|| {
            controls[0].grab_focus();
            controls[0].clone()
        });
    if let Some(btn) = focused.downcast_ref::<Button>() {
        btn.emit_clicked();
        return true;
    }
    if let Some(sw) = focused.downcast_ref::<Switch>() {
        sw.set_active(!sw.is_active());
        return true;
    }
    if let Some(tb) = focused.downcast_ref::<gtk4::ToggleButton>() {
        tb.set_active(!tb.is_active());
        return true;
    }
    if let Some(cb) = focused.downcast_ref::<gtk4::CheckButton>() {
        cb.set_active(!cb.is_active());
        return true;
    }
    false
}

fn adjust_focused_scale(window: &ApplicationWindow, container: &gtk4::Widget, delta: f64) -> bool {
    let Some(focused) = gtk4::prelude::GtkWindowExt::focus(window) else {
        return false;
    };
    let mut controls = Vec::new();
    collect_focusable_controls(container, &mut controls);
    if !controls.iter().any(|w| w == &focused) {
        return false;
    }
    if let Some(sc) = focused.downcast_ref::<Scale>() {
        let adj = sc.adjustment();
        let next = (sc.value() + delta).clamp(adj.lower(), adj.upper());
        sc.set_value(next);
        return true;
    }
    false
}

fn adjust_console_volume(st: &Rc<AppState>, delta: i32) {
    let cur = st.qa_vol_scale.value().round() as i32;
    let next = (cur + delta).clamp(0, 150) as u8;
    if delta > 0 {
        let _ = std::process::Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            .status();
    }
    set_volume_pct(next);
    st.updating_vol_slider.set(true);
    st.qa_vol_scale.set_value(next as f64);
    st.qa_vol_lbl.set_text(&format!("{next}%"));
    st.updating_vol_slider.set(false);
    show_toast(st, &format!("🔊 Volume do console: {next}%"));
}

fn toggle_console_mute(st: &Rc<AppState>) {
    toggle_mute();
    show_toast(st, "🔇 Áudio do console alternado (Mudo / Ativo)");
}

fn step_storage_drive_tab(st: &Rc<AppState>, delta: isize) {
    let total_tabs = st
        .storage_snapshot
        .borrow()
        .as_ref()
        .map(|s| s.drives.len() + 1)
        .unwrap_or(0);
    if total_tabs == 0 {
        return;
    }
    let cur = *st.storage_selected_tab.borrow() as isize;
    let next = (cur + delta).rem_euclid(total_tabs as isize) as usize;
    *st.storage_selected_tab.borrow_mut() = next;
    render_storage_manager_modal(st);
    play_ui_sound("workspace", st.cfg.borrow().sounds_enabled);
}

fn dispatch_pad_action(st: &Rc<AppState>, action: PadAction) {
    // Hard focus guard: evdev reads kernel input directly regardless of Wayland
    // window focus, so drop every gamepad action whenever Big Picture is not the
    // active focused surface (e.g. while a launched game is running in front).
    if !st.window.is_active() {
        return;
    }
    if st.console_intro.is_active() {
        st.console_intro.skip();
        return;
    }
    let sounds = st.cfg.borrow().sounds_enabled;

    // Global console chords always work regardless of active modal/drawer!
    match action {
        PadAction::VolumeUp => {
            adjust_console_volume(st, 5);
            return;
        }
        PadAction::VolumeDown => {
            adjust_console_volume(st, -5);
            return;
        }
        PadAction::ToggleMute => {
            toggle_console_mute(st);
            return;
        }
        PadAction::ToggleFullscreen => {
            if st.window.is_fullscreen() {
                st.window.unfullscreen();
            } else {
                st.window.fullscreen();
            }
            return;
        }
        PadAction::Shortcuts => {
            toggle_keys_modal(st);
            return;
        }
        PadAction::Storage => {
            if st.storage_backdrop.is_visible() {
                st.storage_backdrop.set_visible(false);
                st.dim_scrim.set_visible(any_overlay_visible(st));
                play_ui_sound("close", sounds);
            } else {
                open_storage_manager_modal(st);
            }
            return;
        }
        PadAction::Switcher => {
            toggle_switcher_modal(st);
            return;
        }
        _ => {}
    }

    if st.switcher_backdrop.is_visible() {
        match action {
            PadAction::Back => close_switcher_modal(st),
            PadAction::PrevTab => step_switcher_space_filter(st, -1),
            PadAction::NextTab => step_switcher_space_filter(st, 1),
            PadAction::Up | PadAction::Left => {
                if step_container_focus(&st.window, st.switcher_backdrop.upcast_ref(), -1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Down | PadAction::Right => {
                if step_container_focus(&st.window, st.switcher_backdrop.upcast_ref(), 1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Confirm => {
                activate_focused_control(&st.window, st.switcher_backdrop.upcast_ref());
            }
            PadAction::Info => {
                close_first_non_console_switcher_app(st);
            }
            _ => {}
        }
        return;
    }

    if st.storage_backdrop.is_visible() {
        match action {
            PadAction::Back => {
                st.storage_backdrop.set_visible(false);
                st.dim_scrim.set_visible(any_overlay_visible(st));
                play_ui_sound("close", sounds);
            }
            PadAction::PrevTab => step_storage_drive_tab(st, -1),
            PadAction::NextTab => step_storage_drive_tab(st, 1),
            PadAction::Up | PadAction::Left => {
                if step_container_focus(&st.window, st.storage_backdrop.upcast_ref(), -1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Down | PadAction::Right => {
                if step_container_focus(&st.window, st.storage_backdrop.upcast_ref(), 1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Confirm => {
                activate_focused_control(&st.window, st.storage_backdrop.upcast_ref());
            }
            _ => {}
        }
        return;
    }

    if st.qr_backdrop.is_visible() {
        match action {
            PadAction::Back => close_qr_login_modal(st),
            PadAction::Left | PadAction::Up => {
                step_container_focus(&st.window, st.qr_backdrop.upcast_ref(), -1);
            }
            PadAction::Right | PadAction::Down => {
                step_container_focus(&st.window, st.qr_backdrop.upcast_ref(), 1);
            }
            PadAction::Confirm => {
                activate_focused_control(&st.window, st.qr_backdrop.upcast_ref());
            }
            _ => {}
        }
        return;
    }

    if st.drive_backdrop.is_visible() {
        match action {
            PadAction::Back => {
                st.drive_backdrop.set_visible(false);
                st.dim_scrim.set_visible(any_overlay_visible(st));
                play_ui_sound("close", sounds);
            }
            PadAction::Up | PadAction::Left => {
                if step_container_focus(&st.window, st.drive_backdrop.upcast_ref(), -1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Down | PadAction::Right => {
                if step_container_focus(&st.window, st.drive_backdrop.upcast_ref(), 1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Confirm => {
                activate_focused_control(&st.window, st.drive_backdrop.upcast_ref());
            }
            _ => {}
        }
        return;
    }

    if st.keys_backdrop.is_visible() {
        match action {
            PadAction::Back | PadAction::Confirm => {
                st.keys_backdrop.set_visible(false);
                st.dim_scrim.set_visible(any_overlay_visible(st));
                play_ui_sound("close", sounds);
            }
            PadAction::Left | PadAction::Up => {
                step_container_focus(&st.window, st.keys_backdrop.upcast_ref(), -1);
            }
            PadAction::Right | PadAction::Down => {
                step_container_focus(&st.window, st.keys_backdrop.upcast_ref(), 1);
            }
            _ => {}
        }
        return;
    }

    if st.details_backdrop.is_visible() {
        match action {
            PadAction::Back | PadAction::Info => {
                st.details_backdrop.set_visible(false);
                st.dim_scrim.set_visible(any_overlay_visible(st));
                play_ui_sound("close", sounds);
            }
            PadAction::Up | PadAction::Left => {
                if step_container_focus(&st.window, st.details_backdrop.upcast_ref(), -1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Down | PadAction::Right => {
                if step_container_focus(&st.window, st.details_backdrop.upcast_ref(), 1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Confirm => {
                if !activate_focused_control(&st.window, st.details_backdrop.upcast_ref()) {
                    st.details_backdrop.set_visible(false);
                    st.dim_scrim.set_visible(any_overlay_visible(st));
                    primary_action_selected_game(st);
                }
            }
            _ => {}
        }
        return;
    }

    if st.drawer_box.is_visible() {
        match action {
            PadAction::Back => {
                set_drawer_page(st, None);
                play_ui_sound("close", sounds);
            }
            PadAction::QuickAccess => toggle_drawer(st, "qa"),
            PadAction::Appearance => toggle_drawer(st, "ui"),
            PadAction::PrevTab | PadAction::NextTab => {
                let next = if st.drawer_stack.visible_child_name().as_deref() == Some("qa") {
                    "ui"
                } else {
                    "qa"
                };
                set_drawer_page(st, Some(next));
                play_ui_sound("workspace", sounds);
            }
            PadAction::Up => {
                if step_container_focus(&st.window, st.drawer_stack.upcast_ref(), -1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Down => {
                if step_container_focus(&st.window, st.drawer_stack.upcast_ref(), 1) {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Left => {
                if !adjust_focused_scale(&st.window, st.drawer_stack.upcast_ref(), -5.0)
                    && step_container_focus(&st.window, st.drawer_stack.upcast_ref(), -1)
                {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Right => {
                if !adjust_focused_scale(&st.window, st.drawer_stack.upcast_ref(), 5.0)
                    && step_container_focus(&st.window, st.drawer_stack.upcast_ref(), 1)
                {
                    play_ui_sound("workspace", sounds);
                }
            }
            PadAction::Confirm => {
                activate_focused_control(&st.window, st.drawer_stack.upcast_ref());
            }
            _ => {}
        }
        return;
    }

    match action {
        PadAction::Left => move_selection(st, -1),
        PadAction::Right => move_selection(st, 1),
        PadAction::Up => {
            let step = grid_stride(st.cfg.borrow().layout);
            move_selection(st, -(step as isize));
        }
        PadAction::Down => {
            let step = grid_stride(st.cfg.borrow().layout);
            move_selection(st, step as isize);
        }
        PadAction::PagePrev => {
            let step = (grid_stride(st.cfg.borrow().layout) * 2).max(4);
            move_selection(st, -(step as isize));
        }
        PadAction::PageNext => {
            let step = (grid_stride(st.cfg.borrow().layout) * 2).max(4);
            move_selection(st, step as isize);
        }
        PadAction::Confirm => primary_action_selected_game(st),
        PadAction::Info => open_selected_details(st),
        PadAction::Favorite => toggle_selected_favorite(st),
        PadAction::PrevTab => {
            let next = st.active_tab.borrow().prev();
            set_active_tab(st, next);
        }
        PadAction::NextTab => {
            let next = st.active_tab.borrow().next();
            set_active_tab(st, next);
        }
        PadAction::QuickAccess => {
            refresh_heavy_apps_ui(st);
            toggle_drawer(st, "qa");
        }
        PadAction::Appearance => toggle_drawer(st, "ui"),
        PadAction::Back => {
            if !st.search_query.borrow().is_empty()
                || gtk4::prelude::WidgetExt::is_visible(&st.search_entry)
            {
                st.search_entry.set_text("");
                st.search_entry.set_visible(false);
                play_ui_sound("close", sounds);
            } else {
                refresh_heavy_apps_ui(st);
                toggle_drawer(st, "qa");
            }
        }
        PadAction::Storage
        | PadAction::Shortcuts
        | PadAction::VolumeUp
        | PadAction::VolumeDown
        | PadAction::ToggleMute
        | PadAction::ToggleFullscreen
        | PadAction::Switcher => {}
    }
}

fn grid_stride(layout: BigPictureLayout) -> usize {
    match layout {
        BigPictureLayout::Cinema | BigPictureLayout::Shelf => 1,
        BigPictureLayout::Showcase => 4,
        BigPictureLayout::Grid => 5,
    }
}

fn move_selection(st: &Rc<AppState>, delta: isize) {
    let len = st.filtered_ids.borrow().len();
    if len == 0 {
        return;
    }
    let cur = *st.selected_idx.borrow() as isize;
    let next = (cur + delta).clamp(0, (len - 1) as isize) as usize;
    if next != *st.selected_idx.borrow() {
        *st.selected_idx.borrow_mut() = next;
        update_selected_tile_and_hero(st);
        play_ui_sound("workspace", st.cfg.borrow().sounds_enabled);
    }
}

fn set_active_tab(st: &Rc<AppState>, tab: LibraryTab) {
    *st.active_tab.borrow_mut() = tab;
    st.display_limit.set(INITIAL_VISIBLE_TILES);
    *st.selected_idx.borrow_mut() = 0;
    for (t, btn) in &st.tab_buttons {
        if *t == tab {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }
    rebuild_library_view(st);
    play_ui_sound("workspace", st.cfg.borrow().sounds_enabled);
}

fn toggle_drawer(st: &Rc<AppState>, page: &str) {
    let sounds = st.cfg.borrow().sounds_enabled;
    let visible = st.drawer_box.is_visible();
    let cur = st.drawer_stack.visible_child_name();
    if visible && cur.as_deref() == Some(page) {
        set_drawer_page(st, None);
        play_ui_sound("close", sounds);
    } else {
        set_drawer_page(st, Some(page));
        play_ui_sound("open", sounds);
    }
}

fn set_drawer_page(st: &Rc<AppState>, page: Option<&str>) {
    match page {
        Some(p) => {
            st.drawer_stack.set_visible_child_name(p);
            st.drawer_box.set_visible(true);
            st.dim_scrim.set_visible(true);
            if p == "qa" {
                st.drawer_tab_qa.add_css_class("active");
                st.drawer_tab_ui.remove_css_class("active");
            } else {
                st.drawer_tab_ui.add_css_class("active");
                st.drawer_tab_qa.remove_css_class("active");
            }
            focus_first_control(&st.window, st.drawer_stack.upcast_ref());
        }
        None => {
            st.drawer_box.set_visible(false);
            st.dim_scrim.set_visible(any_overlay_visible(st));
        }
    }
}

fn any_overlay_visible(st: &AppState) -> bool {
    st.drawer_box.is_visible()
        || st.details_backdrop.is_visible()
        || st.keys_backdrop.is_visible()
        || st.qr_backdrop.is_visible()
        || st.drive_backdrop.is_visible()
        || st.storage_backdrop.is_visible()
        || st.switcher_backdrop.is_visible()
}

fn close_all_modals(st: &Rc<AppState>) {
    let qr_taken = st.qr_handle.borrow_mut().take();
    if let Some(h) = qr_taken {
        h.cancel();
    }
    st.details_backdrop.set_visible(false);
    st.keys_backdrop.set_visible(false);
    st.qr_backdrop.set_visible(false);
    st.drive_backdrop.set_visible(false);
    st.storage_backdrop.set_visible(false);
    st.switcher_backdrop.set_visible(false);
    st.dim_scrim.set_visible(any_overlay_visible(st));
}

fn close_switcher_modal(st: &Rc<AppState>) {
    st.switcher_backdrop.set_visible(false);
    st.dim_scrim.set_visible(any_overlay_visible(st));
    play_ui_sound("close", st.cfg.borrow().sounds_enabled);
}

fn toggle_switcher_modal(st: &Rc<AppState>) {
    if st.switcher_backdrop.is_visible() {
        close_switcher_modal(st);
    } else {
        open_switcher_modal(st);
    }
}

fn focus_switcher_default(st: &Rc<AppState>, first_card_btn: Option<gtk4::Widget>) {
    if let Some(btn) = first_card_btn {
        btn.grab_focus();
    } else {
        focus_first_control(&st.window, st.switcher_body.upcast_ref());
    }
}

fn open_switcher_modal(st: &Rc<AppState>) {
    close_all_modals(st);
    st.drawer_box.set_visible(false);
    st.switcher_space_filter.set(None);
    *st.switcher_snapshot.borrow_mut() = query_switcher_snapshot();
    let first_btn = render_switcher_modal(st);
    st.switcher_backdrop.set_visible(true);
    st.dim_scrim.set_visible(true);
    focus_switcher_default(st, first_btn);
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
}

fn step_switcher_space_filter(st: &Rc<AppState>, delta: isize) {
    let space_ids: Vec<Option<i64>> = {
        let snap = st.switcher_snapshot.borrow();
        let mut ids = vec![None];
        for sp in &snap.spaces {
            ids.push(Some(sp.id));
        }
        ids
    };
    if space_ids.len() <= 1 {
        return;
    }
    let cur = st.switcher_space_filter.get();
    let idx = space_ids.iter().position(|x| *x == cur).unwrap_or(0) as isize;
    let next = (idx + delta).rem_euclid(space_ids.len() as isize) as usize;
    st.switcher_space_filter.set(space_ids[next]);
    let first_btn = render_switcher_modal(st);
    focus_switcher_default(st, first_btn);
    play_ui_sound("workspace", st.cfg.borrow().sounds_enabled);
}

fn close_first_non_console_switcher_app(st: &Rc<AppState>) {
    let filter_ws = st.switcher_space_filter.get();
    let target = {
        let snap = st.switcher_snapshot.borrow();
        snap.apps
            .iter()
            .find(|a| {
                !a.category.is_console() && filter_ws.map(|w| a.workspace_id == w).unwrap_or(true)
            })
            .cloned()
    };
    if let Some(app) = target {
        if hypr_close_window(&app.address) {
            play_ui_sound("close", st.cfg.borrow().sounds_enabled);
            show_toast(st, &format!("Encerrando {}...", app.display_name));
            let st_ref = Rc::clone(st);
            glib::timeout_add_local_once(Duration::from_millis(240), move || {
                if st_ref.switcher_backdrop.is_visible() {
                    *st_ref.switcher_snapshot.borrow_mut() = query_switcher_snapshot();
                    let first_btn = render_switcher_modal(&st_ref);
                    focus_switcher_default(&st_ref, first_btn);
                }
            });
        }
    }
}

fn render_switcher_modal(st: &Rc<AppState>) -> Option<gtk4::Widget> {
    clear_box(&st.switcher_body);
    let snap = st.switcher_snapshot.borrow().clone();
    let filter_ws = st.switcher_space_filter.get();
    let mut first_card_btn: Option<gtk4::Widget> = None;

    // Header
    let hdr = GtkBox::new(Orientation::Horizontal, 12);
    hdr.set_valign(Align::Center);
    let hdr_left = GtkBox::new(Orientation::Vertical, 2);
    hdr_left.set_hexpand(true);
    let title = Label::new(Some("❖  ALTERNADOR DO CONSOLE"));
    title.add_css_class("bp-drawer-card-title");
    title.set_halign(Align::Start);
    let sub = Label::new(Some(
        "A / Enter: Retomar  •  X: Encerrar app  •  LB / RB: Filtrar espaços  •  B / Esc: Fechar",
    ));
    sub.add_css_class("bp-hint");
    sub.set_halign(Align::Start);
    hdr_left.append(&title);
    hdr_left.append(&sub);

    let count_lbl = Label::new(Some(&format!(
        "{} ativo(s) • {} espaço(s)",
        snap.apps.len(),
        snap.spaces.len()
    )));
    count_lbl.add_css_class("bp-meta-tag-accent");

    let btn_refresh = Button::with_label("↻ Atualizar");
    btn_refresh.add_css_class("bp-chrome-btn");
    {
        let st_r = Rc::clone(st);
        btn_refresh.connect_clicked(move |_| {
            *st_r.switcher_snapshot.borrow_mut() = query_switcher_snapshot();
            let first_btn = render_switcher_modal(&st_r);
            focus_switcher_default(&st_r, first_btn);
        });
    }

    let btn_close = Button::with_label("✕ Fechar");
    btn_close.add_css_class("bp-chrome-btn");
    {
        let st_c = Rc::clone(st);
        btn_close.connect_clicked(move |_| close_switcher_modal(&st_c));
    }

    hdr.append(&hdr_left);
    hdr.append(&count_lbl);
    hdr.append(&btn_refresh);
    hdr.append(&btn_close);
    st.switcher_body.append(&hdr);

    // Console Spaces Strip (only occupied spaces + "+ Novo Espaço")
    let spaces_row = GtkBox::new(Orientation::Horizontal, 8);
    let btn_all = Button::with_label(&format!("Todos ({})", snap.apps.len()));
    btn_all.add_css_class("bp-drive-tab");
    if filter_ws.is_none() {
        btn_all.add_css_class("active");
    }
    {
        let st_a = Rc::clone(st);
        btn_all.connect_clicked(move |_| {
            st_a.switcher_space_filter.set(None);
            let first_btn = render_switcher_modal(&st_a);
            focus_switcher_default(&st_a, first_btn);
        });
    }
    spaces_row.append(&btn_all);

    for sp in &snap.spaces {
        let icon = if sp.has_game {
            "🎮 "
        } else if sp.has_console {
            "◈ "
        } else {
            ""
        };
        let cur_tag = if sp.is_active { " • atual" } else { "" };
        let b = Button::with_label(&format!(
            "{icon}Espaço {} ({}){cur_tag}",
            sp.id, sp.window_count
        ));
        b.add_css_class("bp-drive-tab");
        if filter_ws == Some(sp.id) {
            b.add_css_class("active");
        }
        let sp_id = sp.id;
        let st_sp = Rc::clone(st);
        b.connect_clicked(move |_| {
            if st_sp.switcher_space_filter.get() == Some(sp_id) {
                hypr_focus_workspace(sp_id);
                close_switcher_modal(&st_sp);
            } else {
                st_sp.switcher_space_filter.set(Some(sp_id));
                let first_btn = render_switcher_modal(&st_sp);
                focus_switcher_default(&st_sp, first_btn);
            }
        });
        spaces_row.append(&b);
    }

    if snap.hyprland_connected {
        let next_id = snap.next_empty_space_id;
        let btn_new_sp = Button::with_label(&format!("+ Espaço {next_id}"));
        btn_new_sp.add_css_class("bp-drive-tab");
        btn_new_sp.set_tooltip_text(Some("Abrir novo espaço limpo no compositor"));
        let st_n = Rc::clone(st);
        btn_new_sp.connect_clicked(move |_| {
            if hypr_focus_workspace(next_id) {
                show_toast(&st_n, &format!("Trocado para Espaço {next_id}"));
                close_switcher_modal(&st_n);
            }
        });
        spaces_row.append(&btn_new_sp);
    }
    st.switcher_body.append(&spaces_row);

    // Running Apps / Games Cards
    let list_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    let cards_col = GtkBox::new(Orientation::Vertical, 10);
    cards_col.set_margin_end(4);

    let visible_apps: Vec<_> = snap
        .apps
        .iter()
        .filter(|a| filter_ws.map(|w| a.workspace_id == w).unwrap_or(true))
        .collect();

    if !snap.hyprland_connected {
        let empty = make_drawer_card("Compositor Hyprland não detectado");
        let l = Label::new(Some(
            "O Alternador do Console usa o IPC nativo do Hyprland para listar, retomar e encerrar jogos e apps.",
        ));
        l.add_css_class("bp-hint");
        l.set_wrap(true);
        l.set_halign(Align::Start);
        empty.append(&l);
        cards_col.append(&empty);
    } else if visible_apps.is_empty() {
        let empty = make_drawer_card("Nenhum app ativo neste espaço");
        let l = Label::new(Some(
            "Inicie um jogo na biblioteca ou abra um aplicativo rápido na barra inferior.",
        ));
        l.add_css_class("bp-hint");
        l.set_halign(Align::Start);
        empty.append(&l);
        cards_col.append(&empty);
    } else {
        for app in visible_apps {
            let card = GtkBox::new(Orientation::Horizontal, 14);
            card.add_css_class(if app.category.is_game() {
                "bp-switcher-card-game"
            } else {
                "bp-switcher-card"
            });
            card.set_valign(Align::Center);

            let glyph = Label::new(Some(app.category.glyph()));
            glyph.add_css_class("bp-switcher-glyph");
            glyph.set_width_chars(2);
            card.append(&glyph);

            let info = GtkBox::new(Orientation::Vertical, 5);
            info.set_hexpand(true);

            let title_lbl = Label::new(Some(&app.display_name));
            title_lbl.add_css_class("bp-switcher-title");
            title_lbl.set_halign(Align::Start);
            title_lbl.set_hexpand(true);
            title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            let meta_line = GtkBox::new(Orientation::Horizontal, 8);
            meta_line.set_valign(Align::Center);

            let cat_badge = Label::new(Some(app.category.badge()));
            cat_badge.add_css_class(if app.category.is_game() {
                "bp-switcher-badge-game"
            } else {
                "bp-switcher-badge"
            });
            meta_line.append(&cat_badge);

            let ws_badge = Label::new(Some(&format!("Espaço {}", app.workspace_id)));
            ws_badge.add_css_class("bp-switcher-badge");
            meta_line.append(&ws_badge);

            if app.fullscreen {
                let fs_badge = Label::new(Some("TELA CHEIA"));
                fs_badge.add_css_class("bp-switcher-badge");
                meta_line.append(&fs_badge);
            }

            let sub_lbl = Label::new(Some(&format!("{}  •  PID {}", app.class, app.pid)));
            sub_lbl.add_css_class("bp-switcher-sub");
            sub_lbl.set_halign(Align::Start);
            sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta_line.append(&sub_lbl);

            info.append(&title_lbl);
            info.append(&meta_line);
            card.append(&info);

            let acts = GtkBox::new(Orientation::Horizontal, 8);
            acts.set_valign(Align::Center);

            let resume_label = if app.category.is_console() {
                "▶ Voltar"
            } else if app.category == AppCategory::Game {
                "▶ Retomar Jogo"
            } else {
                "▶ Focar"
            };
            let btn_focus = Button::with_label(resume_label);
            btn_focus.add_css_class(if app.category.is_game() {
                "bp-btn-primary"
            } else {
                "bp-action-row"
            });
            if first_card_btn.is_none() {
                first_card_btn = Some(btn_focus.clone().upcast());
            }
            {
                let addr = app.address.clone();
                let is_console = app.category.is_console();
                let name = app.display_name.clone();
                let st_f = Rc::clone(st);
                btn_focus.connect_clicked(move |_| {
                    if is_console {
                        close_switcher_modal(&st_f);
                        return;
                    }
                    if hypr_focus_window(&addr) {
                        play_ui_sound("open", st_f.cfg.borrow().sounds_enabled);
                        show_toast(&st_f, &format!("Retomando {name}"));
                        close_switcher_modal(&st_f);
                    }
                });
            }
            acts.append(&btn_focus);

            if !app.category.is_console() && app.workspace_id != snap.active_workspace_id {
                let btn_bring = Button::with_label("↳ Trazer Aqui");
                btn_bring.add_css_class("bp-action-row");
                let addr = app.address.clone();
                let active_ws = snap.active_workspace_id;
                let name = app.display_name.clone();
                let st_m = Rc::clone(st);
                btn_bring.connect_clicked(move |_| {
                    if move_window_to_workspace(&addr, active_ws) {
                        hypr_focus_window(&addr);
                        show_toast(&st_m, &format!("{name} movido para Espaço {active_ws}"));
                        close_switcher_modal(&st_m);
                    }
                });
                acts.append(&btn_bring);
            }

            if !app.category.is_console() {
                let btn_kill = Button::with_label("✕ Encerrar");
                btn_kill.add_css_class("bp-danger-row");
                let addr = app.address.clone();
                let name = app.display_name.clone();
                let st_k = Rc::clone(st);
                btn_kill.connect_clicked(move |_| {
                    if hypr_close_window(&addr) {
                        play_ui_sound("close", st_k.cfg.borrow().sounds_enabled);
                        show_toast(&st_k, &format!("Encerrando {name}..."));
                        let st_ref = Rc::clone(&st_k);
                        glib::timeout_add_local_once(Duration::from_millis(240), move || {
                            if st_ref.switcher_backdrop.is_visible() {
                                *st_ref.switcher_snapshot.borrow_mut() = query_switcher_snapshot();
                                let first_btn = render_switcher_modal(&st_ref);
                                focus_switcher_default(&st_ref, first_btn);
                            }
                        });
                    }
                });
                acts.append(&btn_kill);
            }

            card.append(&acts);
            cards_col.append(&card);
        }
    }

    list_scroll.set_child(Some(&cards_col));
    st.switcher_body.append(&list_scroll);

    // Footer: Console Companion Quick Launchers (PS5 Control Center bar)
    let companions = discover_companion_tools();
    if !companions.is_empty() {
        let comp_row = GtkBox::new(Orientation::Horizontal, 8);
        let comp_lbl = Label::new(Some("ACESSO RÁPIDO:"));
        comp_lbl.add_css_class("bp-drawer-card-title");
        comp_lbl.set_valign(Align::Center);
        comp_row.append(&comp_lbl);

        for tool in companions {
            let b = Button::with_label(&format!("{}  {}", tool.glyph, tool.label));
            b.add_css_class("bp-action-row");
            let snap_c = snap.clone();
            let st_t = Rc::clone(st);
            b.connect_clicked(move |_| match focus_or_launch_companion(&tool, &snap_c) {
                Ok(msg) => {
                    play_ui_sound("open", st_t.cfg.borrow().sounds_enabled);
                    show_toast(&st_t, &msg);
                    close_switcher_modal(&st_t);
                }
                Err(e) => show_toast(&st_t, &e),
            });
            comp_row.append(&b);
        }
        st.switcher_body.append(&comp_row);
    }

    first_card_btn
}

fn toggle_keys_modal(st: &Rc<AppState>) {
    let sounds = st.cfg.borrow().sounds_enabled;
    let show = !st.keys_backdrop.is_visible();
    if show {
        close_all_modals(st);
        st.drawer_box.set_visible(false);
        st.keys_backdrop.set_visible(true);
        st.dim_scrim.set_visible(true);
        focus_first_control(&st.window, st.keys_backdrop.upcast_ref());
        play_ui_sound("open", sounds);
    } else {
        st.keys_backdrop.set_visible(false);
        st.dim_scrim.set_visible(any_overlay_visible(st));
        play_ui_sound("close", sounds);
    }
}

fn build_keybinds_card<F: Fn() + 'static>(
    dedicated: bool,
    with_quick_actions: bool,
    on_close: F,
) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 14);
    card.add_css_class("bp-modal");

    let hdr = GtkBox::new(Orientation::Horizontal, 10);
    let hdr_left = GtkBox::new(Orientation::Vertical, 3);
    hdr_left.set_hexpand(true);
    let kicker = Label::new(Some("CONSULTA RÁPIDA DE CONTROLES"));
    kicker.add_css_class("bp-hero-kicker");
    kicker.set_halign(Align::Start);
    let title = Label::new(Some(if dedicated {
        "Atalhos do Console Big Picture (0% Desktop)"
    } else {
        "Atalhos do Console Big Picture"
    }));
    title.add_css_class("bp-drawer-card-title");
    title.set_halign(Align::Start);
    hdr_left.append(&kicker);
    hdr_left.append(&title);

    let badge = Label::new(Some(if dedicated {
        "0% DESKTOP"
    } else {
        "MODO CONSOLE"
    }));
    badge.add_css_class("bp-meta-tag-accent");
    badge.set_valign(Align::Center);

    let btn_close = Button::with_label("Fechar [Esc]");
    btn_close.add_css_class("bp-chrome-btn");
    btn_close.set_valign(Align::Center);
    btn_close.connect_clicked(move |_| on_close());

    hdr.append(&hdr_left);
    hdr.append(&badge);
    hdr.append(&btn_close);
    card.append(&hdr);

    let cols = Grid::new();
    cols.set_column_spacing(18);
    cols.set_row_spacing(12);
    cols.set_column_homogeneous(true);

    let col_pad = make_drawer_card("Controle Gamepad (evdev — 100% sem teclado)");
    let pad_rows = [
        ("D-Pad / Analógico", "Navegar biblioteca, gavetas, discos e modais"),
        ("A / ✕   (Enter)", "Jogar, instalar ou ativar botão focado"),
        ("B / ○   (Esc)", "Voltar / fechar gaveta ou modal"),
        ("X / □   (I)", "Detalhes do jogo, Mover Disco & SHA-1"),
        ("Y / △   (F)", "Adicionar ou remover dos Favoritos"),
        ("LB / RB  (Q / E)", "Trocar abas (Biblioteca, Gavetas e Discos)"),
        ("LT / RT", "Pular página rápida no catálogo"),
        ("Start / Menu (F1)", "Gaveta Sistema (Conta QR, Áudio, Energia)"),
        ("Select / View (F2)", "Gaveta Visual (4 Layouts & 12 Materiais)"),
        ("L3  ou  Guide + Y", "Gestor de Armazenamento (F3)"),
        ("Guide + LB / RB", "Alternador do Console — Jogos & Espaços (F4)"),
        ("R3 / Guide / Sel+Start", "Abrir ou fechar esta tela de Atalhos (?)"),
        ("Guide + ↑/↓ · X · B", "Volume ±5% (ou LT/RT) · Mudo · Tela Cheia"),
    ];
    append_keybind_rows(&col_pad, &pad_rows);

    let col_sys = make_drawer_card("Teclado & Sessão Dedicada (0% Desktop)");
    let sys_rows = [
        ("/ (Barra)", "Filtrar jogos pelo nome ou AppID"),
        ("?  ou  H", "Abrir / fechar esta lista de atalhos"),
        ("F3", "Gestor de Armazenamento (Discos, Mover, Cache)"),
        ("F4  ou  Super + Tab", "Alternador do Console (Apps ativos & Espaços)"),
        ("F11", "Alternar modo tela cheia / janela"),
        ("Super + K / H", "Abrir HUD de atalhos mesmo sobre o jogo"),
        ("Super + O", "Abrir Mixer Áudio Soberano (PipeWire)"),
        ("Super + Enter", "Abrir terminal de emergência"),
        ("Super + B", "Reabrir / focar Soberano Big Picture"),
        ("Super + F  /  Q", "Tela cheia / Fechar janela ativa"),
        ("Super + Shift + Q", "Sair da sessão (volta para a tela de login)"),
        ("Super + Ctrl + R", "Reiniciar computador"),
    ];
    append_keybind_rows(&col_sys, &sys_rows);

    cols.attach(&col_pad, 0, 0, 1, 1);
    cols.attach(&col_sys, 1, 0, 1, 1);
    card.append(&cols);

    if with_quick_actions {
        let act_row = GtkBox::new(Orientation::Horizontal, 8);
        let b_audio = make_action_btn("Abrir Áudio Soberano", false);
        let b_exit = make_action_btn("Sair pro Login", false);
        let b_reboot = make_action_btn("Reiniciar PC", true);

        b_audio.connect_clicked(move |_| open_audio_manager());
        b_exit.connect_clicked(move |_| exit_dedicated_session());
        b_reboot.connect_clicked(move |_| run_power_action("reboot"));

        act_row.append(&b_audio);
        act_row.append(&b_exit);
        act_row.append(&b_reboot);
        card.append(&act_row);
    }

    card
}

fn append_keybind_rows(parent: &GtkBox, rows: &[(&str, &str)]) {
    let grid = Grid::new();
    grid.set_row_spacing(7);
    grid.set_column_spacing(12);
    for (idx, (kbd, desc)) in rows.iter().enumerate() {
        let k = Label::new(Some(kbd));
        k.add_css_class("bp-keycap");
        k.set_halign(Align::Start);
        k.set_valign(Align::Center);
        let d = Label::new(Some(desc));
        d.add_css_class("bp-hint");
        d.set_halign(Align::Start);
        d.set_wrap(true);
        d.set_xalign(0.0);
        d.set_hexpand(true);
        grid.attach(&k, 0, idx as i32, 1, 1);
        grid.attach(&d, 1, idx as i32, 1, 1);
    }
    parent.append(&grid);
}

fn reload_styles(st: &Rc<AppState>) {
    let css = build_css(&st.cfg.borrow());
    st.css_provider.load_from_string(&css);
    for da in &st.swatch_areas {
        da.queue_draw();
    }
    st.cpu_meter.widget.queue_draw();
    st.ram_meter.widget.queue_draw();
    st.gpu_meter.widget.queue_draw();
    st.dl_meter.widget.queue_draw();
    st.qr_canvas.widget.queue_draw();
}

fn sync_appearance_buttons(st: &Rc<AppState>) {
    let cfg = st.cfg.borrow();
    for (lay, btn) in &st.layout_btns {
        if *lay == cfg.layout {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }
    for (slug, btn) in &st.mat_btns {
        if slug.eq_ignore_ascii_case(&cfg.material) {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }
}

fn rebuild_library_view(st: &Rc<AppState>) {
    clear_box(&st.library_host);
    st.tile_buttons.borrow_mut().clear();
    st.tile_overlays.borrow_mut().clear();
    *st.active_hscroll.borrow_mut() = None;

    let tab = *st.active_tab.borrow();
    let q = st.search_query.borrow().trim().to_ascii_lowercase();
    let favs = st.cfg.borrow().favorites.clone();
    let layout = st.cfg.borrow().layout;

    let all_matching: Vec<SteamGame> = st
        .snapshot
        .borrow()
        .games
        .iter()
        .filter(|g| {
            let tab_ok = match tab {
                LibraryTab::All => true,
                LibraryTab::Installed => g.installed,
                LibraryTab::Cloud => !g.installed,
                LibraryTab::Recent => g.last_played > 0 || g.playtime_minutes > 0,
                LibraryTab::Favorites => favs.contains(&g.app_id),
                LibraryTab::Proton => g.platform == GamePlatform::WindowsProton,
                LibraryTab::Native => g.platform == GamePlatform::LinuxNative,
            };
            let q_ok = q.is_empty()
                || g.name.to_ascii_lowercase().contains(&q)
                || g.app_id.to_string().contains(&q);
            tab_ok && q_ok
        })
        .cloned()
        .collect();

    let total_matching = all_matching.len();
    let cap = if q.is_empty() {
        st.display_limit.get().max(INITIAL_VISIBLE_TILES)
    } else {
        120
    };
    let games: Vec<SteamGame> = all_matching.into_iter().take(cap).collect();
    let remaining = total_matching.saturating_sub(games.len());

    let ids: Vec<u32> = games.iter().map(|g| g.app_id).collect();
    *st.filtered_ids.borrow_mut() = ids;
    if games.is_empty() {
        *st.selected_idx.borrow_mut() = 0;
        let msg = if st.library_loading.get() {
            "Preparando biblioteca Steam (local + nuvem)..."
        } else if tab == LibraryTab::Cloud && !st.snapshot.borrow().logged_in {
            "Nenhum jogo na nuvem em cache — clique em '⬡ Entrar' (QR Code) para sincronizar sua conta Steam."
        } else {
            "Nenhum jogo neste filtro — troque a aba com LB/RB ou limpe a busca."
        };
        let empty = Label::new(Some(msg));
        empty.add_css_class("bp-hint");
        empty.set_halign(Align::Start);
        st.library_host.append(&empty);
        update_selected_tile_and_hero(st);
        return;
    }

    if *st.selected_idx.borrow() >= games.len() {
        *st.selected_idx.borrow_mut() = 0;
    }

    match layout {
        BigPictureLayout::Cinema => {
            let heading = Label::new(Some(&format!(
                "{}  ·  {} TÍTULOS",
                tab.label().to_uppercase(),
                total_matching
            )));
            heading.add_css_class("bp-section-title");
            heading.set_halign(Align::Start);
            st.library_host.append(&heading);

            let strip = GtkBox::new(Orientation::Horizontal, 18);
            strip.set_margin_top(6);
            strip.set_margin_bottom(14);
            strip.set_margin_start(4);
            strip.set_margin_end(4);
            for (idx, g) in games.iter().enumerate() {
                let tile = build_edge_poster_tile(st, g, idx, 200, 284, false);
                strip.append(&tile);
                st.tile_buttons.borrow_mut().push((g.app_id, tile));
            }
            if remaining > 0 {
                strip.append(&make_load_more_tile(st, remaining, 184, 284));
            }
            let hscroll = ScrolledWindow::builder()
                .child(&strip)
                .vscrollbar_policy(gtk4::PolicyType::Never)
                .hscrollbar_policy(gtk4::PolicyType::Automatic)
                .min_content_height(310)
                .build();
            *st.active_hscroll.borrow_mut() = Some(hscroll.clone());
            st.library_host.append(&hscroll);
        }
        BigPictureLayout::Showcase | BigPictureLayout::Grid => {
            let landscape = layout == BigPictureLayout::Showcase;
            let (cols, pw, ph) = if landscape {
                (4, 420, 224)
            } else {
                (6, 228, 326)
            };
            let heading = Label::new(Some(&format!(
                "{}  ·  {} TÍTULOS",
                tab.label().to_uppercase(),
                total_matching
            )));
            heading.add_css_class("bp-section-title");
            heading.set_halign(Align::Start);
            st.library_host.append(&heading);

            let flow = FlowBox::new();
            flow.set_selection_mode(SelectionMode::None);
            flow.set_max_children_per_line(cols);
            flow.set_min_children_per_line(2);
            flow.set_row_spacing(18);
            flow.set_column_spacing(18);
            flow.set_homogeneous(false);
            flow.set_halign(Align::Start);
            flow.set_margin_top(6);
            flow.set_margin_bottom(16);

            for (idx, g) in games.iter().enumerate() {
                let tile = build_edge_poster_tile(st, g, idx, pw, ph, landscape);
                flow.insert(&tile, -1);
                st.tile_buttons.borrow_mut().push((g.app_id, tile));
            }
            if remaining > 0 {
                flow.insert(&make_load_more_tile(st, remaining, pw, ph), -1);
            }
            st.library_host.append(&flow);
        }
        BigPictureLayout::Shelf => {
            let recent: Vec<(usize, &SteamGame)> = games
                .iter()
                .enumerate()
                .filter(|(_, g)| g.last_played > 0 || g.playtime_minutes > 0)
                .take(8)
                .collect();
            if !recent.is_empty() {
                append_shelf_row(st, "CONTINUAR JOGANDO", &recent, false, 0);
            }
            let fav_list: Vec<(usize, &SteamGame)> = games
                .iter()
                .enumerate()
                .filter(|(_, g)| favs.contains(&g.app_id))
                .collect();
            if !fav_list.is_empty() {
                append_shelf_row(st, "FAVORITOS", &fav_list, false, 0);
            }
            let all_list: Vec<(usize, &SteamGame)> = games.iter().enumerate().collect();
            append_shelf_row(st, "BIBLIOTECA COMPLETA", &all_list, true, remaining);
        }
    }

    update_selected_tile_and_hero(st);
    trigger_missing_art_fetch(st, &games);
}

fn make_load_more_tile(st: &Rc<AppState>, remaining: usize, w: i32, h: i32) -> Button {
    let btn = Button::with_label(&format!("+ Mostrar mais\n({remaining} restantes)"));
    btn.add_css_class("bp-load-more-tile");
    btn.set_size_request(w, h);
    let st_c = Rc::clone(st);
    btn.connect_clicked(move |_| {
        let cur = st_c.display_limit.get();
        st_c.display_limit.set(cur.saturating_add(VISIBLE_TILES_STEP));
        play_ui_sound("workspace", st_c.cfg.borrow().sounds_enabled);
        rebuild_library_view(&st_c);
    });
    btn
}

fn append_shelf_row(
    st: &Rc<AppState>,
    title: &str,
    items: &[(usize, &SteamGame)],
    register_focus: bool,
    remaining: usize,
) {
    let hdr = Label::new(Some(title));
    hdr.add_css_class("bp-section-title");
    hdr.set_halign(Align::Start);
    st.library_host.append(&hdr);

    let row = GtkBox::new(Orientation::Horizontal, 16);
    row.set_margin_top(4);
    row.set_margin_bottom(10);
    row.set_margin_start(4);
    for (idx, g) in items {
        let tile = build_edge_poster_tile(st, g, *idx, 188, 266, false);
        row.append(&tile);
        if register_focus {
            st.tile_buttons.borrow_mut().push((g.app_id, tile));
        }
    }
    if register_focus && remaining > 0 {
        row.append(&make_load_more_tile(st, remaining, 188, 266));
    }
    let sc = ScrolledWindow::builder()
        .child(&row)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .min_content_height(288)
        .build();
    if register_focus {
        *st.active_hscroll.borrow_mut() = Some(sc.clone());
    }
    st.library_host.append(&sc);
}

/// Edge-to-edge full-bleed poster tile (`Overflow::Hidden`, zero inner bezel,
/// bottom gradient caption + crisp glowing focus accent bar).
fn build_edge_poster_tile(
    st: &Rc<AppState>,
    game: &SteamGame,
    idx: usize,
    w: i32,
    h: i32,
    landscape: bool,
) -> Button {
    let btn = Button::new();
    btn.add_css_class("bp-game-tile");
    btn.set_size_request(w, h);
    btn.set_halign(Align::Start);
    btn.set_valign(Align::Start);
    btn.set_hexpand(false);
    btn.set_vexpand(false);
    btn.set_overflow(Overflow::Hidden);

    let ov = Overlay::new();
    ov.set_size_request(w, h);
    ov.set_overflow(Overflow::Hidden);

    let art_choice = if landscape {
        game.art
            .header
            .as_ref()
            .or(game.art.hero.as_ref())
            .or(game.art.cover.as_ref())
    } else {
        game.art.cover.as_ref().or(game.art.header.as_ref())
    };

    if let Some(art_path) = art_choice {
        if let Some(tex) = load_scaled_texture(st, art_path, w * 2, h * 2) {
            let pic = Picture::for_paintable(&tex);
            pic.set_content_fit(ContentFit::Cover);
            pic.set_can_shrink(true);
            pic.set_size_request(w, h);
            ov.set_child(Some(&pic));
        } else {
            ov.set_child(Some(&poster_fallback(&game.name, w, h)));
        }
    } else {
        ov.set_child(Some(&poster_fallback(&game.name, w, h)));
    }

    st.tile_overlays
        .borrow_mut()
        .insert(game.app_id, (ov.clone(), w, h, landscape));

    let scrim = GtkBox::new(Orientation::Vertical, 0);
    scrim.add_css_class("bp-tile-scrim");
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    ov.add_overlay(&scrim);

    let is_fav = st.cfg.borrow().favorites.contains(&game.app_id);
    let downloading_pct = st
        .active_download
        .borrow()
        .as_ref()
        .filter(|d| d.app_id == game.app_id)
        .map(|d| d.percent);

    let (badge_text, badge_css) = if let Some(pct) = downloading_pct {
        (format!("⬇ {:.0}%", pct), "bp-tile-badge-dl")
    } else if !game.installed {
        let t = if is_fav {
            "★ ☁ NUVEM".to_string()
        } else {
            "☁ NUVEM".to_string()
        };
        (t, "bp-tile-badge-cloud")
    } else {
        let t = if is_fav {
            format!("★ {}", game.platform.badge())
        } else {
            game.platform.badge().to_string()
        };
        (t, "bp-tile-badge")
    };
    let badge = Label::new(Some(&badge_text));
    badge.add_css_class(badge_css);
    badge.set_halign(Align::End);
    badge.set_valign(Align::Start);
    badge.set_margin_top(10);
    badge.set_margin_end(10);
    ov.add_overlay(&badge);

    let cap_wrap = GtkBox::new(Orientation::Vertical, 0);
    cap_wrap.set_valign(Align::End);
    cap_wrap.set_hexpand(true);

    let text_col = GtkBox::new(Orientation::Vertical, 2);
    text_col.set_margin_start(12);
    text_col.set_margin_end(12);
    text_col.set_margin_bottom(10);

    let lbl = Label::new(Some(&game.name));
    lbl.add_css_class("bp-tile-title");
    lbl.set_halign(Align::Start);
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    lbl.set_max_width_chars(22);

    let sub_text = if game.installed {
        format!(
            "{}  ·  {}",
            format_playtime(game.playtime_minutes),
            format_bytes(game.size_on_disk)
        )
    } else if game.playtime_minutes > 0 {
        format!("{}  ·  Na nuvem", format_playtime(game.playtime_minutes))
    } else {
        "Na nuvem  ·  Pronto p/ baixar".to_string()
    };
    let sub = Label::new(Some(&sub_text));
    sub.add_css_class("bp-tile-sub");
    sub.set_halign(Align::Start);
    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    text_col.append(&lbl);
    text_col.append(&sub);
    cap_wrap.append(&text_col);

    let focus_bar = GtkBox::new(Orientation::Horizontal, 0);
    focus_bar.add_css_class("bp-tile-focus-bar");
    focus_bar.set_hexpand(true);
    cap_wrap.append(&focus_bar);

    ov.add_overlay(&cap_wrap);
    btn.set_child(Some(&ov));

    let st_c = Rc::clone(st);
    btn.connect_clicked(move |_| {
        let already = *st_c.selected_idx.borrow() == idx;
        *st_c.selected_idx.borrow_mut() = idx;
        update_selected_tile_and_hero(&st_c);
        if already {
            primary_action_selected_game(&st_c);
        } else {
            play_ui_sound("workspace", st_c.cfg.borrow().sounds_enabled);
        }
    });

    btn
}

fn poster_fallback(name: &str, w: i32, h: i32) -> GtkBox {
    let bx = GtkBox::new(Orientation::Vertical, 0);
    bx.add_css_class("bp-poster-fallback");
    bx.set_size_request(w, h);
    let initials: String = name
        .split_whitespace()
        .take(3)
        .filter_map(|w| w.chars().next())
        .collect();
    let l = Label::new(Some(&initials.to_uppercase()));
    l.add_css_class("bp-hero-title");
    l.set_vexpand(true);
    l.set_valign(Align::Center);
    bx.append(&l);
    bx
}

fn update_selected_tile_and_hero(st: &Rc<AppState>) {
    let sel = *st.selected_idx.borrow();
    let mut active_btn: Option<Button> = None;
    let tiles = st.tile_buttons.borrow();
    for (idx, (_, btn)) in tiles.iter().enumerate() {
        if idx == sel {
            btn.add_css_class("selected");
            active_btn = Some(btn.clone());
        } else {
            btn.remove_css_class("selected");
        }
    }
    drop(tiles);

    if let Some(btn) = active_btn {
        scroll_tile_into_view(st, &btn);
    }

    let Some(game) = selected_game(st) else {
        st.bg_hero_picture.set_paintable(Option::<&gdk::Texture>::None);
        st.hero_logo.set_visible(false);
        st.hero_kicker.set_text("BIBLIOTECA STEAM");
        st.hero_title.set_text(if st.library_loading.get() {
            "Carregando biblioteca Steam..."
        } else {
            "Nenhum jogo instalado"
        });
        st.hero_title.set_visible(true);
        clear_box(&st.hero_meta_box);
        st.btn_play.set_sensitive(false);
        st.btn_fav.set_sensitive(false);
        st.btn_details.set_sensitive(false);
        st.btn_folder.set_sensitive(false);
        return;
    };

    st.btn_play.set_sensitive(true);
    st.btn_fav.set_sensitive(true);
    st.btn_details.set_sensitive(true);
    st.btn_folder.set_visible(game.installed);
    st.btn_folder.set_sensitive(game.installed);

    let active_dl_pct = st
        .active_download
        .borrow()
        .as_ref()
        .filter(|d| d.app_id == game.app_id)
        .map(|d| d.percent);
    let paused_dl_pct = st
        .paused_download
        .borrow()
        .as_ref()
        .filter(|d| d.app_id == game.app_id)
        .map(|d| d.percent);

    if let Some(pct) = active_dl_pct {
        st.btn_play.set_label(&format!("⬇   BAIXANDO {:.0}%", pct));
    } else if let Some(pct) = paused_dl_pct {
        st.btn_play.set_label(&format!("▶   RETOMAR {:.0}%", pct));
    } else if game.installed {
        st.btn_play.set_label("▶   JOGAR");
    } else {
        st.btn_play.set_label("⬇   INSTALAR");
    }

    if let Some(hero_path) = game
        .art
        .hero
        .as_ref()
        .or(game.art.header.as_ref())
        .or(game.art.cover.as_ref())
    {
        if let Some(tex) = load_scaled_texture(st, hero_path, 1920, 1080) {
            st.bg_hero_picture.set_paintable(Some(&tex));
        } else {
            st.bg_hero_picture.set_paintable(Option::<&gdk::Texture>::None);
        }
    } else {
        st.bg_hero_picture.set_paintable(Option::<&gdk::Texture>::None);
    }

    let is_fav = st.cfg.borrow().favorites.contains(&game.app_id);
    let state_tag = if active_dl_pct.is_some() {
        "BAIXANDO VIA STEAM CDN"
    } else if paused_dl_pct.is_some() {
        "DOWNLOAD PAUSADO (SHA-1 RESUME)"
    } else if game.installed {
        "INSTALADO"
    } else {
        "NA NUVEM STEAM"
    };
    st.hero_kicker.set_text(&if is_fav {
        format!("★ FAVORITO  ·  {state_tag}  ·  {}", game.platform.badge())
    } else {
        format!("{state_tag}  ·  {}", game.platform.badge())
    });

    let (max_lw, max_lh) = match st.cfg.borrow().layout {
        BigPictureLayout::Cinema => (360, 88),
        BigPictureLayout::Showcase => (270, 62),
        BigPictureLayout::Grid => (220, 52),
        BigPictureLayout::Shelf => (250, 58),
    };

    if let Some(ref logo_path) = game.art.logo {
        if let Some(tex) = load_cropped_logo_texture(st, logo_path, max_lw, max_lh) {
            st.hero_logo.set_size_request(tex.width().min(max_lw), tex.height().min(max_lh));
            st.hero_logo.set_paintable(Some(&tex));
            st.hero_logo.set_visible(true);
            st.hero_title.set_text(&game.name);
            st.hero_title.set_visible(false);
        } else {
            st.hero_logo.set_visible(false);
            st.hero_title.set_text(&game.name);
            st.hero_title.set_visible(true);
        }
    } else {
        st.hero_logo.set_visible(false);
        st.hero_title.set_text(&game.name);
        st.hero_title.set_visible(true);
    }

    st.btn_fav
        .set_label(if is_fav { "★  Favorito" } else { "☆  Favoritar" });

    clear_box(&st.hero_meta_box);
    let meta_text = if game.installed {
        let drive_label = st
            .snapshot
            .borrow()
            .drives
            .iter()
            .find(|d| d.path == game.library_root)
            .map(|d| d.label.clone())
            .unwrap_or_else(|| "Steam".into());
        format!(
            "{}   •   {}   •   {}",
            format_playtime(game.playtime_minutes),
            format_bytes(game.size_on_disk),
            drive_label
        )
    } else {
        format!(
            "{}   •   Pronto para baixar direto no SSD (0 launcher)",
            format_playtime(game.playtime_minutes),
        )
    };
    let meta_lbl = Label::new(Some(&meta_text));
    meta_lbl.add_css_class("bp-hero-meta");
    st.hero_meta_box.append(&meta_lbl);
}

fn scroll_tile_into_view(st: &Rc<AppState>, tile: &Button) {
    // Vertical auto-scroll inside main catalog ScrolledWindow
    if let Some(rect) = tile.compute_bounds(&st.library_host) {
        let adj = st.library_scroll.vadjustment();
        let top = rect.y() as f64;
        let bottom = (rect.y() + rect.height()) as f64;
        let cur = adj.value();
        let page = adj.page_size();
        if page > 10.0 {
            if top < cur {
                adj.set_value((top - 24.0).max(0.0));
            } else if bottom > cur + page {
                adj.set_value((bottom - page + 24.0).max(0.0));
            }
        }
    }
    // Horizontal auto-scroll inside Cinema / Shelf horizontal strip
    if let Some(hscroll) = st.active_hscroll.borrow().as_ref() {
        if let Some(child) = hscroll.child() {
            if let Some(rect) = tile.compute_bounds(&child) {
                let adj = hscroll.hadjustment();
                let left = rect.x() as f64;
                let right = (rect.x() + rect.width()) as f64;
                let cur = adj.value();
                let page = adj.page_size();
                if page > 10.0 {
                    if left < cur {
                        adj.set_value((left - 24.0).max(0.0));
                    } else if right > cur + page {
                        adj.set_value((right - page + 24.0).max(0.0));
                    }
                }
            }
        }
    }
}

fn selected_game(st: &Rc<AppState>) -> Option<SteamGame> {
    let sel = *st.selected_idx.borrow();
    let app_id = *st.filtered_ids.borrow().get(sel)?;
    st.snapshot
        .borrow()
        .games
        .iter()
        .find(|g| g.app_id == app_id)
        .cloned()
}

fn primary_action_selected_game(st: &Rc<AppState>) {
    let Some(game) = selected_game(st) else {
        return;
    };
    if let Some(dl) = st.active_download.borrow().as_ref() {
        if dl.app_id == game.app_id {
            show_toast(
                st,
                &format!(
                    "⬇ {} já está baixando ({:.1}%). Use o banner acima para pausar ou cancelar.",
                    dl.game_name, dl.percent
                ),
            );
            return;
        }
    }
    let paused_match = st
        .paused_download
        .borrow()
        .as_ref()
        .filter(|p| p.app_id == game.app_id)
        .cloned();
    if let Some(paused) = paused_match {
        st.paused_download.borrow_mut().take();
        start_download_now(st, paused.app_id, paused.game_name, paused.drive);
        return;
    }
    if game.installed {
        play_ui_sound("open", st.cfg.borrow().sounds_enabled);
        match launch_steam_game(game.app_id) {
            Ok(msg) => show_toast(st, &format!("▶ {} — {msg}", game.name)),
            Err(e) => {
                play_ui_sound("error", st.cfg.borrow().sounds_enabled);
                show_toast(st, &e);
            }
        }
    } else {
        start_install_flow(st, game, false);
    }
}

fn toggle_selected_favorite(st: &Rc<AppState>) {
    let Some(game) = selected_game(st) else {
        return;
    };
    let added = st.cfg.borrow_mut().toggle_favorite(game.app_id);
    play_ui_sound("theme", st.cfg.borrow().sounds_enabled);
    rebuild_library_view(st);
    let msg = if added {
        format!("★ {} adicionado aos Favoritos", game.name)
    } else {
        format!("☆ {} removido dos Favoritos", game.name)
    };
    show_toast(st, &msg);
}

fn open_selected_details(st: &Rc<AppState>) {
    let Some(game) = selected_game(st) else {
        return;
    };
    clear_box(&st.details_body);

    let title = Label::new(Some(&game.name));
    title.add_css_class("bp-hero-kicker");
    title.set_halign(Align::Start);
    st.details_body.append(&title);

    let info_text = if game.installed {
        format!(
            "AppID: {}\nStatus: Instalado localmente\nPlataforma: {}\nTamanho em disco: {}\nTempo jogado: {}\nBiblioteca: {}\nPasta: {}",
            game.app_id,
            game.platform.badge(),
            format_bytes(game.size_on_disk),
            format_playtime(game.playtime_minutes),
            game.library_root.display(),
            game.install_dir.display(),
        )
    } else {
        format!(
            "AppID: {}\nStatus: Na nuvem Steam (download direto via CDN, sem abrir launcher)\nPlataforma: {}\nTempo jogado: {}",
            game.app_id,
            game.platform.badge(),
            format_playtime(game.playtime_minutes),
        )
    };
    let info = Label::new(Some(&info_text));
    info.set_xalign(0.0);
    info.set_wrap(true);
    info.add_css_class("bp-hint");
    st.details_body.append(&info);

    let inline_status = Label::new(Some(""));
    inline_status.add_css_class("bp-metric-val");
    inline_status.set_halign(Align::Start);
    inline_status.set_wrap(true);
    inline_status.set_visible(false);
    st.details_body.append(&inline_status);

    let has_backend = st.snapshot.borrow().has_soberano_steam;
    let drive_count = st.snapshot.borrow().drives.len();

    if game.installed {
        let row1 = GtkBox::new(Orientation::Horizontal, 8);
        let b_play = Button::with_label("▶  Jogar Agora");
        b_play.add_css_class("bp-play-btn");
        let b_update = make_action_btn("↻ Atualizar (CDN)", false);
        let b_verify = make_action_btn("✓ Verificar SHA-1", false);
        let b_folder = make_action_btn("Pasta", false);
        row1.append(&b_play);
        row1.append(&b_update);
        row1.append(&b_verify);
        row1.append(&b_folder);
        st.details_body.append(&row1);

        let row2 = GtkBox::new(Orientation::Horizontal, 8);
        if has_backend && drive_count > 1 {
            let b_move = make_action_btn("⇄ Mover de Disco", false);
            let st_mv = Rc::clone(st);
            let game_mv = game.clone();
            b_move.connect_clicked(move |_| {
                st_mv.details_backdrop.set_visible(false);
                st_mv.dim_scrim.set_visible(any_overlay_visible(&st_mv));
                open_move_drive_picker_modal(
                    &st_mv,
                    game_mv.app_id,
                    game_mv.name.clone(),
                    game_mv.library_root.clone(),
                    game_mv.size_on_disk,
                );
            });
            row2.append(&b_move);
        }
        let b_uninstall = make_action_btn("✕ Desinstalar", true);
        let b_close = make_action_btn("Fechar [Esc]", false);
        row2.append(&b_uninstall);
        row2.append(&b_close);
        st.details_body.append(&row2);

        let st1 = Rc::clone(st);
        b_play.connect_clicked(move |_| {
            st1.details_backdrop.set_visible(false);
            st1.dim_scrim.set_visible(any_overlay_visible(&st1));
            primary_action_selected_game(&st1);
        });

        let st_up = Rc::clone(st);
        let game_up = game.clone();
        b_update.connect_clicked(move |_| {
            st_up.details_backdrop.set_visible(false);
            st_up.dim_scrim.set_visible(any_overlay_visible(&st_up));
            start_install_flow(&st_up, game_up.clone(), true);
        });

        let st2 = Rc::clone(st);
        let aid = game.app_id;
        let lbl_ver = inline_status.clone();
        let b_ver_ref = b_verify.clone();
        b_verify.connect_clicked(move |_| {
            if !has_backend {
                show_toast(&st2, "Verificação SHA-1 integrada requer soberano-steam-rs.");
                return;
            }
            b_ver_ref.set_sensitive(false);
            lbl_ver.set_text("Verificando hashes SHA-1 dos arquivos do jogo em 2º plano...");
            lbl_ver.set_visible(true);
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = tx.send(verify_steam_game_headless(aid));
            });
            let st_poll = Rc::clone(&st2);
            let lbl_p = lbl_ver.clone();
            let b_p = b_ver_ref.clone();
            glib::timeout_add_local(Duration::from_millis(100), move || match rx.try_recv() {
                Ok(Ok(rep)) => {
                    b_p.set_sensitive(true);
                    let msg = if let Some(err) = rep.message {
                        format!("⚠ {err}")
                    } else if rep.ok {
                        format!(
                            "✓ Íntegro: {}/{} arquivos SHA-1 validados (0 corrompidos).",
                            rep.ok_files, rep.checked_files
                        )
                    } else {
                        format!(
                            "⚠ Verificação encontrou {} faltando e {} corrompidos ({}/{} OK) — use 'Atualizar (CDN)' para reparar.",
                            rep.missing, rep.corrupt, rep.ok_files, rep.checked_files
                        )
                    };
                    lbl_p.set_text(&msg);
                    lbl_p.set_visible(true);
                    show_toast(&st_poll, &msg);
                    glib::ControlFlow::Break
                }
                Ok(Err(e)) => {
                    b_p.set_sensitive(true);
                    lbl_p.set_text(&format!("⚠ {e}"));
                    lbl_p.set_visible(true);
                    show_toast(&st_poll, &e);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    b_p.set_sensitive(true);
                    glib::ControlFlow::Break
                }
            });
        });

        let st3 = Rc::clone(st);
        let dir = game.install_dir.clone();
        b_folder.connect_clicked(move |_| {
            if let Err(e) = open_game_folder(&dir) {
                show_toast(&st3, &e);
            }
        });

        let st4 = Rc::clone(st);
        let game_un = game.clone();
        b_uninstall.connect_clicked(move |_| {
            if !has_backend {
                show_toast(&st4, "Desinstalação integrada requer soberano-steam-rs.");
                return;
            }
            st4.details_backdrop.set_visible(false);
            st4.dim_scrim.set_visible(any_overlay_visible(&st4));
            confirm_uninstall_game(&st4, game_un.clone());
        });

        let st5 = Rc::clone(st);
        b_close.connect_clicked(move |_| {
            st5.details_backdrop.set_visible(false);
            st5.dim_scrim.set_visible(any_overlay_visible(&st5));
            play_ui_sound("close", st5.cfg.borrow().sounds_enabled);
        });
    } else {
        let row1 = GtkBox::new(Orientation::Horizontal, 8);
        let b_install = Button::with_label("⬇  Instalar Agora");
        b_install.add_css_class("bp-play-btn");
        row1.append(&b_install);
        if has_backend && drive_count > 1 {
            let b_pick_drv = make_action_btn("💾 Escolher SSD", false);
            let st_pd = Rc::clone(st);
            let game_pd = game.clone();
            b_pick_drv.connect_clicked(move |_| {
                st_pd.details_backdrop.set_visible(false);
                st_pd.dim_scrim.set_visible(any_overlay_visible(&st_pd));
                let (logged, drvs) = {
                    let s = st_pd.snapshot.borrow();
                    (s.logged_in, s.drives.clone())
                };
                if !logged {
                    st_pd.pending_install_after_login.set(Some(game_pd.app_id));
                    open_qr_login_modal(&st_pd);
                } else {
                    open_drive_picker_modal(&st_pd, game_pd.clone(), drvs);
                }
            });
            row1.append(&b_pick_drv);
        }
        let b_fav = make_action_btn(
            if st.cfg.borrow().favorites.contains(&game.app_id) {
                "★ Remover Favorito"
            } else {
                "☆ Favoritar"
            },
            false,
        );
        let b_close = make_action_btn("Fechar [Esc]", false);
        row1.append(&b_fav);
        row1.append(&b_close);
        st.details_body.append(&row1);

        let st1 = Rc::clone(st);
        let game_c = game.clone();
        b_install.connect_clicked(move |_| {
            st1.details_backdrop.set_visible(false);
            st1.dim_scrim.set_visible(any_overlay_visible(&st1));
            start_install_flow(&st1, game_c.clone(), false);
        });
        let st2 = Rc::clone(st);
        b_fav.connect_clicked(move |_| {
            st2.details_backdrop.set_visible(false);
            st2.dim_scrim.set_visible(any_overlay_visible(&st2));
            toggle_selected_favorite(&st2);
        });
        let st3 = Rc::clone(st);
        b_close.connect_clicked(move |_| {
            st3.details_backdrop.set_visible(false);
            st3.dim_scrim.set_visible(any_overlay_visible(&st3));
            play_ui_sound("close", st3.cfg.borrow().sounds_enabled);
        });
    }

    st.dim_scrim.set_visible(true);
    st.details_backdrop.set_visible(true);
    focus_first_control(&st.window, st.details_backdrop.upcast_ref());
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
}

fn refresh_account_ui(st: &Rc<AppState>) {
    let (has_backend, logged_in, account, installed, cloud) = {
        let snap = st.snapshot.borrow();
        let inst = snap.games.iter().filter(|g| g.installed).count();
        let cld = snap.games.len().saturating_sub(inst);
        (
            snap.has_soberano_steam,
            snap.logged_in,
            snap.account_name.clone(),
            inst,
            cld,
        )
    };

    if !has_backend {
        st.btn_account.set_label("⬡ Modo Local");
        st.btn_account.remove_css_class("connected");
        st.qa_account_lbl.set_text(&format!(
            "Backend soberano-steam-rs não instalado (modo local ativo: {installed} jogos). Instale o módulo opcional para login QR e downloads direto no Big Picture."
        ));
        st.qa_account_btn.set_label("Módulo Opcional");
        st.qa_account_btn.remove_css_class("bp-danger-row");
        st.qa_account_btn.add_css_class("bp-action-row");
        st.qa_sync_btn.set_sensitive(false);
    } else if logged_in {
        let short_name: String = if account.is_empty() {
            "Steam".into()
        } else {
            account.chars().take(14).collect()
        };
        st.btn_account.set_label(&format!("● {short_name}"));
        st.btn_account.add_css_class("connected");
        st.qa_account_lbl.set_text(&format!(
            "Conectado como '{account}' · {installed} instalados · {cloud} na nuvem (downloads diretos via CDN sem abrir launcher)."
        ));
        st.qa_account_btn.set_label("Desconectar Conta");
        st.qa_account_btn.remove_css_class("bp-action-row");
        st.qa_account_btn.add_css_class("bp-danger-row");
        st.qa_sync_btn.set_sensitive(!st.online_sync_running.get());
    } else {
        st.btn_account.set_label("⬡ Entrar Steam");
        st.btn_account.remove_css_class("connected");
        st.qa_account_lbl.set_text(&format!(
            "Não conectado · {installed} instalados · {cloud} títulos em cache local. Conecte via Steam Guard QR Code para sincronizar toda a conta e baixar direto no SSD."
        ));
        st.qa_account_btn.set_label("Entrar Steam (QR)");
        st.qa_account_btn.remove_css_class("bp-danger-row");
        st.qa_account_btn.add_css_class("bp-action-row");
        st.qa_sync_btn.set_sensitive(true);
    }
}

fn open_qr_login_modal(st: &Rc<AppState>) {
    let prev_qr = st.qr_handle.borrow_mut().take();
    if let Some(prev) = prev_qr {
        prev.cancel();
    }
    st.details_backdrop.set_visible(false);
    st.keys_backdrop.set_visible(false);
    st.drive_backdrop.set_visible(false);
    st.drawer_box.set_visible(false);

    st.qr_canvas.clear();
    st.qr_status_lbl.set_text("Conectando aos servidores Steam CM...");
    st.dim_scrim.set_visible(true);
    st.qr_backdrop.set_visible(true);
    focus_first_control(&st.window, st.qr_backdrop.upcast_ref());
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);

    let (handle, rx) = match spawn_qr_auth_stream() {
        Ok(pair) => pair,
        Err(e) => {
            st.qr_status_lbl.set_text(&e);
            show_toast(st, &e);
            return;
        }
    };
    *st.qr_handle.borrow_mut() = Some(handle);

    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(80), move || {
        if !st_poll.qr_backdrop.is_visible() {
            return glib::ControlFlow::Break;
        }
        loop {
            match rx.try_recv() {
                Ok(QrAuthEvent::Status(msg)) => {
                    st_poll.qr_status_lbl.set_text(&msg);
                }
                Ok(QrAuthEvent::Qr { rows, .. }) => {
                    st_poll.qr_canvas.set_rows(rows);
                    st_poll
                        .qr_status_lbl
                        .set_text("Escaneie o QR Code com o app Steam Mobile no celular...");
                }
                Ok(QrAuthEvent::Tapped(msg)) => {
                    st_poll.qr_status_lbl.set_text(&msg);
                    play_ui_sound("workspace", st_poll.cfg.borrow().sounds_enabled);
                }
                Ok(QrAuthEvent::Authenticated { account_name, .. }) => {
                    st_poll.qr_handle.borrow_mut().take();
                    st_poll.qr_backdrop.set_visible(false);
                    st_poll.dim_scrim.set_visible(any_overlay_visible(&st_poll));
                    play_ui_sound("theme", st_poll.cfg.borrow().sounds_enabled);
                    show_toast(
                        &st_poll,
                        &format!("✓ Conectado à Steam como '{account_name}'! Sincronizando biblioteca..."),
                    );
                    {
                        let mut snap = st_poll.snapshot.borrow_mut();
                        snap.logged_in = true;
                        snap.account_name = account_name;
                    }
                    refresh_account_ui(&st_poll);
                    trigger_library_refresh(&st_poll, true, false);
                    if let Some(pending_id) = st_poll.pending_install_after_login.take() {
                        let maybe_game = st_poll
                            .snapshot
                            .borrow()
                            .games
                            .iter()
                            .find(|g| g.app_id == pending_id)
                            .cloned();
                        if let Some(g) = maybe_game {
                            start_install_flow(&st_poll, g, false);
                        }
                    }
                    return glib::ControlFlow::Break;
                }
                Ok(QrAuthEvent::Error(msg)) => {
                    st_poll.qr_handle.borrow_mut().take();
                    st_poll.qr_status_lbl.set_text(&format!("⚠ {msg}"));
                    play_ui_sound("error", st_poll.cfg.borrow().sounds_enabled);
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    st_poll.qr_handle.borrow_mut().take();
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn close_qr_login_modal(st: &Rc<AppState>) {
    let qr_taken = st.qr_handle.borrow_mut().take();
    if let Some(h) = qr_taken {
        h.cancel();
    }
    st.pending_install_after_login.set(None);
    st.qr_backdrop.set_visible(false);
    st.dim_scrim.set_visible(any_overlay_visible(st));
    play_ui_sound("close", st.cfg.borrow().sounds_enabled);
}

fn start_install_flow(st: &Rc<AppState>, game: SteamGame, is_update: bool) {
    let (has_backend, logged_in, drives) = {
        let snap = st.snapshot.borrow();
        (snap.has_soberano_steam, snap.logged_in, snap.drives.clone())
    };
    if !has_backend {
        show_toast(
            st,
            "Downloads integrados requerem o módulo opcional soberano-steam-rs.",
        );
        return;
    }
    if st.active_download.borrow().is_some() {
        show_toast(
            st,
            "Já existe um download em andamento. Aguarde concluir ou cancele no banner acima.",
        );
        return;
    }
    if !logged_in {
        st.pending_install_after_login.set(Some(game.app_id));
        show_toast(
            st,
            "Conecte sua conta Steam via QR Code para baixar este jogo direto no SSD.",
        );
        open_qr_login_modal(st);
        return;
    }
    if is_update && !game.library_root.as_os_str().is_empty() {
        start_download_now(st, game.app_id, game.name, Some(game.library_root));
        return;
    }
    if let Some(ref def_path) = st.cfg.borrow().default_install_drive.clone() {
        if let Some(found) = drives.iter().find(|d| d.path.to_string_lossy() == *def_path) {
            show_toast(
                st,
                &format!("★ Usando disco padrão '{}' para '{}'.", found.label, game.name),
            );
            start_download_now(st, game.app_id, game.name, Some(found.path.clone()));
            return;
        }
    }
    if drives.len() > 1 {
        open_drive_picker_modal(st, game, drives);
    } else {
        let target = drives.first().map(|d| d.path.clone());
        start_download_now(st, game.app_id, game.name, target);
    }
}

fn open_drive_picker_modal(st: &Rc<AppState>, game: SteamGame, drives: Vec<SteamDrive>) {
    clear_box(&st.drive_body);

    let kicker = Label::new(Some("ESCOLHER DISCO / SSD DE INSTALAÇÃO"));
    kicker.add_css_class("bp-hero-kicker");
    kicker.set_halign(Align::Start);
    let title = Label::new(Some(&format!("Onde instalar '{}'?", game.name)));
    title.add_css_class("bp-drawer-card-title");
    title.set_halign(Align::Start);
    title.set_wrap(true);

    st.drive_body.append(&kicker);
    st.drive_body.append(&title);

    let default_drv = st.cfg.borrow().default_install_drive.clone();
    for drv in drives {
        let is_default = default_drv
            .as_deref()
            .map(|p| p == drv.path.to_string_lossy())
            .unwrap_or(false);
        let used = drv.total_bytes.saturating_sub(drv.free_bytes);
        let frac = if drv.total_bytes > 0 {
            used as f64 / drv.total_bytes as f64
        } else {
            0.0
        };
        let btn = Button::new();
        btn.add_css_class("bp-swatch-btn");
        if is_default {
            btn.add_css_class("active");
        }
        let col = GtkBox::new(Orientation::Vertical, 4);
        let top = GtkBox::new(Orientation::Horizontal, 8);
        let label_txt = if is_default {
            format!("★ {} (Padrão)", drv.label)
        } else {
            drv.label.clone()
        };
        let lbl = Label::new(Some(&label_txt));
        lbl.add_css_class("bp-swatch-title");
        lbl.set_halign(Align::Start);
        lbl.set_hexpand(true);
        let free_lbl = Label::new(Some(&format!(
            "{} livres · {} jogos",
            format_bytes(drv.free_bytes),
            drv.game_count
        )));
        free_lbl.add_css_class("bp-meta-tag-accent");
        top.append(&lbl);
        top.append(&free_lbl);

        let path_lbl = Label::new(Some(&drv.path.display().to_string()));
        path_lbl.add_css_class("bp-swatch-sub");
        path_lbl.set_halign(Align::Start);
        path_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

        let meter = FillMeter::new(frac);
        col.append(&top);
        col.append(&meter.widget);
        col.append(&path_lbl);
        btn.set_child(Some(&col));

        let st_c = Rc::clone(st);
        let aid = game.app_id;
        let gname = game.name.clone();
        let target_path = drv.path.clone();
        btn.connect_clicked(move |_| {
            st_c.drive_backdrop.set_visible(false);
            st_c.dim_scrim.set_visible(any_overlay_visible(&st_c));
            start_download_now(&st_c, aid, gname.clone(), Some(target_path.clone()));
        });
        st.drive_body.append(&btn);
    }

    let btn_cancel = make_action_btn("Cancelar [Esc]", false);
    let st_c = Rc::clone(st);
    btn_cancel.connect_clicked(move |_| {
        st_c.drive_backdrop.set_visible(false);
        st_c.dim_scrim.set_visible(any_overlay_visible(&st_c));
        play_ui_sound("close", st_c.cfg.borrow().sounds_enabled);
    });
    st.drive_body.append(&btn_cancel);

    st.dim_scrim.set_visible(true);
    st.drive_backdrop.set_visible(true);
    focus_first_control(&st.window, st.drive_backdrop.upcast_ref());
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
}

fn start_download_now(
    st: &Rc<AppState>,
    app_id: u32,
    game_name: String,
    drive: Option<PathBuf>,
) {
    let resolved_drive = drive.or_else(|| {
        st.snapshot
            .borrow()
            .drives
            .iter()
            .max_by_key(|d| d.free_bytes)
            .map(|d| d.path.clone())
    });
    let paused_prev = st.paused_download.borrow_mut().take();
    if let (Some(prev), Some(ref new_drive)) = (paused_prev.as_ref(), resolved_drive.as_ref()) {
        if prev.app_id == app_id {
            if let Some(ref old_drive) = prev.drive {
                if old_drive != *new_drive {
                    match discard_paused_staging(old_drive, prev.app_id) {
                        Ok(freed) => {
                            show_toast(
                                st,
                                &format!(
                                    "⇄ Disco alterado para {} ({} de staging anterior removido).",
                                    new_drive.display(),
                                    format_bytes(freed)
                                ),
                            );
                        }
                        Err(err) => {
                            *st.paused_download.borrow_mut() = Some(prev.clone());
                            st.dl_status_lbl
                                .set_text(&format!("⚠ Falha ao limpar staging antigo: {err}"));
                            play_ui_sound("error", st.cfg.borrow().sounds_enabled);
                            show_toast(
                                st,
                                &format!("⚠ Não foi possível trocar o disco de '{}': {err}", prev.game_name),
                            );
                            return;
                        }
                    }
                }
            }
        } else {
            *st.paused_download.borrow_mut() = Some(prev.clone());
        }
    } else if let Some(prev) = paused_prev {
        if prev.app_id != app_id {
            *st.paused_download.borrow_mut() = Some(prev);
        }
    }
    let (handle, rx) = match spawn_install_stream(app_id, resolved_drive.as_deref()) {
        Ok(pair) => pair,
        Err(e) => {
            play_ui_sound("error", st.cfg.borrow().sounds_enabled);
            show_toast(st, &e);
            return;
        }
    };

    let drv_tag = resolved_drive
        .as_ref()
        .map(|p| {
            p.to_string_lossy()
                .trim_end_matches("/SteamLibrary")
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("SSD")
                .to_string()
        })
        .unwrap_or_else(|| "SSD".to_string());
    *st.active_download.borrow_mut() = Some(ActiveDownload {
        app_id,
        game_name: game_name.clone(),
        drive: resolved_drive,
        percent: 0.0,
        bytes_done: 0,
        bytes_total: 0,
        is_move: false,
        handle,
    });
    st.btn_dl_pause.set_label("⏸ Pausar");
    st.btn_dl_pause.remove_css_class("bp-btn-primary");
    st.btn_dl_pause.add_css_class("bp-action-row");
    st.btn_dl_pause.set_visible(true);
    st.btn_dl_drive.set_visible(false);
    st.btn_dl_cancel.set_label("✕ Cancelar");
    st.dl_title_lbl
        .set_text(&format!("⬇ Baixando: {game_name} → {drv_tag}"));
    st.dl_meta_lbl.set_text("0.0%");
    st.dl_status_lbl.set_text("Conectando ao Steam CM e consultando PICS/CDN...");
    st.dl_meter.set_fraction(0.0);
    st.dl_banner.set_visible(true);
    update_selected_tile_and_hero(st);
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);

    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(120), move || {
        let still_ours = st_poll
            .active_download
            .borrow()
            .as_ref()
            .map(|d| d.app_id == app_id)
            .unwrap_or(false);
        if !still_ours {
            return glib::ControlFlow::Break;
        }
        loop {
            match rx.try_recv() {
                Ok(InstallEvent::Progress {
                    game_name: gn,
                    bytes_done,
                    bytes_total,
                    speed_bps,
                    percent,
                    status,
                    ..
                }) => {
                    if let Some(dl) = st_poll.active_download.borrow_mut().as_mut() {
                        if !gn.is_empty() && !gn.starts_with("App ") {
                            dl.game_name = gn.clone();
                        }
                        dl.percent = percent;
                        dl.bytes_done = bytes_done;
                        dl.bytes_total = bytes_total;
                    }
                    let shown_name = st_poll
                        .active_download
                        .borrow()
                        .as_ref()
                        .map(|d| d.game_name.clone())
                        .unwrap_or_else(|| game_name.clone());
                    st_poll
                        .dl_title_lbl
                        .set_text(&format!("⬇ Baixando: {shown_name} → {drv_tag}"));
                    let meta = if bytes_total > 0 {
                        format!(
                            "{:.1}%  ·  {}  ·  {} / {}",
                            percent,
                            format_speed(speed_bps),
                            format_bytes(bytes_done),
                            format_bytes(bytes_total)
                        )
                    } else {
                        format!("{:.1}%", percent)
                    };
                    st_poll.dl_meta_lbl.set_text(&meta);
                    st_poll.dl_status_lbl.set_text(&status);
                    st_poll.dl_meter.set_fraction(percent / 100.0);
                    if selected_game(&st_poll).map(|g| g.app_id) == Some(app_id) {
                        st_poll
                            .btn_play
                            .set_label(&format!("⬇   BAIXANDO {:.0}%", percent));
                    }
                }
                Ok(InstallEvent::Finished {
                    game_name: gn,
                    library_root,
                    ..
                }) => {
                    st_poll.active_download.borrow_mut().take();
                    st_poll.dl_banner.set_visible(false);
                    play_ui_sound("theme", st_poll.cfg.borrow().sounds_enabled);
                    let label = if gn.is_empty() { game_name.clone() } else { gn };
                    show_toast(
                        &st_poll,
                        &format!(
                            "✓ '{}' instalado em {}! Pronto para jogar.",
                            label,
                            library_root.display()
                        ),
                    );
                    trigger_library_refresh(&st_poll, false, false);
                    return glib::ControlFlow::Break;
                }
                Ok(InstallEvent::Paused { library_root, .. }) => {
                    if let Some(p) = st_poll.paused_download.borrow_mut().as_mut() {
                        if p.drive.is_none() && !library_root.as_os_str().is_empty() {
                            p.drive = Some(library_root);
                        }
                    }
                    return glib::ControlFlow::Break;
                }
                Ok(InstallEvent::AuthRequired { message, .. }) => {
                    st_poll.active_download.borrow_mut().take();
                    st_poll.dl_banner.set_visible(false);
                    st_poll.pending_install_after_login.set(Some(app_id));
                    show_toast(&st_poll, &message);
                    open_qr_login_modal(&st_poll);
                    return glib::ControlFlow::Break;
                }
                Ok(InstallEvent::Error { message, .. }) => {
                    let was_active = st_poll.active_download.borrow_mut().take().is_some();
                    st_poll.dl_banner.set_visible(false);
                    if was_active {
                        play_ui_sound("error", st_poll.cfg.borrow().sounds_enabled);
                        show_toast(&st_poll, &format!("⚠ Download interrompido: {message}"));
                        update_selected_tile_and_hero(&st_poll);
                    }
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let was_active = st_poll.active_download.borrow_mut().take().is_some();
                    st_poll.dl_banner.set_visible(false);
                    if was_active {
                        update_selected_tile_and_hero(&st_poll);
                    }
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn toggle_pause_resume_download(st: &Rc<AppState>) {
    // Drop RefMut immediately before touching widgets or spawning resume
    let active = st.active_download.borrow_mut().take();
    if let Some(dl) = active {
        if dl.is_move {
            *st.active_download.borrow_mut() = Some(dl);
            show_toast(st, "Movimentação entre discos não pode ser pausada — use Cancelar.");
            return;
        }
        let paused = PausedDownload {
            app_id: dl.app_id,
            game_name: dl.game_name.clone(),
            drive: dl.drive.clone(),
            percent: dl.percent,
            bytes_done: dl.bytes_done,
            bytes_total: dl.bytes_total,
        };
        *st.paused_download.borrow_mut() = Some(paused.clone());
        dl.handle.pause();

        st.dl_title_lbl
            .set_text(&format!("⏸ Pausado: {}", paused.game_name));
        let meta = if paused.bytes_total > 0 {
            format!(
                "{:.1}%  ·  {} / {}",
                paused.percent,
                format_bytes(paused.bytes_done),
                format_bytes(paused.bytes_total)
            )
        } else {
            format!("{:.1}%", paused.percent)
        };
        st.dl_meta_lbl.set_text(&meta);
        st.dl_status_lbl.set_text(
            "Download pausado no staging — clique em ▶ Retomar para continuar via SHA-1 sem perder progresso.",
        );
        st.dl_meter.set_fraction(paused.percent / 100.0);
        st.btn_dl_pause.set_label("▶ Retomar");
        st.btn_dl_pause.remove_css_class("bp-action-row");
        st.btn_dl_pause.add_css_class("bp-btn-primary");
        st.btn_dl_drive
            .set_visible(st.snapshot.borrow().drives.len() > 1);
        st.btn_dl_cancel.set_label("✕ Descartar");
        st.dl_banner.set_visible(true);
        play_ui_sound("workspace", st.cfg.borrow().sounds_enabled);
        show_toast(
            st,
            &format!(
                "⏸ Download de '{}' pausado em {:.1}% (progresso preservado).",
                paused.game_name, paused.percent
            ),
        );
        rebuild_library_view(st);
        return;
    }

    let paused = st.paused_download.borrow_mut().take();
    if let Some(p) = paused {
        start_download_now(st, p.app_id, p.game_name, p.drive);
    }
}

fn switch_paused_download_drive(st: &Rc<AppState>) {
    let paused = st.paused_download.borrow().clone();
    let Some(p) = paused else { return };
    let (drives, game_opt) = {
        let snap = st.snapshot.borrow();
        (
            snap.drives.clone(),
            snap.games.iter().find(|g| g.app_id == p.app_id).cloned(),
        )
    };
    if drives.len() <= 1 {
        show_toast(st, "Apenas 1 biblioteca Steam detectada.");
        return;
    }
    let game = game_opt.unwrap_or_else(|| SteamGame {
        app_id: p.app_id,
        name: p.game_name.clone(),
        installed: false,
        install_dir: PathBuf::new(),
        library_root: p.drive.clone().unwrap_or_default(),
        size_on_disk: 0,
        last_played: 0,
        playtime_minutes: 0,
        platform: crate::steam::GamePlatform::Unknown,
        art: crate::steam::GameArt::default(),
    });
    open_drive_picker_modal(st, game, drives);
}

fn cancel_active_download(st: &Rc<AppState>) {
    // Drop the RefMut BEFORE rebuilding the library/hero UI (which borrows `active_download`)!
    let taken = st.active_download.borrow_mut().take();
    if let Some(dl) = taken {
        let name = dl.game_name.clone();
        let was_move = dl.is_move;
        dl.handle.cancel();
        st.dl_banner.set_visible(false);
        st.btn_dl_pause.set_visible(true);
        st.btn_dl_pause.set_label("⏸ Pausar");
        st.btn_dl_pause.remove_css_class("bp-btn-primary");
        st.btn_dl_pause.add_css_class("bp-action-row");
        st.btn_dl_drive.set_visible(false);
        st.btn_dl_cancel.set_label("✕ Cancelar");
        play_ui_sound("close", st.cfg.borrow().sounds_enabled);
        if was_move {
            show_toast(
                st,
                &format!("Movimentação de '{name}' cancelada (instalação original intacta)."),
            );
        } else {
            show_toast(st, &format!("Download de '{name}' cancelado."));
        }
        rebuild_library_view(st);
        return;
    }

    // Also allow discarding a paused download cleanly (wiping its staging folder to reclaim disk).
    // NEVER report success if staging removal failed — keep paused state and surface the real error!
    let paused = st.paused_download.borrow_mut().take();
    if let Some(p) = paused {
        let discard_res = match p.drive.as_deref() {
            Some(d) => discard_paused_staging(d, p.app_id),
            None => Ok(0),
        };
        match discard_res {
            Ok(freed) => {
                st.dl_banner.set_visible(false);
                st.btn_dl_pause.set_label("⏸ Pausar");
                st.btn_dl_pause.remove_css_class("bp-btn-primary");
                st.btn_dl_pause.add_css_class("bp-action-row");
                st.btn_dl_drive.set_visible(false);
                st.btn_dl_cancel.set_label("✕ Cancelar");
                play_ui_sound("close", st.cfg.borrow().sounds_enabled);
                if freed > 0 {
                    show_toast(
                        st,
                        &format!(
                            "Staging de '{}' removido ({} liberados).",
                            p.game_name,
                            format_bytes(freed)
                        ),
                    );
                } else {
                    show_toast(
                        st,
                        &format!("Download pausado de '{}' cancelado (nenhum staging pendente).", p.game_name),
                    );
                }
                rebuild_library_view(st);
            }
            Err(err) => {
                *st.paused_download.borrow_mut() = Some(p.clone());
                st.dl_status_lbl
                    .set_text(&format!("⚠ Falha ao remover staging: {err}"));
                play_ui_sound("error", st.cfg.borrow().sounds_enabled);
                show_toast(
                    st,
                    &format!("⚠ Não foi possível remover staging de '{}': {err}", p.game_name),
                );
            }
        }
    }
}

// ── 10-Foot Steam Storage Manager & Cross-Drive Mover ───────────────────────

fn open_storage_manager_modal(st: &Rc<AppState>) {
    if crate::steam::resolve_soberano_steam_bin().is_none() {
        show_toast(
            st,
            "Gestor de Armazenamento requer o módulo backend soberano-steam-rs.",
        );
        return;
    }
    close_all_modals(st);
    st.drawer_box.set_visible(false);
    clear_box(&st.storage_body);

    let loading_k = Label::new(Some("GESTOR DE ARMAZENAMENTO STEAM · 0 LAUNCHER"));
    loading_k.add_css_class("bp-hero-kicker");
    loading_k.set_halign(Align::Start);
    let loading_l = Label::new(Some("Analisando discos, bibliotecas Steam, cache e partições..."));
    loading_l.add_css_class("bp-hint");
    loading_l.set_halign(Align::Start);
    st.storage_body.append(&loading_k);
    st.storage_body.append(&loading_l);

    st.dim_scrim.set_visible(true);
    st.storage_backdrop.set_visible(true);
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);

    reload_storage_snapshot_async(st, None);
}

fn reload_storage_snapshot_async(st: &Rc<AppState>, select_path: Option<String>) {
    let (tx, rx) = mpsc::channel::<Result<StorageSnapshot, String>>();
    thread::spawn(move || {
        let _ = tx.send(fetch_storage_snapshot());
    });
    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(70), move || match rx.try_recv() {
        Ok(Ok(snap)) => {
            if let Some(ref wanted) = select_path {
                if let Some(pos) = snap.drives.iter().position(|d| d.path == *wanted) {
                    *st_poll.storage_selected_tab.borrow_mut() = pos;
                }
            }
            let max_tab = snap.drives.len();
            if *st_poll.storage_selected_tab.borrow() > max_tab {
                *st_poll.storage_selected_tab.borrow_mut() = 0;
            }
            *st_poll.storage_snapshot.borrow_mut() = Some(snap);
            if st_poll.storage_backdrop.is_visible() {
                render_storage_manager_modal(&st_poll);
                focus_first_control(&st_poll.window, st_poll.storage_backdrop.upcast_ref());
            }
            glib::ControlFlow::Break
        }
        Ok(Err(e)) => {
            show_toast(&st_poll, &e);
            if st_poll.storage_backdrop.is_visible() {
                clear_box(&st_poll.storage_body);
                let err_l = Label::new(Some(&format!("⚠ {e}")));
                err_l.add_css_class("bp-hint");
                st_poll.storage_body.append(&err_l);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn render_storage_manager_modal(st: &Rc<AppState>) {
    clear_box(&st.storage_body);
    let Some(snap) = st.storage_snapshot.borrow().clone() else {
        return;
    };
    let sel_tab = *st.storage_selected_tab.borrow();
    let default_drv = st.cfg.borrow().default_install_drive.clone();

    let total_free: u64 = snap.drives.iter().map(|d| d.free_bytes).sum();
    let total_games: usize = snap.drives.iter().map(|d| d.games.len()).sum();

    // Header
    let hdr = GtkBox::new(Orientation::Horizontal, 10);
    let hdr_left = GtkBox::new(Orientation::Vertical, 2);
    hdr_left.set_hexpand(true);
    let kicker = Label::new(Some("GESTOR DE ARMAZENAMENTO STEAM · 0 LAUNCHER"));
    kicker.add_css_class("bp-hero-kicker");
    kicker.set_halign(Align::Start);
    let title = Label::new(Some(&format!(
        "{} Bibliotecas  ·  {} Jogos Instalados  ·  {} Livres no Total",
        snap.drives.len(),
        total_games,
        format_bytes(total_free)
    )));
    title.add_css_class("bp-drawer-card-title");
    title.set_halign(Align::Start);
    hdr_left.append(&kicker);
    hdr_left.append(&title);

    let btn_refresh = Button::with_label("↻ Atualizar");
    btn_refresh.add_css_class("bp-chrome-btn");
    btn_refresh.set_valign(Align::Center);
    let st_ref = Rc::clone(st);
    btn_refresh.connect_clicked(move |_| reload_storage_snapshot_async(&st_ref, None));

    let btn_close = Button::with_label("Fechar [Esc]");
    btn_close.add_css_class("bp-chrome-btn");
    btn_close.set_valign(Align::Center);
    let st_cl = Rc::clone(st);
    btn_close.connect_clicked(move |_| {
        st_cl.storage_backdrop.set_visible(false);
        st_cl.dim_scrim.set_visible(any_overlay_visible(&st_cl));
        play_ui_sound("close", st_cl.cfg.borrow().sounds_enabled);
    });

    hdr.append(&hdr_left);
    hdr.append(&btn_refresh);
    hdr.append(&btn_close);
    st.storage_body.append(&hdr);

    // Horizontal Drive Tabs Strip + "+ Adicionar / Montar" tab
    let tabs_row = GtkBox::new(Orientation::Horizontal, 10);
    tabs_row.set_margin_bottom(2);
    for (idx, drv) in snap.drives.iter().enumerate() {
        let is_default = default_drv.as_deref() == Some(drv.path.as_str());
        let btn = Button::new();
        btn.add_css_class("bp-drive-tab");
        if sel_tab == idx {
            btn.add_css_class("active");
        }
        btn.set_size_request(198, -1);

        let col = GtkBox::new(Orientation::Vertical, 4);
        let top = GtkBox::new(Orientation::Horizontal, 6);
        let name = Label::new(Some(&if is_default {
            format!("★ {}", drv.label)
        } else {
            drv.label.clone()
        }));
        name.add_css_class("bp-swatch-title");
        name.set_halign(Align::Start);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        top.append(&name);

        let fs_tag = Label::new(Some(&drv.fstype.to_uppercase()));
        fs_tag.add_css_class(if drv.is_ntfs_or_fat {
            "bp-warn-badge"
        } else {
            "bp-meta-tag"
        });
        top.append(&fs_tag);

        let sub = Label::new(Some(&format!(
            "{} livres · {} jogos",
            format_bytes(drv.free_bytes),
            drv.games.len()
        )));
        sub.add_css_class("bp-swatch-sub");
        sub.set_halign(Align::Start);

        let used = drv.total_bytes.saturating_sub(drv.free_bytes);
        let frac = if drv.total_bytes > 0 {
            used as f64 / drv.total_bytes as f64
        } else {
            0.0
        };
        let meter = FillMeter::new(frac);
        col.append(&top);
        col.append(&sub);
        col.append(&meter.widget);
        btn.set_child(Some(&col));

        let st_t = Rc::clone(st);
        btn.connect_clicked(move |_| {
            *st_t.storage_selected_tab.borrow_mut() = idx;
            play_ui_sound("workspace", st_t.cfg.borrow().sounds_enabled);
            render_storage_manager_modal(&st_t);
        });
        tabs_row.append(&btn);
    }

    // Add / Mount tab
    let add_tab_idx = snap.drives.len();
    let add_count = snap.available_mounts.len() + snap.unmounted_partitions.len();
    let add_btn = Button::new();
    add_btn.add_css_class("bp-drive-tab");
    if sel_tab == add_tab_idx {
        add_btn.add_css_class("active");
    }
    let add_col = GtkBox::new(Orientation::Vertical, 4);
    add_col.set_valign(Align::Center);
    let add_t = Label::new(Some(&if add_count > 0 {
        format!("+ Discos ({add_count})")
    } else {
        "+ Adicionar Disco".into()
    }));
    add_t.add_css_class("bp-swatch-title");
    add_t.set_halign(Align::Start);
    let add_s = Label::new(Some("Montar / Criar Biblioteca"));
    add_s.add_css_class("bp-swatch-sub");
    add_s.set_halign(Align::Start);
    add_col.append(&add_t);
    add_col.append(&add_s);
    add_btn.set_child(Some(&add_col));
    let st_add = Rc::clone(st);
    add_btn.connect_clicked(move |_| {
        *st_add.storage_selected_tab.borrow_mut() = add_tab_idx;
        play_ui_sound("workspace", st_add.cfg.borrow().sounds_enabled);
        render_storage_manager_modal(&st_add);
    });
    tabs_row.append(&add_btn);

    let tabs_scroll = ScrolledWindow::builder()
        .child(&tabs_row)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .min_content_height(78)
        .build();
    st.storage_body.append(&tabs_scroll);

    // Body area: either Selected Drive Detail OR Add/Mount Partitions Panel
    if sel_tab < snap.drives.len() {
        let drv = snap.drives[sel_tab].clone();
        render_storage_drive_detail(st, &drv, &snap.drives);
    } else {
        render_storage_add_mount_panel(st, &snap);
    }
}

fn make_legend_item(dot_css: &str, text: &str) -> GtkBox {
    let bx = GtkBox::new(Orientation::Horizontal, 6);
    bx.set_valign(Align::Center);
    let dot = GtkBox::new(Orientation::Horizontal, 0);
    dot.add_css_class(dot_css);
    dot.set_valign(Align::Center);
    let lbl = Label::new(Some(text));
    lbl.add_css_class("bp-hint");
    bx.append(&dot);
    bx.append(&lbl);
    bx
}

fn render_storage_drive_detail(
    st: &Rc<AppState>,
    drv: &StorageDriveDetail,
    all_drives: &[StorageDriveDetail],
) {
    let is_default = st
        .cfg
        .borrow()
        .default_install_drive
        .as_deref()
        == Some(drv.path.as_str());

    // Capacity breakdown card
    let cap_card = make_drawer_card(&format!(
        "{}  ·  {}  ·  {}",
        drv.label,
        drv.fstype.to_uppercase(),
        drv.path
    ));

    let seg_bar = make_segmented_storage_bar(
        drv.steam_games_bytes,
        drv.cache_bytes,
        drv.other_used_bytes,
        drv.total_bytes,
    );
    cap_card.append(&seg_bar);

    let leg = GtkBox::new(Orientation::Horizontal, 16);
    leg.append(&make_legend_item(
        "bp-legend-dot-games",
        &format!("Jogos: {}", format_bytes(drv.steam_games_bytes)),
    ));
    leg.append(&make_legend_item(
        "bp-legend-dot-cache",
        &format!("Cache/Shaders: {}", format_bytes(drv.cache_bytes)),
    ));
    leg.append(&make_legend_item(
        "bp-legend-dot-other",
        &format!("Outros: {}", format_bytes(drv.other_used_bytes)),
    ));
    leg.append(&make_legend_item(
        "bp-legend-dot-free",
        &format!(
            "Livre: {} / {}",
            format_bytes(drv.free_bytes),
            format_bytes(drv.total_bytes)
        ),
    ));
    cap_card.append(&leg);

    if drv.is_ntfs_or_fat {
        let warn = Label::new(Some(
            "⚠ Partição NTFS/FAT: jogos rodam normalmente, mas para máxima velocidade e symlinks nativos do Proton prefira mover jogos para um SSD/NVMe ext4/btrfs.",
        ));
        warn.add_css_class("bp-hint");
        warn.set_wrap(true);
        warn.set_xalign(0.0);
        cap_card.append(&warn);
    }

    // Drive Action Bar
    let act_row = GtkBox::new(Orientation::Horizontal, 8);
    let btn_default = make_action_btn(
        if is_default {
            "★ Disco Padrão (Desmarcar)"
        } else {
            "☆ Definir como Disco Padrão"
        },
        false,
    );
    let st_def = Rc::clone(st);
    let drv_path_def = drv.path.clone();
    let drv_lbl_def = drv.label.clone();
    btn_default.connect_clicked(move |_| {
        {
            let mut cfg = st_def.cfg.borrow_mut();
            if cfg.default_install_drive.as_deref() == Some(drv_path_def.as_str()) {
                cfg.default_install_drive = None;
                show_toast(&st_def, "Disco padrão removido (perguntar ao instalar).");
            } else {
                cfg.default_install_drive = Some(drv_path_def.clone());
                show_toast(
                    &st_def,
                    &format!("★ '{drv_lbl_def}' definido como disco padrão para instalações."),
                );
            }
            cfg.save();
        }
        play_ui_sound("theme", st_def.cfg.borrow().sounds_enabled);
        refresh_drives_ui(&st_def);
        render_storage_manager_modal(&st_def);
    });
    act_row.append(&btn_default);

    let btn_clean = make_action_btn(
        &format!("🧹 Limpar Cache ({})", format_bytes(drv.cache_bytes)),
        false,
    );
    btn_clean.set_sensitive(drv.cache_bytes > 0);
    let st_cln = Rc::clone(st);
    let cln_path = PathBuf::from(&drv.path);
    let cln_path_str = drv.path.clone();
    btn_clean.connect_clicked(move |b| {
        b.set_sensitive(false);
        let p = cln_path.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(storage_clean_cache(&p));
        });
        let st_p = Rc::clone(&st_cln);
        let keep_sel = cln_path_str.clone();
        glib::timeout_add_local(Duration::from_millis(70), move || match rx.try_recv() {
            Ok(Ok(res)) => {
                if res.ok {
                    play_ui_sound("theme", st_p.cfg.borrow().sounds_enabled);
                    show_toast(
                        &st_p,
                        &format!("✓ Cache limpo ({} liberados).", format_bytes(res.freed_bytes)),
                    );
                    reload_storage_snapshot_async(&st_p, Some(keep_sel.clone()));
                    trigger_library_refresh(&st_p, false, false);
                } else {
                    show_toast(&st_p, &res.message);
                }
                glib::ControlFlow::Break
            }
            Ok(Err(e)) => {
                show_toast(&st_p, &e);
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        });
    });
    act_row.append(&btn_clean);

    if !drv.is_primary {
        let btn_rem = make_action_btn("✕ Remover Biblioteca", true);
        if !drv.games.is_empty() {
            btn_rem.set_sensitive(false);
            btn_rem.set_tooltip_text(Some(
                "Mova ou desinstale os jogos deste disco antes de remover a biblioteca.",
            ));
        }
        let st_rm = Rc::clone(st);
        let rm_path = PathBuf::from(&drv.path);
        btn_rem.connect_clicked(move |b| {
            b.set_sensitive(false);
            let p = rm_path.clone();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = tx.send(storage_remove_library(&p));
            });
            let st_p = Rc::clone(&st_rm);
            let rm_str = rm_path.to_string_lossy().to_string();
            glib::timeout_add_local(Duration::from_millis(70), move || match rx.try_recv() {
                Ok(Ok(res)) => {
                    if res.ok {
                        {
                            let mut cfg = st_p.cfg.borrow_mut();
                            if cfg.default_install_drive.as_deref() == Some(rm_str.as_str()) {
                                cfg.default_install_drive = None;
                                cfg.save();
                            }
                        }
                        play_ui_sound("theme", st_p.cfg.borrow().sounds_enabled);
                        show_toast(&st_p, &res.message);
                        *st_p.storage_selected_tab.borrow_mut() = 0;
                        reload_storage_snapshot_async(&st_p, None);
                        trigger_library_refresh(&st_p, false, false);
                    } else {
                        show_toast(&st_p, &res.message);
                    }
                    glib::ControlFlow::Break
                }
                Ok(Err(e)) => {
                    show_toast(&st_p, &e);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        });
        act_row.append(&btn_rem);
    }

    cap_card.append(&act_row);
    st.storage_body.append(&cap_card);

    // Installed games list on this drive (sorted largest -> smallest)
    let list_hdr = Label::new(Some(&format!(
        "JOGOS NESTE DISCO ({}) — ORDENADOS POR TAMANHO",
        drv.games.len()
    )));
    list_hdr.add_css_class("bp-section-title");
    list_hdr.set_halign(Align::Start);
    st.storage_body.append(&list_hdr);

    let list_box = GtkBox::new(Orientation::Vertical, 7);
    if drv.games.is_empty() {
        let empty = Label::new(Some(
            "Nenhum jogo instalado neste disco. Você pode mover jogos de outros discos para cá ou defini-lo como Disco Padrão.",
        ));
        empty.add_css_class("bp-hint");
        empty.set_wrap(true);
        empty.set_xalign(0.0);
        list_box.append(&empty);
    } else {
        let can_move = all_drives.len() > 1;
        for g in &drv.games {
            let row = GtkBox::new(Orientation::Horizontal, 10);
            row.add_css_class("bp-storage-row");

            let left = GtkBox::new(Orientation::Vertical, 2);
            left.set_hexpand(true);
            let name_l = Label::new(Some(&g.name));
            name_l.add_css_class("bp-swatch-title");
            name_l.set_halign(Align::Start);
            name_l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let plat_txt = match g.platform.as_str() {
                "native" => "LINUX NATIVO",
                "proton" => "PROTON",
                _ => "STEAM",
            };
            let sub_l = Label::new(Some(&format!("AppID {}  ·  {}", g.app_id, plat_txt)));
            sub_l.add_css_class("bp-swatch-sub");
            sub_l.set_halign(Align::Start);
            left.append(&name_l);
            left.append(&sub_l);

            let sz_l = Label::new(Some(&format_bytes(g.size_on_disk)));
            sz_l.add_css_class("bp-meta-tag-accent");
            sz_l.set_valign(Align::Center);

            row.append(&left);
            row.append(&sz_l);

            if can_move {
                let b_mv = Button::with_label("⇄ Mover");
                b_mv.add_css_class("bp-action-row");
                b_mv.set_valign(Align::Center);
                let st_m = Rc::clone(st);
                let aid = g.app_id;
                let gname = g.name.clone();
                let cur_lib = PathBuf::from(&drv.path);
                let gsize = g.size_on_disk;
                b_mv.connect_clicked(move |_| {
                    st_m.storage_backdrop.set_visible(false);
                    st_m.dim_scrim.set_visible(any_overlay_visible(&st_m));
                    open_move_drive_picker_modal(&st_m, aid, gname.clone(), cur_lib.clone(), gsize);
                });
                row.append(&b_mv);
            }

            let b_un = Button::with_label("✕ Desinstalar");
            b_un.add_css_class("bp-danger-row");
            b_un.set_valign(Align::Center);
            let st_u = Rc::clone(st);
            let mock_game = SteamGame {
                app_id: g.app_id,
                name: g.name.clone(),
                installed: true,
                install_dir: PathBuf::from(&g.install_dir),
                library_root: PathBuf::from(&drv.path),
                size_on_disk: g.size_on_disk,
                last_played: 0,
                playtime_minutes: 0,
                platform: GamePlatform::Unknown,
                art: Default::default(),
            };
            b_un.connect_clicked(move |_| confirm_uninstall_game(&st_u, mock_game.clone()));
            row.append(&b_un);

            list_box.append(&row);
        }
    }

    let list_scroll = ScrolledWindow::builder()
        .child(&list_box)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    st.storage_body.append(&list_scroll);
}

fn render_storage_add_mount_panel(st: &Rc<AppState>, snap: &StorageSnapshot) {
    let col = GtkBox::new(Orientation::Vertical, 12);

    // 1) Mounted writable partitions not yet registered in Steam
    let c1 = make_drawer_card("Discos / Partições Montadas Disponíveis (/mnt, /run/media)");
    if snap.available_mounts.is_empty() {
        let l = Label::new(Some(
            "Todas as partições montadas com permissão de escrita já estão registradas como bibliotecas Steam.",
        ));
        l.add_css_class("bp-hint");
        l.set_wrap(true);
        l.set_xalign(0.0);
        c1.append(&l);
    } else {
        for m in &snap.available_mounts {
            let row = GtkBox::new(Orientation::Horizontal, 10);
            row.add_css_class("bp-storage-row");
            let left = GtkBox::new(Orientation::Vertical, 2);
            left.set_hexpand(true);
            let t_row = GtkBox::new(Orientation::Horizontal, 8);
            let t = Label::new(Some(&format!(
                "{}  ({})",
                m.mount_point,
                m.fstype.to_uppercase()
            )));
            t.add_css_class("bp-swatch-title");
            t.set_halign(Align::Start);
            t_row.append(&t);
            if m.is_ntfs_or_fat {
                let nb = Label::new(Some("NTFS/FAT"));
                nb.add_css_class("bp-warn-badge");
                t_row.append(&nb);
            }
            let s = Label::new(Some(&format!(
                "{}  ·  {} livres / {}",
                m.device,
                format_bytes(m.free_bytes),
                format_bytes(m.total_bytes)
            )));
            s.add_css_class("bp-swatch-sub");
            s.set_halign(Align::Start);
            left.append(&t_row);
            left.append(&s);

            let btn = Button::with_label("+ Criar Biblioteca Steam");
            btn.add_css_class("bp-play-btn");
            btn.set_valign(Align::Center);
            let st_a = Rc::clone(st);
            let mp = PathBuf::from(&m.mount_point);
            btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                let p = mp.clone();
                let (tx, rx) = mpsc::channel();
                thread::spawn(move || {
                    let _ = tx.send(storage_add_library(&p));
                });
                let st_p = Rc::clone(&st_a);
                glib::timeout_add_local(Duration::from_millis(70), move || match rx.try_recv() {
                    Ok(Ok(res)) => {
                        if res.ok {
                            play_ui_sound("theme", st_p.cfg.borrow().sounds_enabled);
                            show_toast(&st_p, &res.message);
                            reload_storage_snapshot_async(&st_p, res.library_root);
                            trigger_library_refresh(&st_p, false, false);
                        } else {
                            show_toast(&st_p, &res.message);
                        }
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        show_toast(&st_p, &e);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
                });
            });
            row.append(&left);
            row.append(&btn);
            c1.append(&row);
        }
    }
    col.append(&c1);

    // 2) Unmounted partitions mountable safely via udisksctl (never destructive formatting!)
    let c2 = make_drawer_card("Partições Desmontadas Detectadas (Montagem Segura via udisksctl)");
    if snap.unmounted_partitions.is_empty() {
        let l = Label::new(Some("Nenhuma partição extra desmontada encontrada no sistema."));
        l.add_css_class("bp-hint");
        l.set_xalign(0.0);
        c2.append(&l);
    } else {
        for p in &snap.unmounted_partitions {
            let row = GtkBox::new(Orientation::Horizontal, 10);
            row.add_css_class("bp-storage-row");
            let left = GtkBox::new(Orientation::Vertical, 2);
            left.set_hexpand(true);
            let t = Label::new(Some(&format!(
                "{}  ({})",
                p.label,
                p.fstype.to_uppercase()
            )));
            t.add_css_class("bp-swatch-title");
            t.set_halign(Align::Start);
            let s = Label::new(Some(&format!(
                "{}  ·  {}",
                p.device,
                format_bytes(p.size_bytes)
            )));
            s.add_css_class("bp-swatch-sub");
            s.set_halign(Align::Start);
            left.append(&t);
            left.append(&s);

            let btn = Button::with_label("⏏ Montar Disco");
            btn.add_css_class("bp-action-row");
            btn.set_valign(Align::Center);
            let st_m = Rc::clone(st);
            let dev = p.device.clone();
            btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                b.set_label("Montando...");
                let d = dev.clone();
                let (tx, rx) = mpsc::channel();
                thread::spawn(move || {
                    let _ = tx.send(storage_mount_partition(&d));
                });
                let st_p = Rc::clone(&st_m);
                glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
                    Ok(Ok(res)) => {
                        if res.ok {
                            play_ui_sound("theme", st_p.cfg.borrow().sounds_enabled);
                            show_toast(&st_p, &res.message);
                            reload_storage_snapshot_async(&st_p, None);
                        } else {
                            show_toast(&st_p, &res.message);
                        }
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        show_toast(&st_p, &e);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
                });
            });
            row.append(&left);
            row.append(&btn);
            c2.append(&row);
        }
    }
    col.append(&c2);

    let scroll = ScrolledWindow::builder()
        .child(&col)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    st.storage_body.append(&scroll);
}

fn open_move_drive_picker_modal(
    st: &Rc<AppState>,
    app_id: u32,
    game_name: String,
    current_lib_root: PathBuf,
    game_size: u64,
) {
    if st.active_download.borrow().is_some() {
        show_toast(
            st,
            "Já existe um download ou movimentação em andamento. Aguarde ou cancele no banner acima.",
        );
        return;
    }
    let drives: Vec<SteamDrive> = st
        .snapshot
        .borrow()
        .drives
        .iter()
        .filter(|d| d.path != current_lib_root)
        .cloned()
        .collect();
    if drives.is_empty() {
        show_toast(st, "Adicione outro SSD/NVMe no Gestor de Discos [F3] para mover jogos.");
        return;
    }

    clear_box(&st.drive_body);
    let kicker = Label::new(Some("MOVER JOGO ENTRE DISCOS (CÓPIA VERIFICADA + ROLLBACK)"));
    kicker.add_css_class("bp-hero-kicker");
    kicker.set_halign(Align::Start);
    let title = Label::new(Some(&format!(
        "Mover '{}' ({}) para qual disco?",
        game_name,
        format_bytes(game_size)
    )));
    title.add_css_class("bp-drawer-card-title");
    title.set_halign(Align::Start);
    title.set_wrap(true);
    let note = Label::new(Some(
        "A instalação original só é removida depois que a cópia e o manifesto no novo disco estiverem 100% prontos.",
    ));
    note.add_css_class("bp-hint");
    note.set_wrap(true);
    note.set_xalign(0.0);

    st.drive_body.append(&kicker);
    st.drive_body.append(&title);
    st.drive_body.append(&note);

    let need_bytes = game_size.saturating_add(512 * 1024 * 1024);
    for drv in drives {
        let enough = drv.free_bytes >= need_bytes;
        let used = drv.total_bytes.saturating_sub(drv.free_bytes);
        let frac = if drv.total_bytes > 0 {
            used as f64 / drv.total_bytes as f64
        } else {
            0.0
        };
        let btn = Button::new();
        btn.add_css_class("bp-swatch-btn");
        btn.set_sensitive(enough);

        let col = GtkBox::new(Orientation::Vertical, 4);
        let top = GtkBox::new(Orientation::Horizontal, 8);
        let lbl = Label::new(Some(&drv.label));
        lbl.add_css_class("bp-swatch-title");
        lbl.set_halign(Align::Start);
        lbl.set_hexpand(true);
        let free_lbl = Label::new(Some(&if enough {
            format!("{} livres", format_bytes(drv.free_bytes))
        } else {
            format!("Insuficiente ({} livres)", format_bytes(drv.free_bytes))
        }));
        free_lbl.add_css_class(if enough {
            "bp-meta-tag-accent"
        } else {
            "bp-warn-badge"
        });
        top.append(&lbl);
        top.append(&free_lbl);

        let path_lbl = Label::new(Some(&drv.path.display().to_string()));
        path_lbl.add_css_class("bp-swatch-sub");
        path_lbl.set_halign(Align::Start);
        path_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

        let meter = FillMeter::new(frac);
        col.append(&top);
        col.append(&meter.widget);
        col.append(&path_lbl);
        btn.set_child(Some(&col));

        let st_c = Rc::clone(st);
        let gn = game_name.clone();
        let target_path = drv.path.clone();
        let target_lbl = drv.label.clone();
        btn.connect_clicked(move |_| {
            st_c.drive_backdrop.set_visible(false);
            st_c.dim_scrim.set_visible(any_overlay_visible(&st_c));
            start_move_now(&st_c, app_id, gn.clone(), target_path.clone(), target_lbl.clone());
        });
        st.drive_body.append(&btn);
    }

    let btn_cancel = make_action_btn("Cancelar [Esc]", false);
    let st_c = Rc::clone(st);
    btn_cancel.connect_clicked(move |_| {
        st_c.drive_backdrop.set_visible(false);
        st_c.dim_scrim.set_visible(any_overlay_visible(&st_c));
        play_ui_sound("close", st_c.cfg.borrow().sounds_enabled);
    });
    st.drive_body.append(&btn_cancel);

    st.dim_scrim.set_visible(true);
    st.drive_backdrop.set_visible(true);
    focus_first_control(&st.window, st.drive_backdrop.upcast_ref());
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
}

fn start_move_now(
    st: &Rc<AppState>,
    app_id: u32,
    game_name: String,
    dest_lib: PathBuf,
    dest_label: String,
) {
    let (handle, rx) = match spawn_storage_move_stream(app_id, &dest_lib) {
        Ok(pair) => pair,
        Err(e) => {
            play_ui_sound("error", st.cfg.borrow().sounds_enabled);
            show_toast(st, &e);
            return;
        }
    };

    st.paused_download.borrow_mut().take();
    *st.active_download.borrow_mut() = Some(ActiveDownload {
        app_id,
        game_name: game_name.clone(),
        drive: Some(dest_lib),
        percent: 0.0,
        bytes_done: 0,
        bytes_total: 0,
        is_move: true,
        handle,
    });
    st.btn_dl_pause.set_visible(false);
    st.btn_dl_drive.set_visible(false);
    st.btn_dl_cancel.set_label("✕ Cancelar");
    st.dl_title_lbl
        .set_text(&format!("⇄ Movendo: {game_name} → {dest_label}"));
    st.dl_meta_lbl.set_text("0.0%");
    st.dl_status_lbl
        .set_text("Calculando tamanho e validando espaço no destino...");
    st.dl_meter.set_fraction(0.0);
    st.dl_banner.set_visible(true);
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);

    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(120), move || {
        let still_ours = st_poll
            .active_download
            .borrow()
            .as_ref()
            .map(|d| d.app_id == app_id && d.is_move)
            .unwrap_or(false);
        if !still_ours {
            return glib::ControlFlow::Break;
        }
        loop {
            match rx.try_recv() {
                Ok(MoveEvent::Progress {
                    game_name: gn,
                    dest_label: dl,
                    bytes_done,
                    bytes_total,
                    speed_bps,
                    percent,
                    status,
                    ..
                }) => {
                    if let Some(act) = st_poll.active_download.borrow_mut().as_mut() {
                        act.percent = percent;
                    }
                    let shown = if gn.is_empty() { &game_name } else { &gn };
                    let dst_s = if dl.is_empty() { &dest_label } else { &dl };
                    st_poll
                        .dl_title_lbl
                        .set_text(&format!("⇄ Movendo: {shown} → {dst_s}"));
                    let meta = if bytes_total > 0 {
                        format!(
                            "{:.1}%  ·  {}  ·  {} / {}",
                            percent,
                            format_speed(speed_bps),
                            format_bytes(bytes_done),
                            format_bytes(bytes_total)
                        )
                    } else {
                        format!("{:.1}%", percent)
                    };
                    st_poll.dl_meta_lbl.set_text(&meta);
                    st_poll.dl_status_lbl.set_text(&status);
                    st_poll.dl_meter.set_fraction(percent / 100.0);
                }
                Ok(MoveEvent::Finished {
                    game_name: gn,
                    to,
                    bytes,
                    ..
                }) => {
                    st_poll.active_download.borrow_mut().take();
                    st_poll.dl_banner.set_visible(false);
                    play_ui_sound("theme", st_poll.cfg.borrow().sounds_enabled);
                    let label = if gn.is_empty() { game_name.clone() } else { gn };
                    show_toast(
                        &st_poll,
                        &format!(
                            "✓ '{}' ({}) movido para {}!",
                            label,
                            format_bytes(bytes),
                            to.display()
                        ),
                    );
                    trigger_library_refresh(&st_poll, false, false);
                    if st_poll.storage_backdrop.is_visible() {
                        reload_storage_snapshot_async(
                            &st_poll,
                            Some(to.to_string_lossy().to_string()),
                        );
                    }
                    return glib::ControlFlow::Break;
                }
                Ok(MoveEvent::Error { message, .. }) => {
                    let was_active = st_poll.active_download.borrow_mut().take().is_some();
                    st_poll.dl_banner.set_visible(false);
                    if was_active {
                        play_ui_sound("error", st_poll.cfg.borrow().sounds_enabled);
                        show_toast(&st_poll, &format!("⚠ Movimentação interrompida: {message}"));
                    }
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    st_poll.active_download.borrow_mut().take();
                    st_poll.dl_banner.set_visible(false);
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn confirm_uninstall_game(st: &Rc<AppState>, game: SteamGame) {
    let modal = Window::builder()
        .transient_for(&st.window)
        .modal(true)
        .title("Desinstalar jogo")
        .default_width(430)
        .resizable(false)
        .build();
    modal.add_css_class("bp-window");

    let bx = GtkBox::new(Orientation::Vertical, 12);
    bx.add_css_class("bp-modal");
    let t = Label::new(Some(&format!("Desinstalar '{}'?", game.name)));
    t.add_css_class("bp-drawer-card-title");
    t.set_halign(Align::Start);
    t.set_wrap(true);
    let h = Label::new(Some(&format!(
        "Libera {} em {}. O jogo continua na sua aba Nuvem para reinstalar quando quiser.",
        format_bytes(game.size_on_disk),
        game.library_root.display()
    )));
    h.add_css_class("bp-hint");
    h.set_wrap(true);
    h.set_xalign(0.0);

    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let b_no = make_action_btn("Cancelar", false);
    let b_yes = make_action_btn("Desinstalar Agora", true);
    row.append(&b_no);
    row.append(&b_yes);

    bx.append(&t);
    bx.append(&h);
    bx.append(&row);
    modal.set_child(Some(&bx));

    let m1 = modal.clone();
    b_no.connect_clicked(move |_| m1.close());
    let m2 = modal.clone();
    let st_c = Rc::clone(st);
    let aid = game.app_id;
    let gname = game.name.clone();
    b_yes.connect_clicked(move |_| {
        m2.close();
        show_toast(&st_c, &format!("Desinstalando '{gname}'..."));
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(uninstall_steam_game_headless(aid));
        });
        let st_p = Rc::clone(&st_c);
        let gn = gname.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
            Ok(Ok(res)) => {
                if res.ok {
                    play_ui_sound("theme", st_p.cfg.borrow().sounds_enabled);
                    show_toast(
                        &st_p,
                        &format!(
                            "✓ '{}' desinstalado ({} liberados).",
                            if res.name.is_empty() { gn.clone() } else { res.name },
                            format_bytes(res.freed_bytes)
                        ),
                    );
                    trigger_library_refresh(&st_p, false, false);
                    if st_p.storage_backdrop.is_visible() {
                        reload_storage_snapshot_async(&st_p, None);
                    }
                } else {
                    play_ui_sound("error", st_p.cfg.borrow().sounds_enabled);
                    show_toast(
                        &st_p,
                        res.message
                            .as_deref()
                            .unwrap_or("Falha ao desinstalar o jogo."),
                    );
                }
                glib::ControlFlow::Break
            }
            Ok(Err(e)) => {
                play_ui_sound("error", st_p.cfg.borrow().sounds_enabled);
                show_toast(&st_p, &e);
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        });
    });
    modal.present();
}

fn trigger_library_refresh(st: &Rc<AppState>, online: bool, verbose_toast: bool) {
    if st.online_sync_running.get() {
        return;
    }
    st.online_sync_running.set(true);
    st.qa_sync_btn.set_sensitive(false);
    if verbose_toast {
        show_toast(
            st,
            if online {
                "Sincronizando biblioteca Steam online (jogos + compartilhados)..."
            } else {
                "Reescaneando biblioteca Steam..."
            },
        );
    }
    let prev_selected_id = selected_game(st).map(|g| g.app_id);
    let (tx, rx) = mpsc::channel::<SteamSnapshot>();
    thread::spawn(move || {
        let _ = tx.send(scan_steam_library_with_backend(online));
    });
    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
        Ok(snap) => {
            st_poll.online_sync_running.set(false);
            let note = snap.sync_note.clone();
            let inst = snap.games.iter().filter(|g| g.installed).count();
            let total = snap.games.len();
            *st_poll.snapshot.borrow_mut() = snap;
            rebuild_library_view(&st_poll);
            if let Some(pid) = prev_selected_id {
                let maybe_pos = st_poll
                    .filtered_ids
                    .borrow()
                    .iter()
                    .position(|id| *id == pid);
                if let Some(pos) = maybe_pos {
                    *st_poll.selected_idx.borrow_mut() = pos;
                    update_selected_tile_and_hero(&st_poll);
                }
            }
            refresh_drives_ui(&st_poll);
            refresh_account_ui(&st_poll);
            if let Some(n) = note {
                if verbose_toast {
                    show_toast(&st_poll, &n);
                }
            } else if verbose_toast {
                show_toast(
                    &st_poll,
                    &format!("Biblioteca atualizada: {inst} instalados · {total} no total."),
                );
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => {
            st_poll.online_sync_running.set(false);
            refresh_account_ui(&st_poll);
            glib::ControlFlow::Break
        }
    });
}

/// Lazily caches missing Steam CDN Cover & Hero artwork for visible cloud games
/// and swaps poster images in-place without rebuilding or jumping focus.
fn trigger_missing_art_fetch(st: &Rc<AppState>, visible_games: &[SteamGame]) {
    if !st.snapshot.borrow().has_soberano_steam {
        return;
    }
    let mut missing = Vec::new();
    {
        let mut inflight = st.art_fetch_in_flight.borrow_mut();
        for g in visible_games {
            if (g.art.cover.is_none() || g.art.hero.is_none()) && inflight.insert(g.app_id) {
                missing.push(g.app_id);
                if missing.len() >= 36 {
                    break;
                }
            }
        }
    }
    let Some(rx) = spawn_fetch_art_stream(missing) else {
        return;
    };
    let st_poll = Rc::clone(st);
    glib::timeout_add_local(Duration::from_millis(140), move || {
        let mut got_any = false;
        let mut selected_touched = false;
        let cur_sel_id = selected_game(&st_poll).map(|g| g.app_id);
        loop {
            match rx.try_recv() {
                Ok(upd) => {
                    got_any = true;
                    {
                        let mut snap = st_poll.snapshot.borrow_mut();
                        if let Some(g) = snap.games.iter_mut().find(|x| x.app_id == upd.app_id) {
                            if g.art.cover.is_none() && upd.cover.is_some() {
                                g.art.cover = upd.cover.clone();
                            }
                            if g.art.hero.is_none() && upd.hero.is_some() {
                                g.art.hero = upd.hero.clone();
                            }
                        }
                    }
                    let tile_entry = st_poll.tile_overlays.borrow().get(&upd.app_id).cloned();
                    if let Some((ov, w, h, landscape)) = tile_entry {
                        let chosen = if landscape {
                            upd.hero.as_ref().or(upd.cover.as_ref())
                        } else {
                            upd.cover.as_ref().or(upd.hero.as_ref())
                        };
                        if let Some(path) = chosen {
                            if let Some(tex) = load_scaled_texture(&st_poll, path, w * 2, h * 2) {
                                let pic = Picture::for_paintable(&tex);
                                pic.set_content_fit(ContentFit::Cover);
                                pic.set_can_shrink(true);
                                pic.set_size_request(w, h);
                                ov.set_child(Some(&pic));
                            }
                        }
                    }
                    if cur_sel_id == Some(upd.app_id) {
                        selected_touched = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if got_any && selected_touched {
                        update_selected_tile_and_hero(&st_poll);
                    }
                    return glib::ControlFlow::Continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if got_any && selected_touched {
                        update_selected_tile_and_hero(&st_poll);
                    }
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn confirm_power_action(st: &Rc<AppState>, label: &str, action: &'static str) {
    let modal = Window::builder()
        .transient_for(&st.window)
        .modal(true)
        .title(label)
        .default_width(380)
        .resizable(false)
        .build();
    modal.add_css_class("bp-window");

    let bx = GtkBox::new(Orientation::Vertical, 12);
    bx.add_css_class("bp-modal");
    let t = Label::new(Some(&format!("Confirmar: {label}?")));
    t.add_css_class("bp-drawer-card-title");
    t.set_halign(Align::Start);
    let h = Label::new(Some("Certifique-se de salvar qualquer jogo antes de continuar."));
    h.add_css_class("bp-hint");
    h.set_wrap(true);
    h.set_xalign(0.0);

    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let b_no = make_action_btn("Cancelar", false);
    let b_yes = make_action_btn(label, true);
    row.append(&b_no);
    row.append(&b_yes);

    bx.append(&t);
    bx.append(&h);
    bx.append(&row);
    modal.set_child(Some(&bx));

    let m1 = modal.clone();
    b_no.connect_clicked(move |_| m1.close());
    let m2 = modal.clone();
    b_yes.connect_clicked(move |_| {
        m2.close();
        run_power_action(action);
    });
    modal.present();
}

fn refresh_dedicated_session_ui(st: &Rc<AppState>) {
    if st.console_guard.borrow().is_dedicated() {
        st.qa_sess_lbl
            .set_text("Sessão dedicada ativa · 0% desktop carregado");
        st.qa_sess_btn.set_label("Voltar ao Login / Desktop");
        st.qa_sess_btn.remove_css_class("bp-danger-row");
        st.qa_sess_btn.add_css_class("bp-action-row");
        return;
    }
    let status = dedicated_session_status();
    st.qa_sess_lbl.set_text(status.summary());
    st.qa_sess_btn.set_label(status.button_label());
    if status == DedicatedSessionStatus::Installed {
        st.qa_sess_btn.remove_css_class("bp-action-row");
        st.qa_sess_btn.add_css_class("bp-danger-row");
    } else {
        st.qa_sess_btn.remove_css_class("bp-danger-row");
        st.qa_sess_btn.add_css_class("bp-action-row");
    }
}

fn refresh_heavy_apps_ui(st: &Rc<AppState>) {
    refresh_dedicated_session_ui(st);
    clear_box(&st.qa_heavy_apps_box);
    let apps = list_heavy_background_apps();
    if apps.is_empty() {
        return;
    }
    let hdr = Label::new(Some("Apps pesados abertos (fechar opcionalmente):"));
    hdr.add_css_class("bp-hint");
    hdr.set_halign(Align::Start);
    st.qa_heavy_apps_box.append(&hdr);

    for app in apps.into_iter().take(4) {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let l = Label::new(Some(&format!(
            "{} ({} MiB · {} proc)",
            app.name,
            app.rss_mib,
            app.pids.len()
        )));
        l.add_css_class("bp-metric-val");
        l.set_halign(Align::Start);
        l.set_hexpand(true);
        let btn = Button::with_label("Fechar");
        btn.add_css_class("bp-danger-row");
        let st_c = Rc::clone(st);
        let app_c = app.clone();
        btn.connect_clicked(move |_| {
            let count = terminate_background_app(&app_c);
            let msg = if count > 0 {
                format!("{} encerrado ({count} PID validado).", app_c.name)
            } else {
                format!("{} já não estava ativo.", app_c.name)
            };
            show_toast(&st_c, &msg);
            let st_r = Rc::clone(&st_c);
            glib::timeout_add_local_once(Duration::from_millis(500), move || {
                refresh_heavy_apps_ui(&st_r);
            });
        });
        row.append(&l);
        row.append(&btn);
        st.qa_heavy_apps_box.append(&row);
    }
}

fn update_controller_badge(st: &Rc<AppState>, info: Option<ControllerInfo>) {
    match info {
        Some(c) => {
            let short: String = c.name.chars().take(18).collect();
            let text = match c.battery_pct {
                Some(b) => format!("🎮 {short} {b}%"),
                None => format!("🎮 {short}"),
            };
            st.lbl_controller.set_text(&text);
            show_toast(st, &format!("Controle conectado: {}", c.name));
        }
        None => {
            st.lbl_controller.set_text("⌨");
        }
    }
}

fn apply_telemetry(st: &Rc<AppState>, snap: &TelemetrySnapshot) {
    st.lbl_clock.set_text(&snap.clock_hhmm);

    match (snap.gpu_temp_c, snap.gpu_util_pct) {
        (Some(t), Some(u)) => st.lbl_gpu_mini.set_text(&format!("GPU {t}°C {u}%")),
        (Some(t), None) => st.lbl_gpu_mini.set_text(&format!("GPU {t}°C")),
        _ => st.lbl_gpu_mini.set_text(&format!("CPU {}%", snap.cpu_pct)),
    }

    let prof_short = match snap.power_profile.to_ascii_lowercase().as_str() {
        "eco" => "ECO",
        "compute" => "CMP",
        "game" | "gamemode" => "GAME",
        _ => "BAL",
    };
    st.lbl_power_mini.set_text(prof_short);
    for (id, btn) in &st.qa_power_btns {
        if snap.power_profile.eq_ignore_ascii_case(id) {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }

    if snap.muted {
        st.lbl_vol_mini.set_text("♪ MUDO");
        st.qa_vol_lbl.set_text("MUDO");
    } else {
        st.lbl_vol_mini.set_text(&format!("♪ {}%", snap.volume_pct));
        st.qa_vol_lbl.set_text(&format!("{}%", snap.volume_pct));
    }

    st.updating_vol_slider.set(true);
    st.qa_vol_scale.set_value(snap.volume_pct as f64);
    st.updating_vol_slider.set(false);

    st.lbl_cpu_val.set_text(&format!("{}%", snap.cpu_pct));
    st.cpu_meter.set_fraction(snap.cpu_pct as f64 / 100.0);

    let ram_frac = if snap.ram_total_gib > 0.1 {
        (snap.ram_used_gib / snap.ram_total_gib) as f64
    } else {
        0.0
    };
    st.lbl_ram_val
        .set_text(&format!("{:.1} / {:.1} GiB", snap.ram_used_gib, snap.ram_total_gib));
    st.ram_meter.set_fraction(ram_frac);

    let gpu_frac = snap.gpu_util_pct.map(|u| u as f64 / 100.0).unwrap_or(0.0);
    let gpu_txt = match (snap.gpu_temp_c, snap.gpu_util_pct) {
        (Some(t), Some(u)) => format!("{t}°C  ·  {u}%"),
        (Some(t), None) => format!("{t}°C"),
        _ => "indisponível".into(),
    };
    st.lbl_gpu_val.set_text(&gpu_txt);
    st.gpu_meter.set_fraction(gpu_frac);
}

fn refresh_drives_ui(st: &Rc<AppState>) {
    clear_box(&st.qa_drives_box);
    let default_drv = st.cfg.borrow().default_install_drive.clone();
    for d in &st.snapshot.borrow().drives {
        let is_default = default_drv
            .as_deref()
            .map(|p| p == d.path.to_string_lossy())
            .unwrap_or(false);
        let used = d.total_bytes.saturating_sub(d.free_bytes);
        let frac = if d.total_bytes > 0 {
            used as f64 / d.total_bytes as f64
        } else {
            0.0
        };
        let meter = FillMeter::new(frac);
        let val = Label::new(Some(&format!(
            "{} livres · {} jogos",
            format_bytes(d.free_bytes),
            d.game_count
        )));
        val.add_css_class("bp-hint");
        let lbl = if is_default {
            format!("★ {}", d.label)
        } else {
            d.label.clone()
        };
        st.qa_drives_box.append(&meter_row(&lbl, &val, &meter));
    }
}

fn load_scaled_texture(
    st: &Rc<AppState>,
    path: &Path,
    w: i32,
    h: i32,
) -> Option<gdk::Texture> {
    let key = (path.to_path_buf(), w, h, false);
    if let Some(cached) = st.texture_cache.borrow().get(&key) {
        return Some(cached.clone());
    }
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(path, w, h, true).ok()?;
    let tex = gdk::Texture::for_pixbuf(&pixbuf);
    st.texture_cache.borrow_mut().insert(key, tex.clone());
    Some(tex)
}

/// Decodes a Steam transparent `logo.png`, trims empty transparent margins
/// (Steam pads logos inside 640×360 transparent boxes), and scales cleanly to
/// fit within `(max_w, max_h)` so the Hero never steals vertical catalog space.
fn load_cropped_logo_texture(
    st: &Rc<AppState>,
    path: &Path,
    max_w: i32,
    max_h: i32,
) -> Option<gdk::Texture> {
    let key = (path.to_path_buf(), max_w, max_h, true);
    if let Some(cached) = st.texture_cache.borrow().get(&key) {
        return Some(cached.clone());
    }
    let raw = gdk_pixbuf::Pixbuf::from_file(path).ok()?;
    let cropped = if raw.has_alpha() && raw.n_channels() == 4 {
        let w = raw.width();
        let h = raw.height();
        let stride = raw.rowstride() as usize;
        let pixels = unsafe { raw.pixels() };
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0;
        let mut max_y = 0;
        for y in 0..h {
            let row = (y as usize) * stride;
            for x in 0..w {
                let alpha = pixels[row + (x as usize) * 4 + 3];
                if alpha >= 16 {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
        if max_x > min_x && max_y > min_y {
            raw.new_subpixbuf(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
        } else {
            raw
        }
    } else {
        raw
    };

    let cw = cropped.width() as f64;
    let ch = cropped.height() as f64;
    let scale = (max_w as f64 / cw).min(max_h as f64 / ch).min(1.0);
    let tw = (cw * scale).round().max(1.0) as i32;
    let th = (ch * scale).round().max(1.0) as i32;
    let scaled = cropped
        .scale_simple(tw, th, gdk_pixbuf::InterpType::Bilinear)
        .unwrap_or(cropped);
    let tex = gdk::Texture::for_pixbuf(&scaled);
    st.texture_cache.borrow_mut().insert(key, tex.clone());
    Some(tex)
}

fn show_toast(st: &Rc<AppState>, msg: &str) {
    st.toast_lbl.set_text(msg);
    st.toast_lbl.set_visible(true);
    let lbl = st.toast_lbl.clone();
    let expected = msg.to_string();
    glib::timeout_add_local_once(Duration::from_secs(4), move || {
        if lbl.text() == expected {
            lbl.set_visible(false);
        }
    });
}

fn make_drawer_card(title: &str) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 9);
    card.add_css_class("bp-drawer-card");
    let lbl = Label::new(Some(title));
    lbl.add_css_class("bp-drawer-card-title");
    lbl.set_halign(Align::Start);
    card.append(&lbl);
    card
}

fn make_swatch_card_btn(swatch: &gtk4::DrawingArea, title: &str, badge: &str) -> Button {
    let btn = Button::new();
    btn.add_css_class("bp-swatch-btn");
    btn.set_hexpand(true);

    let row = GtkBox::new(Orientation::Horizontal, 9);
    row.set_valign(Align::Center);
    row.append(swatch);

    let col = GtkBox::new(Orientation::Vertical, 1);
    col.set_valign(Align::Center);
    col.set_hexpand(true);

    let t = Label::new(Some(title));
    t.add_css_class("bp-swatch-title");
    t.set_halign(Align::Start);
    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let b = Label::new(Some(badge));
    b.add_css_class("bp-swatch-sub");
    b.set_halign(Align::Start);

    col.append(&t);
    col.append(&b);
    row.append(&col);
    btn.set_child(Some(&row));
    btn
}

fn make_action_btn(text: &str, danger: bool) -> Button {
    let btn = Button::new();
    btn.add_css_class(if danger {
        "bp-danger-row"
    } else {
        "bp-action-row"
    });
    btn.set_hexpand(true);
    let lbl = Label::new(Some(text));
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    btn.set_child(Some(&lbl));
    btn
}

fn meter_row(label: &str, value_lbl: &Label, meter: &FillMeter) -> GtkBox {
    let col = GtkBox::new(Orientation::Vertical, 4);
    let top = GtkBox::new(Orientation::Horizontal, 8);
    let l = Label::new(Some(label));
    l.add_css_class("bp-hint");
    l.set_halign(Align::Start);
    l.set_hexpand(true);
    top.append(&l);
    top.append(value_lbl);
    col.append(&top);
    col.append(&meter.widget);
    col
}

fn labeled_row<W: IsA<gtk4::Widget>>(label: &str, widget: &W) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let l = Label::new(Some(label));
    l.add_css_class("bp-hint");
    l.set_halign(Align::Start);
    l.set_hexpand(true);
    row.append(&l);
    row.append(widget);
    row
}

fn clear_box(bx: &GtkBox) {
    while let Some(child) = bx.first_child() {
        bx.remove(&child);
    }
}
