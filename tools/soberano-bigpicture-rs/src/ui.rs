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
    format_bytes, format_playtime, launch_steam_game, open_game_folder, open_soberano_steam_client,
    scan_steam_library, verify_steam_game_in_terminal, GamePlatform, SteamGame, SteamSnapshot,
};
use crate::style::{build_css, material_index, theme_fingerprint, CONSOLE_MATERIALS};
use crate::system::{
    open_audio_manager, open_theme_manager, play_ui_sound, read_telemetry, run_power_action,
    set_power_profile, set_volume_pct, toggle_mute, TelemetrySnapshot,
};
use crate::widgets::{make_layout_schematic, make_material_swatch, FillMeter};
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf, gio, glib, Align, Application, ApplicationWindow, Box as GtkBox, Button,
    ContentFit, CssProvider, DropDown, Entry, EventControllerKey, FlowBox, GestureClick, Grid,
    Label, Orientation, Overflow, Overlay, Picture, Scale, ScrolledWindow, SelectionMode, Stack,
    StringList, Switch, Window,
};
use soberano_theme_style::{ThemeUiStyle, THEME_COUNT};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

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
    pub start_drawer: StartDrawer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LibraryTab {
    All,
    Recent,
    Favorites,
    Proton,
    Native,
}

impl LibraryTab {
    const ALL: &'static [LibraryTab] = &[
        Self::All,
        Self::Recent,
        Self::Favorites,
        Self::Proton,
        Self::Native,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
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
}

struct AppState {
    window: ApplicationWindow,
    css_provider: CssProvider,
    cfg: RefCell<BigPictureConfig>,
    snapshot: RefCell<SteamSnapshot>,
    library_loading: Cell<bool>,
    active_tab: RefCell<LibraryTab>,
    search_query: RefCell<String>,
    filtered_ids: RefCell<Vec<u32>>,
    selected_idx: RefCell<usize>,
    tile_buttons: RefCell<Vec<(u32, Button)>>,
    texture_cache: RefCell<HashMap<(PathBuf, i32, i32, bool), gdk::Texture>>,
    last_theme_fp: RefCell<u64>,
    console_guard: RefCell<ConsoleModeGuard>,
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
    // Quick Access meters & Console Pure Mode controls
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
    // Centered Game Details modal & Console Keybinds modal
    details_backdrop: GtkBox,
    details_body: GtkBox,
    keys_backdrop: GtkBox,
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
    let w_esc = window.clone();
    key_ctl.connect_key_pressed(move |_, key, _, _| {
        if matches!(
            key,
            gdk::Key::Escape
                | gdk::Key::q
                | gdk::Key::Q
                | gdk::Key::h
                | gdk::Key::H
                | gdk::Key::question
        ) {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctl);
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
    let snapshot = SteamSnapshot {
        steam_root: None,
        drives: Vec::new(),
        games: Vec::new(),
        has_soberano_steam: false,
        has_steam_cli: false,
    };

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

    let btn_open_ui = Button::with_label("✦ Visual");
    btn_open_ui.add_css_class("bp-chrome-btn");
    btn_open_ui.set_tooltip_text(Some("Layouts, 12 Materiais e Tema [F2]"));
    let btn_open_qa = Button::with_label("☰ Sistema");
    btn_open_qa.add_css_class("bp-chrome-btn");
    btn_open_qa.set_tooltip_text(Some("Console Puro, Energia, Áudio e Telemetria [F1]"));

    topbar.append(&status_capsule);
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
        ("F1", "Sistema"),
        ("F2", "Visual"),
        ("Esc", "Voltar"),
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

    // ── Drawer Page A: Sistema (Console Pure Mode + Telemetry + Power + Audio) ──
    let qa_col = GtkBox::new(Orientation::Vertical, 12);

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
    let btn_open_steam = make_action_btn("Soberano Steam", false);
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
    sys_grid.attach(&btn_open_steam, 1, 0, 1, 1);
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
        active_tab: RefCell::new(LibraryTab::All),
        search_query: RefCell::new(String::new()),
        filtered_ids: RefCell::new(Vec::new()),
        selected_idx: RefCell::new(0),
        tile_buttons: RefCell::new(Vec::new()),
        texture_cache: RefCell::new(HashMap::new()),
        last_theme_fp: RefCell::new(theme_fingerprint()),
        console_guard: RefCell::new(guard),
        bg_hero_picture,
        tab_buttons,
        search_entry,
        lbl_console_badge,
        lbl_controller,
        lbl_gpu_mini,
        lbl_power_mini,
        lbl_vol_mini,
        lbl_clock,
        hero_spacer,
        hero_kicker,
        hero_logo,
        hero_title,
        hero_meta_box,
        btn_play,
        btn_fav,
        btn_details,
        btn_folder,
        library_scroll,
        library_host,
        active_hscroll: RefCell::new(None),
        dim_scrim,
        drawer_box,
        drawer_stack,
        drawer_tab_qa,
        drawer_tab_ui,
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
            st_close
                .dim_scrim
                .set_visible(st_close.drawer_box.is_visible() || st_close.details_backdrop.is_visible());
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

    rebuild_library_view(&state);
    refresh_dedicated_session_ui(&state);

    // Guarantee clean desktop restoration when window closes!
    {
        let st = Rc::clone(&state);
        window.connect_close_request(move |_| {
            let dedicated = st.console_guard.borrow().is_dedicated();
            st.console_guard.borrow_mut().restore_now();
            if dedicated {
                exit_dedicated_session();
            }
            glib::Propagation::Proceed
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

    // Click dimmed backdrop to dismiss drawer, details modal or keybinds modal
    {
        let st = Rc::clone(&state);
        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            st.details_backdrop.set_visible(false);
            st.keys_backdrop.set_visible(false);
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
        state.btn_play.connect_clicked(move |_| launch_selected_game(&st));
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
            *st.snapshot.borrow_mut() = scan_steam_library();
            rebuild_library_view(&st);
            refresh_drives_ui(&st);
            show_toast(&st, "Biblioteca Steam reescaneada.");
        });
    }
    {
        let st = Rc::clone(&state);
        btn_open_steam.connect_clicked(move |_| {
            play_ui_sound("open", st.cfg.borrow().sounds_enabled);
            if let Err(e) = open_soberano_steam_client(None) {
                show_toast(&st, &e);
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

    // Keyboard navigation (1:1 mirror of Gamepad)
    let key_ctl = EventControllerKey::new();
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
    // multi-drive Steam library scan off the main thread while the 60 FPS
    // Beastie boot intro plays (zero blank delay, smooth readiness readout).
    let (init_tx, init_rx) = mpsc::channel::<StartupMsg>();
    thread::spawn(move || {
        let _ = init_tx.send(StartupMsg::Status("Preparando áudio PipeWire e telemetria..."));
        let initial_tel = read_telemetry();
        let _ = init_tx.send(StartupMsg::Status("Escaneando bibliotecas Steam e capas..."));
        let snap = scan_steam_library();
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
                        let count = snap.games.len();
                        st.library_loading.set(false);
                        *st.snapshot.borrow_mut() = snap;
                        rebuild_library_view(&st);
                        refresh_drives_ui(&st);
                        apply_telemetry(&st, &tel);
                        refresh_heavy_apps_ui(&st);
                        let ready_msg = if count > 0 {
                            format!("{count} jogos prontos · Controles evdev ativos")
                        } else {
                            "Pronto · Modo Console ativo".to_string()
                        };
                        st.console_intro.set_status(&ready_msg, true);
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

fn dispatch_pad_action(st: &Rc<AppState>, action: PadAction) {
    if st.console_intro.is_active() {
        st.console_intro.skip();
        return;
    }
    let sounds = st.cfg.borrow().sounds_enabled;

    if st.keys_backdrop.is_visible() {
        if matches!(action, PadAction::Back | PadAction::Confirm) {
            st.keys_backdrop.set_visible(false);
            st.dim_scrim
                .set_visible(st.drawer_box.is_visible() || st.details_backdrop.is_visible());
            play_ui_sound("close", sounds);
        }
        return;
    }

    if st.details_backdrop.is_visible() {
        match action {
            PadAction::Back | PadAction::Info => {
                st.details_backdrop.set_visible(false);
                st.dim_scrim.set_visible(st.drawer_box.is_visible());
                play_ui_sound("close", sounds);
            }
            PadAction::Confirm => {
                st.details_backdrop.set_visible(false);
                st.dim_scrim.set_visible(false);
                launch_selected_game(st);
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
                return;
            }
            PadAction::QuickAccess => {
                toggle_drawer(st, "qa");
                return;
            }
            PadAction::Appearance => {
                toggle_drawer(st, "ui");
                return;
            }
            PadAction::PrevTab | PadAction::NextTab => {
                let next = if st.drawer_stack.visible_child_name().as_deref() == Some("qa") {
                    "ui"
                } else {
                    "qa"
                };
                set_drawer_page(st, Some(next));
                play_ui_sound("workspace", sounds);
                return;
            }
            _ => {}
        }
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
        PadAction::Confirm => launch_selected_game(st),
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
        }
        None => {
            st.drawer_box.set_visible(false);
            st.dim_scrim
                .set_visible(st.details_backdrop.is_visible() || st.keys_backdrop.is_visible());
        }
    }
}

fn toggle_keys_modal(st: &Rc<AppState>) {
    let sounds = st.cfg.borrow().sounds_enabled;
    let show = !st.keys_backdrop.is_visible();
    if show {
        st.details_backdrop.set_visible(false);
        st.drawer_box.set_visible(false);
        st.keys_backdrop.set_visible(true);
        st.dim_scrim.set_visible(true);
        play_ui_sound("open", sounds);
    } else {
        st.keys_backdrop.set_visible(false);
        st.dim_scrim
            .set_visible(st.drawer_box.is_visible() || st.details_backdrop.is_visible());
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

    let col_pad = make_drawer_card("Controle Gamepad (evdev) & Biblioteca");
    let pad_rows = [
        ("D-Pad / Analógico", "Navegar pelos jogos da biblioteca"),
        ("A  /  Enter / Espaço", "Jogar / Confirmar seleção"),
        ("B  /  Esc / Backspace", "Voltar / Fechar painel"),
        ("X  /  I", "Detalhes do jogo e Verificação SHA-1"),
        ("Y  /  F", "Adicionar ou remover dos Favoritos"),
        ("LB / RB  ou  Q / E", "Trocar aba (Todos, Recentes, Favoritos...)"),
        ("Menu / F1", "Gaveta Sistema (Áudio, Energia, Telemetria)"),
        ("View / F2", "Gaveta Visual (4 Layouts e 12 Materiais)"),
    ];
    append_keybind_rows(&col_pad, &pad_rows);

    let col_sys = make_drawer_card("Teclado & Sessão Dedicada (0% Desktop)");
    let sys_rows = [
        ("/ (Barra)", "Filtrar jogos pelo nome ou AppID"),
        ("?  ou  H", "Abrir / fechar esta lista de atalhos"),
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
    *st.active_hscroll.borrow_mut() = None;

    let tab = *st.active_tab.borrow();
    let q = st.search_query.borrow().trim().to_ascii_lowercase();
    let favs = st.cfg.borrow().favorites.clone();
    let layout = st.cfg.borrow().layout;

    let games: Vec<SteamGame> = st
        .snapshot
        .borrow()
        .games
        .iter()
        .filter(|g| {
            let tab_ok = match tab {
                LibraryTab::All => true,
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

    let ids: Vec<u32> = games.iter().map(|g| g.app_id).collect();
    *st.filtered_ids.borrow_mut() = ids;
    if games.is_empty() {
        *st.selected_idx.borrow_mut() = 0;
        let msg = if st.library_loading.get() {
            "Preparando biblioteca Steam e capas locais..."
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
                games.len()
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
                games.len()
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
                append_shelf_row(st, "CONTINUAR JOGANDO", &recent, false);
            }
            let fav_list: Vec<(usize, &SteamGame)> = games
                .iter()
                .enumerate()
                .filter(|(_, g)| favs.contains(&g.app_id))
                .collect();
            if !fav_list.is_empty() {
                append_shelf_row(st, "FAVORITOS", &fav_list, false);
            }
            let all_list: Vec<(usize, &SteamGame)> = games.iter().enumerate().collect();
            append_shelf_row(st, "BIBLIOTECA COMPLETA", &all_list, true);
        }
    }

    update_selected_tile_and_hero(st);
}

fn append_shelf_row(
    st: &Rc<AppState>,
    title: &str,
    items: &[(usize, &SteamGame)],
    register_focus: bool,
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

    let scrim = GtkBox::new(Orientation::Vertical, 0);
    scrim.add_css_class("bp-tile-scrim");
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    ov.add_overlay(&scrim);

    let is_fav = st.cfg.borrow().favorites.contains(&game.app_id);
    let badge_text = if is_fav {
        format!("★ {}", game.platform.badge())
    } else {
        game.platform.badge().to_string()
    };
    let badge = Label::new(Some(&badge_text));
    badge.add_css_class("bp-tile-badge");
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

    let sub = Label::new(Some(&format!(
        "{}  ·  {}",
        format_playtime(game.playtime_minutes),
        format_bytes(game.size_on_disk)
    )));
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
            launch_selected_game(&st_c);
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
    st.btn_folder.set_sensitive(true);

    if let Some(hero_path) = game.art.hero.as_ref().or(game.art.header.as_ref()) {
        if let Some(tex) = load_scaled_texture(st, hero_path, 1920, 1080) {
            st.bg_hero_picture.set_paintable(Some(&tex));
        } else {
            st.bg_hero_picture.set_paintable(Option::<&gdk::Texture>::None);
        }
    } else {
        st.bg_hero_picture.set_paintable(Option::<&gdk::Texture>::None);
    }

    let is_fav = st.cfg.borrow().favorites.contains(&game.app_id);
    st.hero_kicker.set_text(&if is_fav {
        format!("★ FAVORITO  ·  {}", game.platform.badge())
    } else {
        format!("EM DESTAQUE  ·  {}", game.platform.badge())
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
    let drive_label = st
        .snapshot
        .borrow()
        .drives
        .iter()
        .find(|d| d.path == game.library_root)
        .map(|d| d.label.clone())
        .unwrap_or_else(|| "Steam".into());

    let meta_lbl = Label::new(Some(&format!(
        "{}   •   {}   •   {}",
        format_playtime(game.playtime_minutes),
        format_bytes(game.size_on_disk),
        drive_label
    )));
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

fn launch_selected_game(st: &Rc<AppState>) {
    let Some(game) = selected_game(st) else {
        return;
    };
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
    match launch_steam_game(game.app_id) {
        Ok(msg) => show_toast(st, &format!("▶ {} — {msg}", game.name)),
        Err(e) => {
            play_ui_sound("error", st.cfg.borrow().sounds_enabled);
            show_toast(st, &e);
        }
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

    let info = Label::new(Some(&format!(
        "AppID: {}\nPlataforma: {}\nTamanho em disco: {}\nTempo jogado: {}\nBiblioteca: {}\nPasta: {}",
        game.app_id,
        game.platform.badge(),
        format_bytes(game.size_on_disk),
        format_playtime(game.playtime_minutes),
        game.library_root.display(),
        game.install_dir.display(),
    )));
    info.set_xalign(0.0);
    info.set_wrap(true);
    info.add_css_class("bp-hint");
    st.details_body.append(&info);

    let row1 = GtkBox::new(Orientation::Horizontal, 8);
    let b_play = Button::with_label("▶  Jogar Agora");
    b_play.add_css_class("bp-play-btn");
    let b_verify = make_action_btn("Verificar SHA-1", false);
    let b_folder = make_action_btn("Abrir Pasta", false);
    row1.append(&b_play);
    row1.append(&b_verify);
    row1.append(&b_folder);
    st.details_body.append(&row1);

    let row2 = GtkBox::new(Orientation::Horizontal, 8);
    let b_steam = make_action_btn("Abrir no Soberano Steam", false);
    let b_close = make_action_btn("Fechar [Esc]", false);
    row2.append(&b_steam);
    row2.append(&b_close);
    st.details_body.append(&row2);

    let st1 = Rc::clone(st);
    b_play.connect_clicked(move |_| {
        st1.details_backdrop.set_visible(false);
        st1.dim_scrim.set_visible(false);
        launch_selected_game(&st1);
    });
    let st2 = Rc::clone(st);
    let aid = game.app_id;
    b_verify.connect_clicked(move |_| {
        if let Err(e) = verify_steam_game_in_terminal(aid) {
            show_toast(&st2, &e);
        } else {
            show_toast(&st2, "Verificação SHA-1 aberta no terminal.");
        }
    });
    let st3 = Rc::clone(st);
    let dir = game.install_dir.clone();
    b_folder.connect_clicked(move |_| {
        if let Err(e) = open_game_folder(&dir) {
            show_toast(&st3, &e);
        }
    });
    let st4 = Rc::clone(st);
    b_steam.connect_clicked(move |_| {
        if let Err(e) = open_soberano_steam_client(Some(aid)) {
            show_toast(&st4, &e);
        }
    });
    let st5 = Rc::clone(st);
    b_close.connect_clicked(move |_| {
        st5.details_backdrop.set_visible(false);
        st5.dim_scrim.set_visible(st5.drawer_box.is_visible());
        play_ui_sound("close", st5.cfg.borrow().sounds_enabled);
    });

    st.dim_scrim.set_visible(true);
    st.details_backdrop.set_visible(true);
    play_ui_sound("open", st.cfg.borrow().sounds_enabled);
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
    for d in &st.snapshot.borrow().drives {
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
        st.qa_drives_box.append(&meter_row(&d.label, &val, &meter));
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
