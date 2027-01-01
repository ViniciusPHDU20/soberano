//! Native GTK4 + Cairo UI for Soberano Steam (`org.soberano.Steam`).
//! 100% Matugen adaptive (zero hardcoded UI colors), 0% CEF/Chromium,
//! off-main-thread Tokio networking + gdk_pixbuf image decoding.
//! Integrates Phase 1 (Full Native Store), Phase 2 (Library++ News, Achievements,
//! Live Players, Collections, Custom Art) & Phase 3 (Live Layouts & Customization).

use crate::cm::{
    self, ChatLine, CloudFileEntry, CmClient, CmEvent, FriendEntry, PendingAuth, PollResult,
    SavedSteamSession,
};
use crate::depot::{self, DepotDownloadSpec, DownloadProgress};
use crate::library::{
    self, DetectedPlatform, GameEntry, LaunchModePref, LocalSteamEnvironment, SoberanoSteamConfig,
    SteamLayoutMode,
};
use crate::runner::{self, RunningGame, SteamClientAbiProbe};
use crate::store_api::{self, AppNewsItem, ArtKind, GlobalAchievement, ProtonDbSummary};
use crate::{ui_customize, ui_store};
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, Entry,
    FileDialog, FileFilter, FlowBox, Label, ListBox, ListBoxRow, MenuButton, Orientation, Picture,
    PolicyType, Popover, ProgressBar, ScrolledWindow, SelectionMode, Separator, Stack, StringList,
};
use qrcode::QrCode;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::Duration;

enum UiMsg {
    CmEvent(CmEvent),
    CmReady(Arc<CmClient>),
    CmError(String),
    QrStarted(PendingAuth),
    QrRotated(String),
    QrPhoneTapped,
    CredsPending(PendingAuth),
    AuthSucceeded(SavedSteamSession),
    AuthError(String),
    OwnedGamesLoaded(Vec<(u32, String, u32, u32)>),
    ProtonDbLoaded(u32, Option<ProtonDbSummary>),
    LivePlayersLoaded(u32, Option<u32>),
    AppNewsLoaded(u32, Vec<AppNewsItem>),
    AchievementsLoaded(u32, Vec<GlobalAchievement>),
    ArtReady(u32, ArtKind, PathBuf),
    DownloadProgress(u64, DownloadProgress),
    StagingDiscarded(u32, String, PathBuf, Result<u64, String>),
    ChatHistoryLoaded(u64, Vec<ChatLine>),
    CloudFilesLoaded(u32, Result<Vec<CloudFileEntry>, String>),
    VerifyFinished(u32, Result<depot::VerifyReport, String>),
    Toast(String),
}

fn load_texture_scaled(path: &Path, width: i32, height: i32) -> Option<gdk::Texture> {
    let pb = gdk_pixbuf::Pixbuf::from_file_at_scale(path, width, height, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pb))
}

fn format_mode_badge(mode: LaunchModePref) -> &'static str {
    match mode {
        LaunchModePref::Auto => "Híbrido Auto",
        LaunchModePref::ProtonDirect => "Proton Direto · 0% CEF",
        LaunchModePref::NativeLinux => "Nativo Linux · 0% CEF",
        LaunchModePref::SteamSilentBridge => "Ponte Steam (Auto-Close)",
    }
}

struct ActiveDownloadState {
    gen: u64,
    app_id: u32,
    game_name: String,
    drive: PathBuf,
    bytes_done: u64,
    bytes_total: u64,
    cancel: Arc<AtomicBool>,
    keep_staging_on_pause: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

#[derive(Clone)]
struct PausedDownloadState {
    app_id: u32,
    game_name: String,
    drive: PathBuf,
    bytes_done: u64,
    bytes_total: u64,
    prev_cancel: Arc<AtomicBool>,
    prev_keep_staging: Arc<AtomicBool>,
    prev_done: Arc<AtomicBool>,
}

struct DoneFlagGuard(Arc<AtomicBool>);
impl Drop for DoneFlagGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn format_drive_notice_text(
    is_active: bool,
    actual_drive: &Path,
    selected_drive: Option<&Path>,
) -> (bool, String) {
    let actual_s = actual_drive.display();
    match selected_drive {
        Some(sel) if sel != actual_drive => {
            let sel_s = sel.display();
            if is_active {
                (
                    true,
                    format!(
                        "⚠ NÃO está gravando em {sel_s}! O download ativo continua sendo gravado em {actual_s}. Pause e clique em '▶ Retomar' (ou cancele) para trocar de disco."
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "⚠ O staging pausado ainda está em {actual_s} (NÃO em {sel_s}). Ao clicar em '▶ Retomar', o staging em {actual_s} será removido e o download recomeçará em {sel_s}."
                    ),
                )
            }
        }
        _ => {
            if is_active {
                (false, format!("󰋊  Gravando arquivos agora em: {actual_s}"))
            } else {
                (
                    false,
                    format!(
                        "⏸  Staging pausado em {actual_s}. Clique em '▶ Retomar' para continuar via SHA-1 sem perder progresso."
                    ),
                )
            }
        }
    }
}

fn default_drive_index(drives: &[library::SteamLibraryDrive]) -> u32 {
    drives
        .iter()
        .enumerate()
        .max_by_key(|(_, d)| d.free_bytes)
        .map(|(i, _)| i as u32)
        .unwrap_or(0)
}

fn build_drive_labels(drives: &[library::SteamLibraryDrive]) -> Vec<String> {
    if drives.is_empty() {
        return vec!["~/.local/share/Steam".to_string()];
    }
    drives
        .iter()
        .map(|l| {
            format!(
                "{} ({} livres)",
                l.root.display(),
                library::format_bytes(l.free_bytes)
            )
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub enum StartPage {
    Library,
    Store,
    StoreApp(u32),
    Customize,
}

fn acquire_single_instance_lock() -> Option<std::fs::File> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join("soberano-steam.lock");
    let f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&path)
        .ok()?;
    let rc = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        Some(f)
    } else {
        None
    }
}

pub fn run_gui(
    start_page: StartPage,
    start_layout: Option<SteamLayoutMode>,
    start_material: Option<String>,
) -> glib::ExitCode {
    let _instance_lock = match acquire_single_instance_lock() {
        Some(f) => f,
        None => {
            let lua_ok = std::process::Command::new("hyprctl")
                .args([
                    "eval",
                    "for _, w in ipairs(hl.get_windows()) do if w.class == \"org.soberano.Steam\" then hl.dispatch(hl.dsp.focus({ window = w })) break end end",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !lua_ok {
                let _ = std::process::Command::new("hyprctl")
                    .args(["dispatch", "focuswindow", "class:org.soberano.Steam"])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            return glib::ExitCode::SUCCESS;
        }
    };
    let app = Application::builder()
        .application_id("org.soberano.Steam")
        .build();
    app.connect_activate(move |a| {
        if let Some(existing) = a.active_window().or_else(|| a.windows().into_iter().next()) {
            existing.present();
            return;
        }
        build_ui(a, start_page, start_layout, start_material.clone());
    });
    app.run_with_args(&["soberano-steam-rs"])
}

fn theme_watch_fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let watched = [
        cache.join(soberano_theme_style::ACTIVE_THEME_FILE),
        cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE),
        cache.join(soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE),
        cache.join(soberano_theme_style::ACTIVE_FONT_FILE),
        cache.join(soberano_theme_style::MATUGEN_LIGHT_FILE),
        cache.join(soberano_theme_style::STEAM_LAYOUT_FILE),
        cache.join(soberano_theme_style::STEAM_MATERIAL_FILE),
        cache.join(soberano_theme_style::STEAM_SCALE_FILE),
        cache.join(soberano_theme_style::STEAM_OPACITY_FILE),
        cfg.join("gtk-4.0/colors.css"),
    ];
    for p in watched {
        if let Ok(md) = std::fs::metadata(&p) {
            md.len().hash(&mut h);
            if let Ok(mt) = md.modified() {
                if let Ok(dur) = mt.duration_since(std::time::UNIX_EPOCH) {
                    dur.as_secs().hash(&mut h);
                    dur.subsec_nanos().hash(&mut h);
                }
            }
        } else {
            0u8.hash(&mut h);
        }
    }
    h.finish()
}

fn build_ui(
    app: &Application,
    start_page: StartPage,
    start_layout: Option<SteamLayoutMode>,
    start_material: Option<String>,
) {
    let cfg_state = Rc::new(RefCell::new(SoberanoSteamConfig::load()));
    if let Some(lm) = start_layout {
        cfg_state.borrow_mut().appearance.layout = lm;
    }
    if let Some(mat) = start_material {
        cfg_state.borrow_mut().appearance.material = mat;
    }

    // Load 100% Matugen adaptive CSS + active Soberano Steam appearance preset
    let css_provider = gtk4::CssProvider::new();
    css_provider.load_from_string(&crate::style::build_css_with_appearance(
        &cfg_state.borrow().appearance,
    ));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .build()
            .expect("tokio runtime"),
    );
    let http = Arc::new(store_api::build_http_client());
    let (ui_tx, ui_rx) = std_mpsc::channel::<UiMsg>();

    let env_state = Rc::new(RefCell::new(library::scan_local_environment(
        &cfg_state.borrow(),
    )));
    let abi_probe = Rc::new(runner::probe_steamclient_so(
        env_state.borrow().steam_root.as_deref(),
    ));
    let session_state: Rc<RefCell<Option<SavedSteamSession>>> =
        Rc::new(RefCell::new(cm::load_saved_session()));
    let cm_client_state: Rc<RefCell<Option<Arc<CmClient>>>> = Rc::new(RefCell::new(None));
    let running_game: Rc<RefCell<Option<RunningGame>>> = Rc::new(RefCell::new(None));
    let download_gen_seq: Rc<RefCell<u64>> = Rc::new(RefCell::new(0));
    let active_download: Rc<RefCell<Option<ActiveDownloadState>>> = Rc::new(RefCell::new(None));
    let paused_download: Rc<RefCell<Option<PausedDownloadState>>> = Rc::new(RefCell::new(None));
    let last_discarded_dl: Rc<RefCell<Option<(u32, String)>>> = Rc::new(RefCell::new(None));
    let discard_in_flight: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let pending_auth_state: Rc<RefCell<Option<PendingAuth>>> = Rc::new(RefCell::new(None));
    let qr_url_state: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let friends_state: Rc<RefCell<Vec<FriendEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_friend_state: Rc<RefCell<Option<u64>>> = Rc::new(RefCell::new(None));
    let selected_app_state: Rc<RefCell<Option<u32>>> = Rc::new(RefCell::new(
        env_state
            .borrow()
            .games
            .iter()
            .find(|g| !g.is_runtime_tool)
            .map(|g| g.app_id),
    ));
    let protondb_cache: Rc<RefCell<HashMap<u32, ProtonDbSummary>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_players_cache: Rc<RefCell<HashMap<u32, Option<u32>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let news_cache: Rc<RefCell<HashMap<u32, Vec<AppNewsItem>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let achiev_cache: Rc<RefCell<HashMap<u32, Vec<GlobalAchievement>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let requested_art: Rc<RefCell<HashSet<(u32, u8)>>> = Rc::new(RefCell::new(HashSet::new()));
    let cover_pictures: Rc<RefCell<HashMap<u32, Picture>>> = Rc::new(RefCell::new(HashMap::new()));
    let art_sem = Arc::new(tokio::sync::Semaphore::new(6));
    let active_filter = Rc::new(RefCell::new("all".to_string()));
    let active_collection: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let grid_limit = Rc::new(RefCell::new(60usize));
    let lib_view_mode = Rc::new(RefCell::new(
        match cfg_state.borrow().appearance.layout {
            SteamLayoutMode::Showcase | SteamLayoutMode::Shelf => "grid".to_string(),
            _ => "detail".to_string(),
        },
    ));

    let win = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Steam — Cliente Nativo Rust (0% CEF)")
        .default_width(1320)
        .default_height(820)
        .build();
    win.add_css_class("steam-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("steam-root");

    // ------------------------------------------------------------------ TOP BAR
    let topbar = GtkBox::new(Orientation::Horizontal, 8);
    topbar.add_css_class("steam-topbar");

    let brand = Label::new(Some("󰓓  SOBERANO STEAM"));
    brand.add_css_class("steam-brand");
    topbar.append(&brand);

    let nav_lib = Button::with_label("󰊴  Biblioteca");
    let nav_store = Button::with_label("󰏬  Loja");
    let nav_dl = Button::with_label("󰇚  Downloads");
    let nav_friends = Button::with_label("󰀍  Amigos");
    let nav_acct = Button::with_label("󰀄  Conta & Ponte");
    let nav_custom = Button::with_label("󰏘  Personalizar");
    for b in [
        &nav_lib,
        &nav_store,
        &nav_dl,
        &nav_friends,
        &nav_acct,
        &nav_custom,
    ] {
        b.add_css_class("steam-nav-btn");
        topbar.append(b);
    }
    nav_lib.add_css_class("active");

    let top_sp = GtkBox::new(Orientation::Horizontal, 0);
    top_sp.set_hexpand(true);
    topbar.append(&top_sp);

    let btn_kill_steam = Button::with_label("󰐥 Encerrar Steam");
    btn_kill_steam.add_css_class("steam-danger-btn");
    btn_kill_steam.set_tooltip_text(Some(
        "Envia 'steam -shutdown' para fechar o cliente oficial em segundo plano e liberar RAM",
    ));
    btn_kill_steam.set_visible(runner::is_official_steam_running());
    topbar.append(&btn_kill_steam);

    let cm_status_pill = Label::new(Some(
        if let Some(ref s) = *session_state.borrow() {
            format!("CM: Conectando ({})...", s.account_name)
        } else {
            "CM: Offline (Modo Local)".to_string()
        }
        .as_str(),
    ));
    cm_status_pill.add_css_class("steam-status-pill");
    topbar.append(&cm_status_pill);

    let ram_pill = Label::new(Some(&format!(
        "PSS: {:.1} MB · 0% CEF",
        cm::read_self_rss_mb()
    )));
    ram_pill.add_css_class("steam-ram-pill");
    topbar.append(&ram_pill);

    root.append(&topbar);

    let stack = Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    // ------------------------------------------------------------------ TAB 1: BIBLIOTECA++
    let lib_page = GtkBox::new(Orientation::Horizontal, 0);
    let lib_sidebar = GtkBox::new(Orientation::Vertical, 8);
    lib_sidebar.add_css_class("steam-sidebar");
    lib_sidebar.set_width_request(300);

    let lib_search = Entry::new();
    lib_search.add_css_class("steam-input");
    lib_search.set_placeholder_text(Some("Filtrar jogos ou AppID..."));
    lib_sidebar.append(&lib_search);

    let filter_row1 = GtkBox::new(Orientation::Horizontal, 4);
    filter_row1.set_homogeneous(true);
    let f_all = Button::with_label("Todos");
    let f_installed = Button::with_label("Instalados");
    for b in [&f_all, &f_installed] {
        b.add_css_class("steam-chip");
        filter_row1.append(b);
    }
    f_all.add_css_class("active");
    lib_sidebar.append(&filter_row1);

    let filter_row2 = GtkBox::new(Orientation::Horizontal, 4);
    filter_row2.set_homogeneous(true);
    let f_fav = Button::with_label("★ Fav");
    let f_proton = Button::with_label("Proton");
    let f_linux = Button::with_label("Linux");
    for b in [&f_fav, &f_proton, &f_linux] {
        b.add_css_class("steam-chip");
        filter_row2.append(b);
    }
    lib_sidebar.append(&filter_row2);

    // Collection filter strip in sidebar
    let col_filter_box = GtkBox::new(Orientation::Horizontal, 4);
    let col_filter_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Automatic)
        .vscrollbar_policy(PolicyType::Never)
        .child(&col_filter_box)
        .build();
    col_filter_scroll.set_min_content_height(30);
    lib_sidebar.append(&col_filter_scroll);

    let lib_summary_lbl = Label::new(Some("Carregando bibliotecas..."));
    lib_summary_lbl.add_css_class("steam-muted");
    lib_summary_lbl.set_halign(Align::Start);
    lib_sidebar.append(&lib_summary_lbl);

    let game_list = ListBox::new();
    game_list.add_css_class("steam-list");
    game_list.set_selection_mode(SelectionMode::Single);
    let game_list_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&game_list)
        .build();
    lib_sidebar.append(&game_list_scroll);

    let lib_refresh_btn = Button::with_label("󰑐  Reescanear Bibliotecas");
    lib_refresh_btn.add_css_class("steam-secondary-btn");
    lib_sidebar.append(&lib_refresh_btn);

    lib_page.append(&lib_sidebar);

    // Right workspace: Showcase top filter bar (shown when sidebar hidden) + Detail / Poster Grid
    let lib_right = GtkBox::new(Orientation::Vertical, 10);
    lib_right.set_hexpand(true);
    lib_right.set_vexpand(true);
    lib_right.set_margin_top(14);
    lib_right.set_margin_bottom(14);
    lib_right.set_margin_start(16);
    lib_right.set_margin_end(16);

    let showcase_bar = GtkBox::new(Orientation::Horizontal, 8);
    let showcase_search = Entry::new();
    showcase_search.add_css_class("steam-input");
    showcase_search.set_hexpand(true);
    showcase_search.set_placeholder_text(Some("Buscar na sua estante de jogos ou AppID..."));
    let sc_btn_all = Button::with_label("Todos");
    let sc_btn_inst = Button::with_label("Instalados");
    let sc_btn_fav = Button::with_label("★ Favoritos");
    for b in [&sc_btn_all, &sc_btn_inst, &sc_btn_fav] {
        b.add_css_class("steam-chip");
    }
    sc_btn_all.add_css_class("active");
    showcase_bar.append(&showcase_search);
    showcase_bar.append(&sc_btn_all);
    showcase_bar.append(&sc_btn_inst);
    showcase_bar.append(&sc_btn_fav);
    showcase_bar.set_visible(false);
    lib_right.append(&showcase_bar);

    let lib_toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let lib_toast_lbl = Label::new(Some("Pronto — zero processos Chromium/CEF ativos."));
    lib_toast_lbl.add_css_class("steam-muted");
    lib_toast_lbl.set_halign(Align::Start);
    lib_toast_lbl.set_hexpand(true);
    lib_toast_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let btn_view_detail = Button::with_label("Detalhes");
    let btn_view_grid = Button::with_label("Grade Capas");
    btn_view_detail.add_css_class("steam-chip");
    btn_view_detail.add_css_class("active");
    btn_view_grid.add_css_class("steam-chip");
    lib_toolbar.append(&lib_toast_lbl);
    lib_toolbar.append(&btn_view_detail);
    lib_toolbar.append(&btn_view_grid);
    lib_right.append(&lib_toolbar);

    let lib_sub_stack = Stack::new();
    lib_sub_stack.set_vexpand(true);
    lib_sub_stack.set_hexpand(true);

    // Subview A: Game Detail Hero + Compatibility + Phase 2 News & Achievements
    let detail_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .build();
    let detail_box = GtkBox::new(Orientation::Vertical, 12);
    detail_scroll.set_child(Some(&detail_box));

    let hero_card = GtkBox::new(Orientation::Vertical, 12);
    hero_card.add_css_class("steam-hero-card");

    let hero_banner_wrap = GtkBox::new(Orientation::Vertical, 0);
    hero_banner_wrap.add_css_class("steam-hero-banner-wrap");
    hero_banner_wrap.set_overflow(gtk4::Overflow::Hidden);
    hero_banner_wrap.set_size_request(-1, 224);
    hero_banner_wrap.set_vexpand(false);
    let hero_banner = Picture::new();
    hero_banner.set_size_request(-1, 224);
    hero_banner.set_vexpand(false);
    hero_banner.set_can_shrink(true);
    hero_banner.set_content_fit(gtk4::ContentFit::Cover);
    hero_banner_wrap.append(&hero_banner);
    hero_card.append(&hero_banner_wrap);

    let hero_title_row = GtkBox::new(Orientation::Horizontal, 10);
    let hero_title = Label::new(Some("Selecione um jogo na biblioteca"));
    hero_title.add_css_class("steam-title");
    hero_title.set_halign(Align::Start);
    hero_title.set_hexpand(true);
    hero_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let hero_appid_badge = Label::new(Some("AppID --"));
    hero_appid_badge.add_css_class("steam-badge-neutral");
    hero_title_row.append(&hero_title);
    hero_title_row.append(&hero_appid_badge);
    hero_card.append(&hero_title_row);

    let hero_badges_row = FlowBox::new();
    hero_badges_row.set_selection_mode(SelectionMode::None);
    hero_badges_row.set_column_spacing(6);
    hero_badges_row.set_row_spacing(6);
    hero_badges_row.set_max_children_per_line(8);
    let badge_mode = Label::new(Some("Modo: --"));
    badge_mode.add_css_class("steam-badge");
    let badge_plat = Label::new(Some("Plataforma: --"));
    badge_plat.add_css_class("steam-badge-neutral");
    let badge_size = Label::new(Some("Disco: --"));
    badge_size.add_css_class("steam-badge-neutral");
    let badge_playtime = Label::new(Some("Tempo: --"));
    badge_playtime.add_css_class("steam-badge-neutral");
    let badge_protondb = Label::new(Some("ProtonDB: --"));
    badge_protondb.add_css_class("steam-badge");
    let badge_live_players = Label::new(Some("󰀎 -- jogando"));
    badge_live_players.add_css_class("steam-live-pill");
    for b in [
        &badge_mode,
        &badge_plat,
        &badge_size,
        &badge_playtime,
        &badge_protondb,
        &badge_live_players,
    ] {
        hero_badges_row.insert(b, -1);
    }
    hero_card.append(&hero_badges_row);

    let hero_actions = GtkBox::new(Orientation::Horizontal, 7);
    let btn_play = Button::with_label("▶  Jogar");
    btn_play.add_css_class("steam-primary-btn");
    let btn_stop = Button::with_label("■  Parar");
    btn_stop.add_css_class("steam-danger-btn");
    btn_stop.set_visible(false);
    let btn_install_steam = Button::with_label("󰓓  Instalar via Steam");
    btn_install_steam.add_css_class("steam-secondary-btn");
    btn_install_steam.set_visible(false);
    let btn_fav = Button::with_label("★  Favorito");
    btn_fav.add_css_class("steam-secondary-btn");
    let btn_open_in_store = Button::with_label("󰏬  Ver na Loja");
    btn_open_in_store.add_css_class("steam-secondary-btn");
    let btn_verify = Button::with_label("󰆓  SHA-1");
    btn_verify.add_css_class("steam-secondary-btn");
    let btn_cloud = Button::with_label("󰅟  Cloud");
    btn_cloud.add_css_class("steam-secondary-btn");
    let btn_folder = Button::with_label("󰉋  Pasta");
    btn_folder.add_css_class("steam-secondary-btn");

    // Custom artwork MenuButton (Hero / Cover / Reset)
    let btn_art_menu = MenuButton::new();
    btn_art_menu.set_label("󰸉  Arte");
    btn_art_menu.add_css_class("steam-secondary-btn");
    let art_pop = Popover::new();
    let art_pop_box = GtkBox::new(Orientation::Vertical, 6);
    art_pop_box.set_margin_top(6);
    art_pop_box.set_margin_bottom(6);
    art_pop_box.set_margin_start(6);
    art_pop_box.set_margin_end(6);
    let btn_art_hero = Button::with_label("Trocar Banner Hero (PNG/JPG/WebP)...");
    btn_art_hero.add_css_class("steam-secondary-btn");
    let btn_art_cover = Button::with_label("Trocar Capa da Grade (PNG/JPG/WebP)...");
    btn_art_cover.add_css_class("steam-secondary-btn");
    let btn_art_reset = Button::with_label("Restaurar Arte Original Steam");
    btn_art_reset.add_css_class("steam-danger-btn");
    art_pop_box.append(&btn_art_hero);
    art_pop_box.append(&btn_art_cover);
    art_pop_box.append(&btn_art_reset);
    art_pop.set_child(Some(&art_pop_box));
    btn_art_menu.set_popover(Some(&art_pop));

    hero_actions.append(&btn_play);
    hero_actions.append(&btn_stop);
    hero_actions.append(&btn_install_steam);
    hero_actions.append(&btn_fav);
    hero_actions.append(&btn_open_in_store);
    hero_actions.append(&btn_verify);
    hero_actions.append(&btn_cloud);
    hero_actions.append(&btn_folder);
    hero_actions.append(&btn_art_menu);
    hero_card.append(&hero_actions);

    // Per-game Collections assignment bar
    let game_cols_row = GtkBox::new(Orientation::Horizontal, 6);
    let game_cols_lbl = Label::new(Some("Coleções:"));
    game_cols_lbl.add_css_class("steam-muted");
    let game_cols_chips = GtkBox::new(Orientation::Horizontal, 5);
    let quick_col_entry = Entry::new();
    quick_col_entry.add_css_class("steam-input");
    quick_col_entry.set_width_chars(16);
    quick_col_entry.set_placeholder_text(Some("+ Nova coleção..."));
    let btn_quick_col = Button::with_label("+");
    btn_quick_col.add_css_class("steam-chip");
    game_cols_row.append(&game_cols_lbl);
    game_cols_row.append(&game_cols_chips);
    game_cols_row.append(&quick_col_entry);
    game_cols_row.append(&btn_quick_col);
    hero_card.append(&game_cols_row);

    let hero_status_lbl = Label::new(Some(""));
    hero_status_lbl.add_css_class("steam-muted");
    hero_status_lbl.set_halign(Align::Start);
    hero_status_lbl.set_wrap(true);
    hero_card.append(&hero_status_lbl);
    detail_box.append(&hero_card);

    // Per-game Linux/Proton launch settings card
    let cfg_card = GtkBox::new(Orientation::Vertical, 10);
    cfg_card.add_css_class("steam-card");
    let cfg_hdr = Label::new(Some("⚙  COMPATIBILIDADE LINUX, PROTON & PONTE HÍBRIDA"));
    cfg_hdr.add_css_class("steam-h2");
    cfg_hdr.set_halign(Align::Start);
    cfg_card.append(&cfg_hdr);

    let row_sel = GtkBox::new(Orientation::Horizontal, 12);
    let mode_box = GtkBox::new(Orientation::Vertical, 4);
    mode_box.set_hexpand(true);
    let mode_lbl = Label::new(Some("Modo de Execução:"));
    mode_lbl.add_css_class("steam-muted");
    mode_lbl.set_halign(Align::Start);
    let mode_strings = StringList::new(&[
        LaunchModePref::Auto.label(),
        LaunchModePref::ProtonDirect.label(),
        LaunchModePref::NativeLinux.label(),
        LaunchModePref::SteamSilentBridge.label(),
    ]);
    let dd_mode = DropDown::new(Some(mode_strings), gtk4::Expression::NONE);
    mode_box.append(&mode_lbl);
    mode_box.append(&dd_mode);

    let proton_box = GtkBox::new(Orientation::Vertical, 4);
    proton_box.set_hexpand(true);
    let proton_lbl = Label::new(Some("Versão do Proton:"));
    proton_lbl.add_css_class("steam-muted");
    proton_lbl.set_halign(Align::Start);
    let proton_names: Vec<String> = std::iter::once("Automático (Mais recente)".to_string())
        .chain(env_state.borrow().protons.iter().map(|p| p.name.clone()))
        .collect();
    let proton_refs: Vec<&str> = proton_names.iter().map(String::as_str).collect();
    let dd_proton = DropDown::new(Some(StringList::new(&proton_refs)), gtk4::Expression::NONE);
    proton_box.append(&proton_lbl);
    proton_box.append(&dd_proton);
    row_sel.append(&mode_box);
    row_sel.append(&proton_box);
    cfg_card.append(&row_sel);

    let checks_row = GtkBox::new(Orientation::Horizontal, 10);
    let chk_low_latency = CheckButton::with_label("Baixa Latência (NTSYNC/Reflex)");
    let chk_mangohud = CheckButton::with_label("MangoHud");
    let chk_wayland = CheckButton::with_label("Proton Wayland");
    let chk_gamescope = CheckButton::with_label("Gamescope");
    let chk_gamemode = CheckButton::with_label("GameMode Soberano");
    for c in [
        &chk_low_latency,
        &chk_mangohud,
        &chk_wayland,
        &chk_gamescope,
        &chk_gamemode,
    ] {
        checks_row.append(c);
    }
    cfg_card.append(&checks_row);

    let args_row = GtkBox::new(Orientation::Horizontal, 8);
    let entry_env = Entry::new();
    entry_env.add_css_class("steam-input");
    entry_env.set_hexpand(true);
    entry_env.set_placeholder_text(Some("Variáveis ENV (ex: DXVK_HUD=fps PROTON_LOG=1)"));
    let entry_args = Entry::new();
    entry_args.add_css_class("steam-input");
    entry_args.set_hexpand(true);
    entry_args.set_placeholder_text(Some("Argumentos de lançamento (ex: -novid -fullscreen)"));
    let btn_save_cfg = Button::with_label("Salvar Opções");
    btn_save_cfg.add_css_class("steam-primary-btn");
    args_row.append(&entry_env);
    args_row.append(&entry_args);
    args_row.append(&btn_save_cfg);
    cfg_card.append(&args_row);

    let cloud_list_lbl = Label::new(Some(
        "Steam Cloud: clique em 'Cloud' para inspecionar arquivos sincronizados.",
    ));
    cloud_list_lbl.add_css_class("steam-muted");
    cloud_list_lbl.set_halign(Align::Start);
    cloud_list_lbl.set_wrap(true);
    cfg_card.append(&cloud_list_lbl);
    detail_box.append(&cfg_card);

    // Phase 2 Split: News/Patch Notes (Left) + Global Achievements (Right)
    let comm_row = GtkBox::new(Orientation::Horizontal, 12);
    comm_row.set_homogeneous(true);

    let news_card = GtkBox::new(Orientation::Vertical, 8);
    news_card.add_css_class("steam-card");
    let news_hdr = Label::new(Some("󰎕  NOVIDADES & PATCH NOTES"));
    news_hdr.add_css_class("steam-h2");
    news_hdr.set_halign(Align::Start);
    let news_items_box = GtkBox::new(Orientation::Vertical, 6);
    news_card.append(&news_hdr);
    news_card.append(&news_items_box);
    comm_row.append(&news_card);

    let achiev_card = GtkBox::new(Orientation::Vertical, 8);
    achiev_card.add_css_class("steam-card");
    let achiev_hdr = Label::new(Some("󰔸  CONQUISTAS GLOBAIS STEAM"));
    achiev_hdr.add_css_class("steam-h2");
    achiev_hdr.set_halign(Align::Start);
    let achiev_items_box = GtkBox::new(Orientation::Vertical, 6);
    achiev_card.append(&achiev_hdr);
    achiev_card.append(&achiev_items_box);
    comm_row.append(&achiev_card);

    detail_box.append(&comm_row);
    lib_sub_stack.add_named(&detail_scroll, Some("detail"));

    // Subview B: Poster Grid / Showcase / Shelf (with lazy pagination for 300+ libraries)
    let poster_outer = GtkBox::new(Orientation::Vertical, 12);
    let poster_flow = FlowBox::new();
    poster_flow.set_valign(Align::Start);
    poster_flow.set_selection_mode(SelectionMode::None);
    poster_flow.set_min_children_per_line(3);
    poster_flow.set_max_children_per_line(7);
    poster_flow.set_column_spacing(12);
    poster_flow.set_row_spacing(12);
    poster_flow.set_homogeneous(true);
    poster_outer.append(&poster_flow);

    let btn_grid_more = Button::with_label("⬇  Mostrar mais jogos na grade (+60)");
    btn_grid_more.add_css_class("steam-secondary-btn");
    btn_grid_more.set_halign(Align::Center);
    btn_grid_more.set_visible(false);
    poster_outer.append(&btn_grid_more);

    let poster_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&poster_outer)
        .build();
    lib_sub_stack.add_named(&poster_scroll, Some("grid"));

    lib_right.append(&lib_sub_stack);
    lib_page.append(&lib_right);
    stack.add_named(&lib_page, Some("library"));

    // ------------------------------------------------------------------ TAB 3: DOWNLOADS & STORAGE
    let dl_page = GtkBox::new(Orientation::Vertical, 14);
    dl_page.set_margin_top(16);
    dl_page.set_margin_bottom(16);
    dl_page.set_margin_start(18);
    dl_page.set_margin_end(18);

    let dl_card = GtkBox::new(Orientation::Vertical, 10);
    dl_card.add_css_class("steam-hero-card");
    let dl_hdr = Label::new(Some(
        "󰇚  MOTOR DE DOWNLOAD CDN PARALELO (16 WORKERS · AES-256 + PWRITE64 + SHA-1)",
    ));
    dl_hdr.add_css_class("steam-h2");
    dl_hdr.set_halign(Align::Start);
    let dl_status = Label::new(Some(
        "Nenhum download em andamento. Selecione um jogo não instalado na Biblioteca para baixar em paralelo direto dos servidores Steam CDN.",
    ));
    dl_status.add_css_class("steam-muted");
    dl_status.set_halign(Align::Start);
    dl_status.set_wrap(true);
    let dl_progress = ProgressBar::new();
    dl_progress.set_fraction(0.0);
    let dl_controls = GtkBox::new(Orientation::Horizontal, 8);
    let dl_speed_lbl = Label::new(Some("0.0 MB/s"));
    dl_speed_lbl.add_css_class("steam-badge");
    let dl_drive_lbl = Label::new(Some("Disco de destino:"));
    dl_drive_lbl.add_css_class("steam-muted");
    let drive_labels = build_drive_labels(&env_state.borrow().libraries);
    let drive_refs: Vec<&str> = drive_labels.iter().map(String::as_str).collect();
    let dd_dl_drive = DropDown::new(Some(StringList::new(&drive_refs)), gtk4::Expression::NONE);
    let initial_drive_idx = default_drive_index(&env_state.borrow().libraries);
    dd_dl_drive.set_selected(initial_drive_idx);
    let btn_dl_pause = Button::with_label("⏸ Pausar");
    btn_dl_pause.add_css_class("steam-secondary-btn");
    btn_dl_pause.set_visible(false);
    let btn_dl_retry = Button::with_label("⬇ Baixar no disco selecionado");
    btn_dl_retry.add_css_class("steam-primary-btn");
    btn_dl_retry.set_visible(false);
    let btn_dl_cancel = Button::with_label("Cancelar Download");
    btn_dl_cancel.add_css_class("steam-danger-btn");
    btn_dl_cancel.set_sensitive(false);
    let dl_drive_notice = Label::new(Some(""));
    dl_drive_notice.add_css_class("steam-drive-pill");
    dl_drive_notice.set_halign(Align::Start);
    dl_drive_notice.set_wrap(true);
    dl_drive_notice.set_visible(false);
    dl_controls.append(&dl_speed_lbl);
    dl_controls.append(&dl_drive_lbl);
    dl_controls.append(&dd_dl_drive);
    dl_controls.append(&btn_dl_pause);
    dl_controls.append(&btn_dl_retry);
    dl_controls.append(&btn_dl_cancel);
    dl_card.append(&dl_hdr);
    dl_card.append(&dl_status);
    dl_card.append(&dl_progress);
    dl_card.append(&dl_controls);
    dl_card.append(&dl_drive_notice);
    dl_page.append(&dl_card);

    let drives_hdr = Label::new(Some("󰋊  BIBLIOTECAS STEAM MULTI-DISCO DETECTADAS"));
    drives_hdr.add_css_class("steam-h2");
    drives_hdr.set_halign(Align::Start);
    dl_page.append(&drives_hdr);

    let drives_box = GtkBox::new(Orientation::Vertical, 10);
    let drives_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&drives_box)
        .build();
    dl_page.append(&drives_scroll);
    stack.add_named(&dl_page, Some("downloads"));

    // ------------------------------------------------------------------ TAB 4: AMIGOS & CHAT
    let friends_page = GtkBox::new(Orientation::Horizontal, 12);
    friends_page.set_margin_top(14);
    friends_page.set_margin_bottom(14);
    friends_page.set_margin_start(16);
    friends_page.set_margin_end(16);

    let fr_left = GtkBox::new(Orientation::Vertical, 8);
    fr_left.add_css_class("steam-card");
    fr_left.set_width_request(320);
    let fr_hdr_row = GtkBox::new(Orientation::Horizontal, 6);
    let fr_hdr = Label::new(Some("AMIGOS STEAM (CM AO VIVO)"));
    fr_hdr.add_css_class("steam-h2");
    fr_hdr.set_hexpand(true);
    fr_hdr.set_halign(Align::Start);
    let btn_st_online = Button::with_label("Online");
    let btn_st_away = Button::with_label("Ausente");
    let btn_st_invis = Button::with_label("Invisível");
    for b in [&btn_st_online, &btn_st_away, &btn_st_invis] {
        b.add_css_class("steam-chip");
    }
    btn_st_online.add_css_class("active");
    fr_hdr_row.append(&fr_hdr);
    fr_left.append(&fr_hdr_row);
    let fr_st_bar = GtkBox::new(Orientation::Horizontal, 4);
    fr_st_bar.append(&btn_st_online);
    fr_st_bar.append(&btn_st_away);
    fr_st_bar.append(&btn_st_invis);
    fr_left.append(&fr_st_bar);

    let friends_list = ListBox::new();
    friends_list.add_css_class("steam-list");
    let fr_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&friends_list)
        .build();
    fr_left.append(&fr_scroll);
    friends_page.append(&fr_left);

    let chat_right = GtkBox::new(Orientation::Vertical, 8);
    chat_right.add_css_class("steam-card");
    chat_right.set_hexpand(true);
    let chat_header = Label::new(Some(
        "Conecte sua conta na aba 'Conta & Ponte' para conversar com amigos via WebSocket CM.",
    ));
    chat_header.add_css_class("steam-h2");
    chat_header.set_halign(Align::Start);
    chat_right.append(&chat_header);
    chat_right.append(&Separator::new(Orientation::Horizontal));

    let chat_messages_box = GtkBox::new(Orientation::Vertical, 6);
    let chat_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&chat_messages_box)
        .build();
    chat_right.append(&chat_scroll);

    let chat_send_row = GtkBox::new(Orientation::Horizontal, 8);
    let chat_entry = Entry::new();
    chat_entry.add_css_class("steam-input");
    chat_entry.set_hexpand(true);
    chat_entry.set_placeholder_text(Some("Escreva uma mensagem..."));
    let btn_chat_send = Button::with_label("Enviar");
    btn_chat_send.add_css_class("steam-primary-btn");
    chat_send_row.append(&chat_entry);
    chat_send_row.append(&btn_chat_send);
    chat_right.append(&chat_send_row);
    friends_page.append(&chat_right);
    stack.add_named(&friends_page, Some("friends"));

    // ------------------------------------------------------------------ TAB 5: CONTA & PONTE LINUX
    let acct_page = GtkBox::new(Orientation::Horizontal, 14);
    acct_page.set_margin_top(16);
    acct_page.set_margin_bottom(16);
    acct_page.set_margin_start(18);
    acct_page.set_margin_end(18);

    let auth_card = GtkBox::new(Orientation::Vertical, 10);
    auth_card.add_css_class("steam-card");
    auth_card.set_hexpand(true);
    let auth_hdr = Label::new(Some("󰌾  AUTENTICAÇÃO NATIVA STEAM (QR CODE CAIRO + RSA)"));
    auth_hdr.add_css_class("steam-h2");
    auth_hdr.set_halign(Align::Start);
    auth_card.append(&auth_hdr);

    let auth_status_lbl = Label::new(Some(
        if let Some(ref s) = *session_state.borrow() {
            format!(
                "Sessão salva: {} (SteamID: {}) · Credenciais em ~/.config/soberano/steam/ (0600)",
                s.account_name, s.steam_id
            )
        } else {
            "Nenhuma conta Steam conectada. Escaneie o QR Code com o app Steam Mobile ou faça login com usuário/senha.".to_string()
        }
        .as_str(),
    ));
    auth_status_lbl.add_css_class("steam-muted");
    auth_status_lbl.set_halign(Align::Start);
    auth_status_lbl.set_wrap(true);
    auth_card.append(&auth_status_lbl);

    let qr_wrap = GtkBox::new(Orientation::Horizontal, 16);
    let qr_frame = GtkBox::new(Orientation::Vertical, 0);
    qr_frame.add_css_class("steam-qr-frame");
    let qr_canvas = gtk4::DrawingArea::new();
    qr_canvas.set_content_width(204);
    qr_canvas.set_content_height(204);
    {
        let qr_ref = Rc::clone(&qr_url_state);
        qr_canvas.set_draw_func(move |_, cr, w, h| {
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();
            if let Some(ref url) = *qr_ref.borrow() {
                if let Ok(code) = QrCode::new(url.as_bytes()) {
                    let n = code.width() as f64;
                    let pad = 12.0;
                    let cell = ((w.min(h) as f64) - pad * 2.0) / n;
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                    for y in 0..code.width() {
                        for x in 0..code.width() {
                            if code[(x, y)] == qrcode::Color::Dark {
                                cr.rectangle(
                                    pad + x as f64 * cell,
                                    pad + y as f64 * cell,
                                    cell.ceil(),
                                    cell.ceil(),
                                );
                            }
                        }
                    }
                    let _ = cr.fill();
                }
            } else {
                cr.set_source_rgb(0.15, 0.15, 0.18);
                cr.set_font_size(12.0);
                cr.move_to(26.0, h as f64 * 0.5);
                let _ = cr.show_text("Clique em 'Gerar QR Code'");
                cr.new_path();
            }
        });
    }
    qr_frame.append(&qr_canvas);
    qr_wrap.append(&qr_frame);

    let qr_btns = GtkBox::new(Orientation::Vertical, 8);
    qr_btns.set_hexpand(true);
    let btn_qr_gen = Button::with_label("󰐲  Gerar QR Code Steam Mobile");
    btn_qr_gen.add_css_class("steam-primary-btn");
    let btn_logout = Button::with_label("󰍃  Desconectar Sessão");
    btn_logout.add_css_class("steam-danger-btn");
    btn_logout.set_visible(session_state.borrow().is_some());
    let qr_hint_lbl = Label::new(Some(
        "1. Abra o app Steam no celular\n2. Toque no ícone de QR Code\n3. Escaneie o código ao lado para autenticar direto via CM WebSocket.",
    ));
    qr_hint_lbl.add_css_class("steam-muted");
    qr_hint_lbl.set_halign(Align::Start);
    qr_hint_lbl.set_wrap(true);
    qr_btns.append(&btn_qr_gen);
    qr_btns.append(&qr_hint_lbl);
    qr_btns.append(&btn_logout);
    qr_wrap.append(&qr_btns);
    auth_card.append(&qr_wrap);

    auth_card.append(&Separator::new(Orientation::Horizontal));

    let cred_lbl = Label::new(Some(
        "Ou entre com Usuário + Senha (Criptografia RSA PKCS#1 v1.5):",
    ));
    cred_lbl.add_css_class("steam-muted");
    cred_lbl.set_halign(Align::Start);
    let entry_user = Entry::new();
    entry_user.add_css_class("steam-input");
    entry_user.set_placeholder_text(Some("Nome de usuário Steam"));
    let entry_pass = Entry::new();
    entry_pass.add_css_class("steam-input");
    entry_pass.set_visibility(false);
    entry_pass.set_placeholder_text(Some("Senha Steam"));
    let cred_row = GtkBox::new(Orientation::Horizontal, 8);
    let btn_cred_login = Button::with_label("Entrar com Senha");
    btn_cred_login.add_css_class("steam-primary-btn");
    let entry_guard = Entry::new();
    entry_guard.add_css_class("steam-input");
    entry_guard.set_placeholder_text(Some("Código Steam Guard 2FA"));
    entry_guard.set_visible(false);
    let btn_guard_submit = Button::with_label("Enviar Código");
    btn_guard_submit.add_css_class("steam-secondary-btn");
    btn_guard_submit.set_visible(false);
    cred_row.append(&btn_cred_login);
    cred_row.append(&entry_guard);
    cred_row.append(&btn_guard_submit);
    auth_card.append(&cred_lbl);
    auth_card.append(&entry_user);
    auth_card.append(&entry_pass);
    auth_card.append(&cred_row);
    acct_page.append(&auth_card);

    let bridge_card = GtkBox::new(Orientation::Vertical, 10);
    bridge_card.add_css_class("steam-card");
    bridge_card.set_width_request(460);
    let br_hdr = Label::new(Some("󰒓  PONTE HÍBRIDA LINUX & DIAGNÓSTICO ABI"));
    br_hdr.add_css_class("steam-h2");
    br_hdr.set_halign(Align::Start);
    bridge_card.append(&br_hdr);

    let bridge_diag_box = GtkBox::new(Orientation::Vertical, 6);
    let populate_diag =
        |target: &GtkBox, env: &LocalSteamEnvironment, probe: &SteamClientAbiProbe| {
            while let Some(c) = target.first_child() {
                target.remove(&c);
            }
            let add_line = |k: &str, v: String| {
                let r = GtkBox::new(Orientation::Horizontal, 8);
                let lk = Label::new(Some(k));
                lk.add_css_class("steam-badge");
                let lv = Label::new(Some(&v));
                lv.add_css_class("steam-muted");
                lv.set_halign(Align::Start);
                lv.set_wrap(true);
                lv.set_hexpand(true);
                r.append(&lk);
                r.append(&lv);
                target.append(&r);
            };
            add_line(
                "steamclient.so",
                format!(
                    "{} — {}",
                    probe
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "Ausente".to_string()),
                    probe.detail
                ),
            );
            add_line(
                "Protons",
                if env.protons.is_empty() {
                    "Nenhum Proton encontrado".to_string()
                } else {
                    env.protons
                        .iter()
                        .map(|p| p.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ")
                },
            );
            add_line(
                "Steam Runtimes",
                if env.runtimes.is_empty() {
                    "Nenhum SteamLinuxRuntime encontrado".to_string()
                } else {
                    env.runtimes
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ")
                },
            );
            add_line(
                "Wrappers",
                format!(
                    "steam={} · mangohud={} · gamescope={} · gamemode={} · wine={}",
                    if env.wrappers.steam_bin.is_some() { "✓" } else { "✗" },
                    if env.wrappers.mangohud.is_some() { "✓" } else { "✗" },
                    if env.wrappers.gamescope.is_some() { "✓" } else { "✗" },
                    if env.wrappers.gamemoderun.is_some() { "✓" } else { "✗" },
                    if env.wrappers.wine.is_some() { "✓" } else { "✗" },
                ),
            );
            add_line(
                "Contas Locais",
                if env.accounts.is_empty() {
                    "Nenhuma conta em loginusers.vdf".to_string()
                } else {
                    env.accounts
                        .iter()
                        .map(|a| format!("{} ({})", a.persona_name, a.steam_id))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            );
            add_line(
                "Política Híbrida",
                "Jogos sem anti-cheat/DRM rodam em Proton Direto ou Nativo Linux (0% CEF). Jogos com EAC, BattlEye, VAC ou SteamStub (.bind) usam automaticamente a Ponte Steam Silenciosa.".to_string(),
            );
        };
    populate_diag(&bridge_diag_box, &env_state.borrow(), &abi_probe);
    bridge_card.append(&bridge_diag_box);
    acct_page.append(&bridge_card);
    stack.add_named(&acct_page, Some("account"));

    // ------------------------------------------------------------------ HELPERS & STATE BINDINGS
    let all_nav_pairs: Rc<Vec<(Button, &'static str)>> = Rc::new(vec![
        (nav_lib.clone(), "library"),
        (nav_store.clone(), "store"),
        (nav_dl.clone(), "downloads"),
        (nav_friends.clone(), "friends"),
        (nav_acct.clone(), "account"),
        (nav_custom.clone(), "customize"),
    ]);

    let switch_nav_tab: Rc<dyn Fn(&str)> = {
        let st = stack.clone();
        let navs = Rc::clone(&all_nav_pairs);
        Rc::new(move |target: &str| {
            st.set_visible_child_name(target);
            for (b, name) in navs.iter() {
                if *name == target {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
        })
    };

    let update_drive_notice: Rc<dyn Fn()> = {
        let act_r = Rc::clone(&active_download);
        let pau_r = Rc::clone(&paused_download);
        let env_r = Rc::clone(&env_state);
        let dd_r = dd_dl_drive.clone();
        let notice = dl_drive_notice.clone();
        Rc::new(move || {
            let sel_idx = dd_r.selected() as usize;
            let sel_path = env_r.borrow().libraries.get(sel_idx).map(|d| d.root.clone());
            let info = if let Some(act) = act_r.borrow().as_ref() {
                Some(format_drive_notice_text(true, &act.drive, sel_path.as_deref()))
            } else if let Some(pau) = pau_r.borrow().as_ref() {
                Some(format_drive_notice_text(false, &pau.drive, sel_path.as_deref()))
            } else {
                None
            };
            match info {
                Some((is_warn, text)) => {
                    notice.set_text(&text);
                    notice.remove_css_class("steam-warn-banner");
                    notice.remove_css_class("steam-drive-pill");
                    notice.add_css_class(if is_warn {
                        "steam-warn-banner"
                    } else {
                        "steam-drive-pill"
                    });
                    notice.set_visible(true);
                }
                None => {
                    notice.set_visible(false);
                }
            }
        })
    };

    let render_drives: Rc<dyn Fn()> = {
        let dbox = drives_box.clone();
        let env_r = Rc::clone(&env_state);
        let dd_drv = dd_dl_drive.clone();
        let upd_notice = Rc::clone(&update_drive_notice);
        let upd_notice_cb = Rc::clone(&update_drive_notice);
        let last_selected_root: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(
            env_state
                .borrow()
                .libraries
                .get(initial_drive_idx as usize)
                .map(|d| d.root.clone()),
        ));
        let dd_track = dd_dl_drive.clone();
        let env_track = Rc::clone(&env_state);
        let last_track = Rc::clone(&last_selected_root);
        dd_track.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            if let Some(d) = env_track.borrow().libraries.get(idx) {
                *last_track.borrow_mut() = Some(d.root.clone());
            }
            upd_notice_cb();
        });
        Rc::new(move || {
            let env = env_r.borrow();
            let prev_root = last_selected_root.borrow().clone();
            let labels = build_drive_labels(&env.libraries);
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            dd_drv.set_model(Some(&StringList::new(&refs)));
            let target_idx = prev_root
                .as_ref()
                .and_then(|pr| env.libraries.iter().position(|d| &d.root == pr))
                .map(|i| i as u32)
                .unwrap_or_else(|| default_drive_index(&env.libraries));
            if !env.libraries.is_empty() {
                dd_drv.set_selected(target_idx);
            }
            drop(env);
            upd_notice();
            while let Some(c) = dbox.first_child() {
                dbox.remove(&c);
            }
            for drv in &env_r.borrow().libraries {
                let card = GtkBox::new(Orientation::Vertical, 6);
                card.add_css_class("steam-card");
                let r1 = GtkBox::new(Orientation::Horizontal, 8);
                let lbl = Label::new(Some(&format!(
                    "󰋊  {}  ({})",
                    drv.root.display(),
                    drv.label
                )));
                lbl.add_css_class("steam-h2");
                lbl.set_hexpand(true);
                lbl.set_halign(Align::Start);
                let free_lbl = Label::new(Some(&format!(
                    "{} livres de {} · {} apps ({})",
                    library::format_bytes(drv.free_bytes),
                    library::format_bytes(drv.total_bytes),
                    drv.game_count,
                    library::format_bytes(drv.used_by_games)
                )));
                free_lbl.add_css_class("steam-badge-neutral");
                r1.append(&lbl);
                r1.append(&free_lbl);
                let pb = ProgressBar::new();
                let frac = if drv.total_bytes > 0 {
                    (drv.total_bytes.saturating_sub(drv.free_bytes)) as f64 / drv.total_bytes as f64
                } else {
                    0.0
                };
                pb.set_fraction(frac.clamp(0.0, 1.0));
                card.append(&r1);
                card.append(&pb);
                dbox.append(&card);
            }
        })
    };
    render_drives();

    let request_art_async = {
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        let req_set = Rc::clone(&requested_art);
        let sem_c = Arc::clone(&art_sem);
        Rc::new(move |app_id: u32, kind: ArtKind| {
            let kcode = match kind {
                ArtKind::Cover => 0,
                ArtKind::Header => 1,
                ArtKind::Hero => 2,
            };
            if !req_set.borrow_mut().insert((app_id, kcode)) {
                return;
            }
            let http2 = Arc::clone(&http_c);
            let tx2 = tx_c.clone();
            let sem2 = Arc::clone(&sem_c);
            rt_c.spawn(async move {
                let _permit = sem2.acquire_owned().await.ok();
                if let Some(p) = store_api::fetch_or_cached_art(&http2, app_id, kind).await {
                    let _ = tx2.send(UiMsg::ArtReady(app_id, kind, p));
                }
            });
        })
    };

    let render_news_box: Rc<dyn Fn(&[AppNewsItem])> = {
        let nbox = news_items_box.clone();
        Rc::new(move |items: &[AppNewsItem]| {
            while let Some(c) = nbox.first_child() {
                nbox.remove(&c);
            }
            if items.is_empty() {
                let empty = Label::new(Some("Nenhuma notícia recente disponível para este jogo."));
                empty.add_css_class("steam-muted");
                empty.set_halign(Align::Start);
                nbox.append(&empty);
                return;
            }
            for it in items.iter().take(4) {
                let nc = GtkBox::new(Orientation::Vertical, 4);
                nc.add_css_class("steam-news-card");
                let top = GtkBox::new(Orientation::Horizontal, 6);
                let title = Label::new(Some(&it.title));
                title.set_halign(Align::Start);
                title.set_hexpand(true);
                title.set_wrap(true);
                let dt = Label::new(Some(&store_api::format_unix_date(it.date_unix)));
                dt.add_css_class("steam-badge-neutral");
                dt.set_valign(Align::Start);
                top.append(&title);
                top.append(&dt);
                nc.append(&top);

                let body = Label::new(Some(&it.excerpt));
                body.add_css_class("steam-muted");
                body.set_halign(Align::Start);
                body.set_wrap(true);
                nc.append(&body);

                if it.full_text.len() > it.excerpt.len() + 10 {
                    let expanded = Rc::new(RefCell::new(false));
                    let btn_exp = Button::with_label("Ler completo");
                    btn_exp.add_css_class("steam-chip");
                    btn_exp.set_halign(Align::Start);
                    let b_lbl = body.clone();
                    let ex_txt = it.excerpt.clone();
                    let full_txt = it.full_text.clone();
                    let b_self = btn_exp.clone();
                    btn_exp.connect_clicked(move |_| {
                        let mut e = expanded.borrow_mut();
                        *e = !*e;
                        if *e {
                            b_lbl.set_text(&full_txt);
                            b_self.set_label("Recolher");
                        } else {
                            b_lbl.set_text(&ex_txt);
                            b_self.set_label("Ler completo");
                        }
                    });
                    nc.append(&btn_exp);
                }
                nbox.append(&nc);
            }
        })
    };

    let render_achiev_box: Rc<dyn Fn(&[GlobalAchievement])> = {
        let abox = achiev_items_box.clone();
        let ahdr = achiev_hdr.clone();
        Rc::new(move |list: &[GlobalAchievement]| {
            while let Some(c) = abox.first_child() {
                abox.remove(&c);
            }
            if list.is_empty() {
                ahdr.set_text("󰔸  CONQUISTAS GLOBAIS STEAM");
                let empty = Label::new(Some("Este título não possui conquistas globais registradas."));
                empty.add_css_class("steam-muted");
                empty.set_halign(Align::Start);
                abox.append(&empty);
                return;
            }
            ahdr.set_text(&format!("󰔸  CONQUISTAS GLOBAIS ({} no total)", list.len()));
            // Show top 4 most common + 4 rarest achievements
            let mut picks: Vec<&GlobalAchievement> = list.iter().take(4).collect();
            if list.len() > 8 {
                let rares: Vec<&GlobalAchievement> = list.iter().rev().take(4).collect();
                for r in rares.into_iter().rev() {
                    picks.push(r);
                }
            } else if list.len() > 4 {
                picks.extend(list.iter().skip(4));
            }
            for a in picks {
                let row = GtkBox::new(Orientation::Vertical, 3);
                row.add_css_class("steam-achiev-row");
                let top = GtkBox::new(Orientation::Horizontal, 6);
                let nm = Label::new(Some(&a.display_name));
                nm.set_halign(Align::Start);
                nm.set_hexpand(true);
                nm.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let pct = Label::new(Some(&format!("{:.1}%", a.percent)));
                pct.add_css_class(if a.percent < 10.0 {
                    "steam-badge"
                } else {
                    "steam-badge-neutral"
                });
                top.append(&nm);
                top.append(&pct);
                let pb = ProgressBar::new();
                pb.set_fraction((a.percent / 100.0).clamp(0.0, 1.0));
                row.append(&top);
                row.append(&pb);
                abox.append(&row);
            }
        })
    };

    // Forward-declared slot for cross-refreshing Customize tab collections list
    let custom_refresh_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

    let refresh_game_collection_chips: Rc<dyn Fn()> = {
        let chips_box = game_cols_chips.clone();
        let sel_r = Rc::clone(&selected_app_state);
        let cfg_r = Rc::clone(&cfg_state);
        let cust_slot = Rc::clone(&custom_refresh_slot);
        Rc::new(move || {
            while let Some(c) = chips_box.first_child() {
                chips_box.remove(&c);
            }
            let Some(aid) = *sel_r.borrow() else { return };
            let cols: Vec<(String, bool)> = cfg_r
                .borrow()
                .collections
                .iter()
                .map(|(k, ids)| (k.clone(), ids.contains(&aid)))
                .collect();
            if cols.is_empty() {
                let hint = Label::new(Some("Nenhuma (digite ao lado para criar)"));
                hint.add_css_class("steam-muted");
                chips_box.append(&hint);
                return;
            }
            for (cname, in_col) in cols {
                let b = Button::with_label(&if in_col {
                    format!("✓ {cname}")
                } else {
                    cname.clone()
                });
                b.add_css_class("steam-chip");
                if in_col {
                    b.add_css_class("active");
                }
                let cfg_c = Rc::clone(&cfg_r);
                let name_c = cname.clone();
                let btn_c = b.clone();
                let cs_c = Rc::clone(&cust_slot);
                b.connect_clicked(move |_| {
                    let now_in = {
                        let mut cfg = cfg_c.borrow_mut();
                        let added = cfg.toggle_collection_member(&name_c, aid);
                        let _ = cfg.save();
                        added
                    };
                    if now_in {
                        btn_c.set_label(&format!("✓ {name_c}"));
                        btn_c.add_css_class("active");
                    } else {
                        btn_c.set_label(&name_c);
                        btn_c.remove_css_class("active");
                    }
                    if let Some(ref f) = *cs_c.borrow() {
                        f();
                    }
                });
                chips_box.append(&b);
            }
        })
    };

    let refresh_detail: Rc<dyn Fn()> = {
        let env_r = Rc::clone(&env_state);
        let cfg_r = Rc::clone(&cfg_state);
        let sel_r = Rc::clone(&selected_app_state);
        let run_r = Rc::clone(&running_game);
        let act_dl_r = Rc::clone(&active_download);
        let pau_dl_r = Rc::clone(&paused_download);
        let pdb_r = Rc::clone(&protondb_cache);
        let lp_r = Rc::clone(&live_players_cache);
        let nw_r = Rc::clone(&news_cache);
        let ac_r = Rc::clone(&achiev_cache);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        let req_art = Rc::clone(&request_art_async);
        let ren_news = Rc::clone(&render_news_box);
        let ren_ach = Rc::clone(&render_achiev_box);
        let ref_gcols = Rc::clone(&refresh_game_collection_chips);
        let hero_banner = hero_banner.clone();
        let hero_title = hero_title.clone();
        let hero_appid_badge = hero_appid_badge.clone();
        let badge_mode = badge_mode.clone();
        let badge_plat = badge_plat.clone();
        let badge_size = badge_size.clone();
        let badge_playtime = badge_playtime.clone();
        let badge_protondb = badge_protondb.clone();
        let badge_live_players = badge_live_players.clone();
        let news_card = news_card.clone();
        let achiev_card = achiev_card.clone();
        let btn_play = btn_play.clone();
        let btn_stop = btn_stop.clone();
        let btn_install_steam = btn_install_steam.clone();
        let btn_fav = btn_fav.clone();
        let btn_verify = btn_verify.clone();
        let btn_folder = btn_folder.clone();
        let dd_mode = dd_mode.clone();
        let dd_proton = dd_proton.clone();
        let chk_low_latency = chk_low_latency.clone();
        let chk_mangohud = chk_mangohud.clone();
        let chk_wayland = chk_wayland.clone();
        let chk_gamescope = chk_gamescope.clone();
        let chk_gamemode = chk_gamemode.clone();
        let entry_env = entry_env.clone();
        let entry_args = entry_args.clone();
        let hero_status_lbl = hero_status_lbl.clone();

        Rc::new(move || {
            let Some(app_id) = *sel_r.borrow() else { return };
            let env = env_r.borrow();
            let Some(game) = env.games.iter().find(|g| g.app_id == app_id).cloned() else {
                return;
            };
            let cfg = cfg_r.borrow();
            let gcfg = cfg.game_cfg(app_id);
            let app_vis = cfg.appearance.clone();
            let custom_hero = cfg.custom_hero_for(app_id);
            drop(cfg);
            let eff_mode = game.effective_mode(&gcfg);

            hero_title.set_text(&game.name);
            hero_appid_badge.set_text(&format!("AppID {}", game.app_id));
            badge_mode.set_text(format_mode_badge(eff_mode));

            let plat_txt = match game.platform {
                DetectedPlatform::LinuxNative => "Nativo Linux ELF",
                DetectedPlatform::WindowsProton => "Windows (Proton)",
                DetectedPlatform::Unknown => "Steam Cloud / Não instalado",
            };
            let ac_suffix = if let Some(a) = game.anti_cheat.as_deref() {
                format!(" · {a}")
            } else if game.has_steam_drm {
                " · SteamStub DRM".into()
            } else if game.has_steam_api {
                " · Steamworks IPC".into()
            } else {
                String::new()
            };
            badge_plat.set_text(&format!("{plat_txt}{ac_suffix}"));
            badge_size.set_text(&if game.installed {
                format!("Disco: {}", library::format_bytes(game.size_on_disk))
            } else {
                "Não instalado".to_string()
            });
            badge_playtime.set_text(&format!(
                "Tempo: {}",
                library::format_playtime(game.playtime_minutes)
            ));

            // ProtonDB visibility & fetch
            badge_protondb.set_visible(app_vis.show_protondb);
            if app_vis.show_protondb {
                if let Some(pdb) = pdb_r.borrow().get(&app_id) {
                    badge_protondb.set_text(&pdb.display_label());
                } else {
                    badge_protondb.set_text("ProtonDB: buscando...");
                    let http2 = Arc::clone(&http_c);
                    let tx2 = tx_c.clone();
                    rt_c.spawn(async move {
                        let sum = store_api::fetch_protondb_tier(&http2, app_id).await;
                        let _ = tx2.send(UiMsg::ProtonDbLoaded(app_id, sum));
                    });
                }
            }

            // Live Players visibility & fetch
            badge_live_players.set_visible(app_vis.show_live_players);
            if app_vis.show_live_players {
                if let Some(cached_pl) = lp_r.borrow().get(&app_id).copied() {
                    if let Some(n) = cached_pl {
                        badge_live_players.set_text(&format!(
                            "󰀎 {} jogando agora",
                            store_api::format_count_pt(n as u64)
                        ));
                    } else {
                        badge_live_players.set_visible(false);
                    }
                } else {
                    badge_live_players.set_text("󰀎 ...");
                    let http2 = Arc::clone(&http_c);
                    let tx2 = tx_c.clone();
                    rt_c.spawn(async move {
                        let pl = store_api::fetch_current_players(&http2, app_id).await;
                        let _ = tx2.send(UiMsg::LivePlayersLoaded(app_id, pl));
                    });
                }
            }

            // News panel visibility & fetch
            news_card.set_visible(app_vis.show_news_panel);
            if app_vis.show_news_panel {
                if let Some(items) = nw_r.borrow().get(&app_id) {
                    ren_news(items);
                } else {
                    ren_news(&[]);
                    let http2 = Arc::clone(&http_c);
                    let tx2 = tx_c.clone();
                    rt_c.spawn(async move {
                        if let Ok(items) = store_api::fetch_app_news(&http2, app_id, 4).await {
                            let _ = tx2.send(UiMsg::AppNewsLoaded(app_id, items));
                        }
                    });
                }
            }

            // Achievements panel visibility & fetch
            achiev_card.set_visible(app_vis.show_achievements_panel);
            if app_vis.show_achievements_panel {
                if let Some(items) = ac_r.borrow().get(&app_id) {
                    ren_ach(items);
                } else {
                    ren_ach(&[]);
                    let http2 = Arc::clone(&http_c);
                    let tx2 = tx_c.clone();
                    rt_c.spawn(async move {
                        if let Ok(items) = store_api::fetch_global_achievements(&http2, app_id).await
                        {
                            let _ = tx2.send(UiMsg::AchievementsLoaded(app_id, items));
                        }
                    });
                }
            }

            let is_running = run_r
                .borrow()
                .as_ref()
                .map(|rg| rg.app_id == app_id)
                .unwrap_or(false);
            let is_downloading = act_dl_r
                .borrow()
                .as_ref()
                .map(|d| d.app_id == app_id)
                .unwrap_or(false);
            let is_paused = pau_dl_r
                .borrow()
                .as_ref()
                .map(|p| p.app_id == app_id)
                .unwrap_or(false);
            if is_running {
                btn_play.set_label("▶  Em Execução");
                btn_play.set_sensitive(false);
                btn_stop.set_visible(true);
                btn_install_steam.set_visible(false);
            } else if is_downloading {
                btn_play.set_label("⬇  Baixando...");
                btn_play.set_sensitive(false);
                btn_stop.set_visible(false);
                btn_install_steam.set_visible(false);
            } else if is_paused {
                btn_play.set_label("▶  Retomar Download");
                btn_play.set_sensitive(true);
                btn_stop.set_visible(false);
                btn_install_steam.set_visible(false);
            } else if game.installed {
                btn_play.set_label("▶  Jogar");
                btn_play.set_sensitive(true);
                btn_stop.set_visible(false);
                btn_install_steam.set_visible(false);
            } else {
                btn_play.set_label("⬇  Instalar via CDN");
                btn_play.set_sensitive(true);
                btn_stop.set_visible(false);
                btn_install_steam.set_visible(true);
            }
            btn_fav.set_label(if gcfg.favorite {
                "★  Favoritado"
            } else {
                "☆  Favoritar"
            });
            btn_verify.set_sensitive(game.installed);
            btn_folder.set_sensitive(game.install_dir.is_some());

            dd_mode.set_selected(match gcfg.launch_mode {
                LaunchModePref::Auto => 0,
                LaunchModePref::ProtonDirect => 1,
                LaunchModePref::NativeLinux => 2,
                LaunchModePref::SteamSilentBridge => 3,
            });
            let p_idx = if gcfg.proton_id.is_empty() {
                0
            } else {
                env.protons
                    .iter()
                    .position(|p| p.id == gcfg.proton_id)
                    .map(|i| i as u32 + 1)
                    .unwrap_or(0)
            };
            dd_proton.set_selected(p_idx);
            chk_low_latency.set_active(gcfg.low_latency);
            chk_mangohud.set_active(gcfg.mangohud);
            chk_wayland.set_active(gcfg.proton_wayland);
            chk_gamescope.set_active(gcfg.gamescope);
            chk_gamemode.set_active(gcfg.gamemode);
            entry_env.set_text(&gcfg.custom_env);
            entry_args.set_text(&gcfg.custom_args);

            let exe_info = game
                .detected_exe
                .as_ref()
                .map(|p| format!("Binário detectado: {}", p.display()))
                .unwrap_or_else(|| "Instalação remota ou sem executável local".to_string());
            hero_status_lbl.set_text(&format!(
                "{exe_info}  •  Steam Cloud local: {} arquivo(s)",
                game.local_cloud_files
            ));

            ref_gcols();

            // Hero banner art (custom user artwork takes priority over Steam CDN!)
            if let Some(custom_p) = custom_hero {
                if let Some(tex) = load_texture_scaled(&custom_p, 960, 280) {
                    hero_banner.set_paintable(Some(&tex));
                    return;
                }
            }
            let cached = cm::ensure_cache_dir("art").join(format!("{app_id}_hero.jpg"));
            if cached.is_file() {
                if let Some(tex) = load_texture_scaled(&cached, 920, 260) {
                    hero_banner.set_paintable(Some(&tex));
                }
            } else {
                hero_banner.set_paintable(gdk::Paintable::NONE);
                req_art(app_id, ArtKind::Hero);
            }
        })
    };

    let rebuild_library_views: Rc<dyn Fn()> = {
        let env_r = Rc::clone(&env_state);
        let cfg_r = Rc::clone(&cfg_state);
        let filter_r = Rc::clone(&active_filter);
        let col_r = Rc::clone(&active_collection);
        let sel_r = Rc::clone(&selected_app_state);
        let cov_pics = Rc::clone(&cover_pictures);
        let glim_r = Rc::clone(&grid_limit);
        let search_e = lib_search.clone();
        let sc_search_e = showcase_search.clone();
        let glist = game_list.clone();
        let pflow = poster_flow.clone();
        let b_gmore = btn_grid_more.clone();
        let f_all_b = f_all.clone();
        let f_inst_b = f_installed.clone();
        let sc_all_b = sc_btn_all.clone();
        let sc_inst_b = sc_btn_inst.clone();
        let sum_lbl = lib_summary_lbl.clone();
        let req_art = Rc::clone(&request_art_async);
        let ref_det = Rc::clone(&refresh_detail);
        let sub_st = lib_sub_stack.clone();
        let btn_vd = btn_view_detail.clone();
        let btn_vg = btn_view_grid.clone();
        let vm_r = Rc::clone(&lib_view_mode);

        Rc::new(move || {
            let q1 = search_e.text().to_string();
            let q2 = sc_search_e.text().to_string();
            let query = if !q1.trim().is_empty() {
                q1.trim().to_ascii_lowercase()
            } else {
                q2.trim().to_ascii_lowercase()
            };
            let filt = filter_r.borrow().clone();
            let active_col = col_r.borrow().clone();
            let env = env_r.borrow();
            let cfg = cfg_r.borrow();

            let col_ids: Option<Vec<u32>> = active_col
                .as_ref()
                .and_then(|c| cfg.collections.get(c).cloned());

            let filtered: Vec<GameEntry> = env
                .games
                .iter()
                .filter(|g| {
                    if g.is_runtime_tool && query.is_empty() {
                        return false;
                    }
                    if let Some(ref ids) = col_ids {
                        if !ids.contains(&g.app_id) {
                            return false;
                        }
                    }
                    if !query.is_empty()
                        && !g.name.to_ascii_lowercase().contains(&query)
                        && !g.app_id.to_string().contains(&query)
                    {
                        return false;
                    }
                    match filt.as_str() {
                        "installed" => g.installed,
                        "favorites" => cfg.game_cfg(g.app_id).favorite,
                        "proton" => g.platform == DetectedPlatform::WindowsProton,
                        "linux" => g.platform == DetectedPlatform::LinuxNative,
                        _ => true,
                    }
                })
                .cloned()
                .collect();

            let total_games = env.games.iter().filter(|g| !g.is_runtime_tool).count();
            let inst_cnt = env
                .games
                .iter()
                .filter(|g| g.installed && !g.is_runtime_tool)
                .count();
            let tot_bytes: u64 = env
                .games
                .iter()
                .filter(|g| g.installed)
                .map(|g| g.size_on_disk)
                .sum();
            f_all_b.set_label(&format!("Todos ({total_games})"));
            f_inst_b.set_label(&format!("Instalados ({inst_cnt})"));
            sc_all_b.set_label(&format!("Todos ({total_games})"));
            sc_inst_b.set_label(&format!("Instalados ({inst_cnt})"));
            sum_lbl.set_text(&format!(
                "{} exibidos · {} instalados · {}",
                filtered.len(),
                inst_cnt,
                library::format_bytes(tot_bytes)
            ));

            while let Some(c) = glist.first_child() {
                glist.remove(&c);
            }
            while let Some(c) = pflow.first_child() {
                pflow.remove(&c);
            }
            cov_pics.borrow_mut().clear();

            let in_grid = *vm_r.borrow() == "grid";
            let g_limit = *glim_r.borrow();

            let base_scale = cfg.appearance.card_scale.clamp(85, 140) as i32;
            let layout_mult = match cfg.appearance.layout {
                SteamLayoutMode::Showcase => 122,
                SteamLayoutMode::Compact => 88,
                SteamLayoutMode::Shelf => 108,
                SteamLayoutMode::Classic => 100,
            };
            let cover_w = (146 * base_scale * layout_mult) / 10000;
            let cover_h = (206 * base_scale * layout_mult) / 10000;

            let is_compact = cfg.appearance.layout == SteamLayoutMode::Compact;
            let cur_sel = *sel_r.borrow();
            for (idx, g) in filtered.iter().enumerate() {
                let gcfg = cfg.game_cfg(g.app_id);
                let row_box = GtkBox::new(
                    if is_compact {
                        Orientation::Horizontal
                    } else {
                        Orientation::Vertical
                    },
                    if is_compact { 6 } else { 2 },
                );
                row_box.add_css_class("steam-list-row");
                let prefix = if gcfg.favorite {
                    "★ "
                } else if g.installed {
                    "● "
                } else {
                    "○ "
                };
                let sub_txt = if g.installed {
                    format!(
                        "{} · {}",
                        library::format_bytes(g.size_on_disk),
                        match g.platform {
                            DetectedPlatform::LinuxNative => "Linux",
                            DetectedPlatform::WindowsProton => "Proton",
                            DetectedPlatform::Unknown => "Steam",
                        }
                    )
                } else if g.playtime_minutes > 0 {
                    format!("Na conta · {}", library::format_playtime(g.playtime_minutes))
                } else {
                    "Na conta · Instalar".to_string()
                };

                if is_compact {
                    // Single-line high-density hacker row: 2x more games visible at once!
                    let title = Label::new(Some(&format!("{prefix}{}", g.name)));
                    title.set_halign(Align::Start);
                    title.set_hexpand(true);
                    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let tag_txt = if g.installed {
                        library::format_bytes(g.size_on_disk)
                    } else {
                        "CDN".to_string()
                    };
                    let tag = Label::new(Some(&tag_txt));
                    tag.add_css_class("steam-muted");
                    row_box.append(&title);
                    row_box.append(&tag);
                } else {
                    let top = GtkBox::new(Orientation::Horizontal, 6);
                    let title = Label::new(Some(&format!("{prefix}{}", g.name)));
                    title.set_halign(Align::Start);
                    title.set_hexpand(true);
                    title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    top.append(&title);
                    row_box.append(&top);

                    let sub = Label::new(Some(&sub_txt));
                    sub.add_css_class("steam-muted");
                    sub.set_halign(Align::Start);
                    row_box.append(&sub);
                }

                let lrow = ListBoxRow::new();
                lrow.set_widget_name(&g.app_id.to_string());
                lrow.set_child(Some(&row_box));
                glist.append(&lrow);
                if cur_sel == Some(g.app_id) {
                    glist.select_row(Some(&lrow));
                }

                // Populate Poster Grid lazily only when in grid mode and within current page cap!
                if in_grid && idx < g_limit {
                    let pbtn = Button::new();
                    pbtn.add_css_class("steam-poster-btn");
                    let pcol = GtkBox::new(Orientation::Vertical, 6);
                    let pic_wrap = GtkBox::new(Orientation::Vertical, 0);
                    pic_wrap.add_css_class("steam-hero-banner-wrap");
                    pic_wrap.set_overflow(gtk4::Overflow::Hidden);
                    let pic = Picture::new();
                    pic.set_size_request(cover_w, cover_h);
                    pic.set_can_shrink(true);
                    pic.set_content_fit(gtk4::ContentFit::Cover);
                    let art_path = cfg.custom_cover_for(g.app_id).unwrap_or_else(|| {
                        cm::ensure_cache_dir("art").join(format!("{}_cover.jpg", g.app_id))
                    });
                    if art_path.is_file() {
                        if let Some(tex) = load_texture_scaled(&art_path, 280, 400) {
                            pic.set_paintable(Some(&tex));
                        }
                    } else {
                        cov_pics.borrow_mut().insert(g.app_id, pic.clone());
                        req_art(g.app_id, ArtKind::Cover);
                    }
                    pic_wrap.append(&pic);
                    let pt = Label::new(Some(&g.name));
                    pt.add_css_class("steam-card-title");
                    pt.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    pt.set_halign(Align::Start);
                    let ps = Label::new(Some(&sub_txt));
                    ps.add_css_class("steam-muted");
                    ps.set_halign(Align::Start);
                    pcol.append(&pic_wrap);
                    pcol.append(&pt);
                    pcol.append(&ps);
                    pbtn.set_child(Some(&pcol));

                    let aid = g.app_id;
                    let sel_c = Rc::clone(&sel_r);
                    let ref_d = Rc::clone(&ref_det);
                    let st_c = sub_st.clone();
                    let vd_c = btn_vd.clone();
                    let vg_c = btn_vg.clone();
                    let vm_c = Rc::clone(&vm_r);
                    pbtn.connect_clicked(move |_| {
                        *sel_c.borrow_mut() = Some(aid);
                        *vm_c.borrow_mut() = "detail".to_string();
                        st_c.set_visible_child_name("detail");
                        vd_c.add_css_class("active");
                        vg_c.remove_css_class("active");
                        ref_d();
                    });
                    pflow.insert(&pbtn, -1);
                }
            }

            if in_grid && filtered.len() > g_limit {
                b_gmore.set_label(&format!(
                    "⬇  Mostrar mais jogos na grade ({g_limit} de {} exibidos)",
                    filtered.len()
                ));
                b_gmore.set_visible(true);
            } else {
                b_gmore.set_visible(false);
            }
        })
    };

    let rebuild_collection_filter_bar: Rc<dyn Fn()> = {
        let cf_box = col_filter_box.clone();
        let cfg_r = Rc::clone(&cfg_state);
        let act_col = Rc::clone(&active_collection);
        let reb = Rc::clone(&rebuild_library_views);
        Rc::new(move || {
            while let Some(c) = cf_box.first_child() {
                cf_box.remove(&c);
            }
            let names: Vec<String> = cfg_r.borrow().collections.keys().cloned().collect();
            if names.is_empty() {
                return;
            }
            let cur = act_col.borrow().clone();
            let mut btns: Vec<(Option<String>, Button)> = Vec::new();
            let b_all = Button::with_label("Todas");
            b_all.add_css_class("steam-chip");
            if cur.is_none() {
                b_all.add_css_class("active");
            }
            cf_box.append(&b_all);
            btns.push((None, b_all));

            for nm in names {
                let b = Button::with_label(&format!("󰉋 {nm}"));
                b.add_css_class("steam-chip");
                if cur.as_deref() == Some(nm.as_str()) {
                    b.add_css_class("active");
                }
                cf_box.append(&b);
                btns.push((Some(nm), b));
            }
            let btns_rc = Rc::new(btns);
            for (opt, b) in btns_rc.iter() {
                let target = opt.clone();
                let all_b = Rc::clone(&btns_rc);
                let ac_r = Rc::clone(&act_col);
                let rb = Rc::clone(&reb);
                b.connect_clicked(move |_| {
                    for (o2, b2) in all_b.iter() {
                        if *o2 == target {
                            b2.add_css_class("active");
                        } else {
                            b2.remove_css_class("active");
                        }
                    }
                    *ac_r.borrow_mut() = target.clone();
                    rb();
                });
            }
        })
    };

    // ------------------------------------------------------------------ TAB 2: FULL NATIVE STORE (PHASE 1)
    let toast_fn: Rc<dyn Fn(String)> = {
        let lbl = lib_toast_lbl.clone();
        Rc::new(move |msg: String| {
            lbl.set_text(&msg);
        })
    };

    let jump_to_library: Rc<dyn Fn(u32, bool)> = {
        let sel_r = Rc::clone(&selected_app_state);
        let sw = Rc::clone(&switch_nav_tab);
        let ref_d = Rc::clone(&refresh_detail);
        let sub_st = lib_sub_stack.clone();
        let vd = btn_view_detail.clone();
        let vg = btn_view_grid.clone();
        let vm = Rc::clone(&lib_view_mode);
        Rc::new(move |app_id: u32, _installed: bool| {
            *sel_r.borrow_mut() = Some(app_id);
            *vm.borrow_mut() = "detail".to_string();
            sub_st.set_visible_child_name("detail");
            vd.add_css_class("active");
            vg.remove_css_class("active");
            sw("library");
            ref_d();
        })
    };

    let store_handle = ui_store::build_store_tab(
        &win,
        Arc::clone(&rt),
        Arc::clone(&http),
        Rc::clone(&cfg_state),
        Rc::clone(&env_state),
        jump_to_library,
        Rc::clone(&toast_fn),
    );
    stack.add_named(&store_handle.widget, Some("store"));

    // ------------------------------------------------------------------ LIVE APPEARANCE APPLICATOR (PHASE 3)
    let apply_appearance: Rc<dyn Fn()> = {
        let cfg_r = Rc::clone(&cfg_state);
        let prov = css_provider.clone();
        let sidebar = lib_sidebar.clone();
        let sc_bar = showcase_bar.clone();
        let hb_wrap = hero_banner_wrap.clone();
        let hb_pic = hero_banner.clone();
        let p_flow = poster_flow.clone();
        let sub_st = lib_sub_stack.clone();
        let vd = btn_view_detail.clone();
        let vg = btn_view_grid.clone();
        let vm = Rc::clone(&lib_view_mode);
        let reb = Rc::clone(&rebuild_library_views);
        let ref_d = Rc::clone(&refresh_detail);
        let store_ref = Rc::clone(&store_handle.refresh_appearance);
        Rc::new(move || {
            let app = cfg_r.borrow().appearance.clone();
            prov.load_from_string(&crate::style::build_css_with_appearance(&app));
            match app.layout {
                SteamLayoutMode::Classic => {
                    sidebar.set_visible(true);
                    sidebar.set_width_request(300);
                    sc_bar.set_visible(false);
                    hb_wrap.set_size_request(-1, 224);
                    hb_pic.set_size_request(-1, 224);
                    p_flow.set_min_children_per_line(3);
                    p_flow.set_max_children_per_line(6);
                    *vm.borrow_mut() = "detail".to_string();
                    sub_st.set_visible_child_name("detail");
                    vd.add_css_class("active");
                    vg.remove_css_class("active");
                }
                SteamLayoutMode::Compact => {
                    sidebar.set_visible(true);
                    sidebar.set_width_request(264);
                    sc_bar.set_visible(false);
                    // Slim 108px Hero strip so Compatibility + News + Achievements fit immediately!
                    hb_wrap.set_size_request(-1, 108);
                    hb_pic.set_size_request(-1, 108);
                    p_flow.set_min_children_per_line(4);
                    p_flow.set_max_children_per_line(8);
                    *vm.borrow_mut() = "detail".to_string();
                    sub_st.set_visible_child_name("detail");
                    vd.add_css_class("active");
                    vg.remove_css_class("active");
                }
                SteamLayoutMode::Showcase => {
                    sidebar.set_visible(false);
                    sc_bar.set_visible(true);
                    hb_wrap.set_size_request(-1, 260);
                    hb_pic.set_size_request(-1, 260);
                    p_flow.set_min_children_per_line(3);
                    p_flow.set_max_children_per_line(4);
                    *vm.borrow_mut() = "grid".to_string();
                    sub_st.set_visible_child_name("grid");
                    vg.add_css_class("active");
                    vd.remove_css_class("active");
                }
                SteamLayoutMode::Shelf => {
                    sidebar.set_visible(false);
                    sc_bar.set_visible(true);
                    hb_wrap.set_size_request(-1, 224);
                    hb_pic.set_size_request(-1, 224);
                    p_flow.set_min_children_per_line(5);
                    p_flow.set_max_children_per_line(8);
                    *vm.borrow_mut() = "grid".to_string();
                    sub_st.set_visible_child_name("grid");
                    vg.add_css_class("active");
                    vd.remove_css_class("active");
                }
            }
            reb();
            ref_d();
            store_ref();
        })
    };

    // ------------------------------------------------------------------ TAB 6: PERSONALIZAR (PHASE 3)
    let on_cols_changed: Rc<dyn Fn()> = {
        let rb_bar = Rc::clone(&rebuild_collection_filter_bar);
        let ref_g = Rc::clone(&refresh_game_collection_chips);
        let reb = Rc::clone(&rebuild_library_views);
        let cs = Rc::clone(&custom_refresh_slot);
        Rc::new(move || {
            rb_bar();
            ref_g();
            reb();
            if let Some(ref f) = *cs.borrow() {
                f();
            }
        })
    };

    let custom_handle = ui_customize::build_customize_tab(
        Rc::clone(&cfg_state),
        Rc::clone(&apply_appearance),
        Rc::clone(&on_cols_changed),
        Rc::clone(&toast_fn),
    );
    *custom_refresh_slot.borrow_mut() = Some(Rc::clone(&custom_handle.refresh_collections_ui));
    stack.add_named(&custom_handle.widget, Some("customize"));

    root.append(&stack);
    win.set_child(Some(&root));

    // Initial render & layout sync
    rebuild_collection_filter_bar();
    apply_appearance();

    match start_page {
        StartPage::Library => {}
        StartPage::Store => {
            switch_nav_tab("store");
            (store_handle.ensure_loaded)();
        }
        StartPage::StoreApp(aid) => {
            switch_nav_tab("store");
            (store_handle.open_app_page)(aid, format!("AppID {aid}"));
        }
        StartPage::Customize => {
            switch_nav_tab("customize");
        }
    }

    // ------------------------------------------------------------------ EVENT WIRING
    // Top navigation switching
    {
        let ensure_store = Rc::clone(&store_handle.ensure_loaded);
        for (btn, target) in all_nav_pairs.iter() {
            let sw = Rc::clone(&switch_nav_tab);
            let t_name = (*target).to_string();
            let es = Rc::clone(&ensure_store);
            btn.connect_clicked(move |_| {
                sw(&t_name);
                if t_name == "store" {
                    es();
                }
            });
        }
    }

    // "Ver na Loja" button from Library jumps right into that game's full Store Page!
    {
        let sel_r = Rc::clone(&selected_app_state);
        let env_r = Rc::clone(&env_state);
        let sw = Rc::clone(&switch_nav_tab);
        let open_pg = Rc::clone(&store_handle.open_app_page);
        btn_open_in_store.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            let name = env_r
                .borrow()
                .games
                .iter()
                .find(|g| g.app_id == aid)
                .map(|g| g.name.clone())
                .unwrap_or_else(|| format!("App {aid}"));
            sw("store");
            open_pg(aid, name);
        });
    }

    // Custom artwork picker (Hero / Cover / Reset) via native GTK4 FileDialog
    {
        let pick_art = |is_hero: bool| {
            let win_c = win.clone();
            let sel_r = Rc::clone(&selected_app_state);
            let cfg_r = Rc::clone(&cfg_state);
            let reb = Rc::clone(&rebuild_library_views);
            let ref_d = Rc::clone(&refresh_detail);
            let pop = art_pop.clone();
            let toast = lib_toast_lbl.clone();
            move |_: &Button| {
                pop.popdown();
                let Some(aid) = *sel_r.borrow() else { return };
                let filter = FileFilter::new();
                filter.set_name(Some("Imagens (PNG, JPG, WebP)"));
                filter.add_pixbuf_formats();
                let filters = gio::ListStore::new::<FileFilter>();
                filters.append(&filter);
                let dlg = FileDialog::builder()
                    .title(if is_hero {
                        "Escolher Banner Hero Customizado"
                    } else {
                        "Escolher Capa Vertical Customizada"
                    })
                    .filters(&filters)
                    .build();
                let cfg_c = Rc::clone(&cfg_r);
                let reb_c = Rc::clone(&reb);
                let ref_c = Rc::clone(&ref_d);
                let t_c = toast.clone();
                dlg.open(Some(&win_c), gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let saved = {
                                let mut cfg = cfg_c.borrow_mut();
                                let r = cfg.import_custom_art(aid, is_hero, &path);
                                if r.is_ok() {
                                    let _ = cfg.save();
                                }
                                r
                            };
                            match saved {
                                Ok(_) => {
                                    t_c.set_text("✓ Arte customizada aplicada ao jogo!");
                                    reb_c();
                                    ref_c();
                                }
                                Err(e) => t_c.set_text(&e),
                            }
                        }
                    }
                });
            }
        };
        btn_art_hero.connect_clicked(pick_art(true));
        btn_art_cover.connect_clicked(pick_art(false));

        let sel_r = Rc::clone(&selected_app_state);
        let cfg_r = Rc::clone(&cfg_state);
        let reb = Rc::clone(&rebuild_library_views);
        let ref_d = Rc::clone(&refresh_detail);
        let pop = art_pop.clone();
        let toast = lib_toast_lbl.clone();
        btn_art_reset.connect_clicked(move |_| {
            pop.popdown();
            let Some(aid) = *sel_r.borrow() else { return };
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.custom_art.remove(&aid);
                let _ = cfg.save();
            }
            reb();
            ref_d();
            toast.set_text("✓ Arte restaurada para o padrão oficial Steam.");
        });
    }

    // Quick-create collection right from the Game Detail card
    {
        let add_quick = {
            let qe = quick_col_entry.clone();
            let sel_r = Rc::clone(&selected_app_state);
            let cfg_r = Rc::clone(&cfg_state);
            let on_chg = Rc::clone(&on_cols_changed);
            let toast = lib_toast_lbl.clone();
            Rc::new(move || {
                let name = qe.text().trim().to_string();
                if name.is_empty() {
                    return;
                }
                qe.set_text("");
                {
                    let mut cfg = cfg_r.borrow_mut();
                    if let Some(aid) = *sel_r.borrow() {
                        let list = cfg.collections.entry(name.clone()).or_default();
                        if !list.contains(&aid) {
                            list.push(aid);
                        }
                    } else {
                        cfg.collections.entry(name.clone()).or_default();
                    }
                    let _ = cfg.save();
                }
                on_chg();
                toast.set_text(&format!("✓ Jogo adicionado à coleção '{name}'."));
            })
        };
        let a1 = Rc::clone(&add_quick);
        btn_quick_col.connect_clicked(move |_| a1());
        let a2 = Rc::clone(&add_quick);
        quick_col_entry.connect_activate(move |_| a2());
    }

    // Library sidebar + showcase top bar filters & search
    {
        let filter_btns = [
            (f_installed.clone(), "installed"),
            (f_all.clone(), "all"),
            (f_fav.clone(), "favorites"),
            (f_proton.clone(), "proton"),
            (f_linux.clone(), "linux"),
        ];
        for (b, key) in &filter_btns {
            let all_f: Vec<Button> = filter_btns.iter().map(|(x, _)| x.clone()).collect();
            let my_b = b.clone();
            let k = (*key).to_string();
            let f_st = Rc::clone(&active_filter);
            let reb = Rc::clone(&rebuild_library_views);
            b.connect_clicked(move |_| {
                *f_st.borrow_mut() = k.clone();
                for x in &all_f {
                    x.remove_css_class("active");
                }
                my_b.add_css_class("active");
                reb();
            });
        }
        let sc_btns = [
            (sc_btn_inst.clone(), "installed"),
            (sc_btn_all.clone(), "all"),
            (sc_btn_fav.clone(), "favorites"),
        ];
        for (b, key) in &sc_btns {
            let all_f: Vec<Button> = sc_btns.iter().map(|(x, _)| x.clone()).collect();
            let my_b = b.clone();
            let k = (*key).to_string();
            let f_st = Rc::clone(&active_filter);
            let reb = Rc::clone(&rebuild_library_views);
            b.connect_clicked(move |_| {
                *f_st.borrow_mut() = k.clone();
                for x in &all_f {
                    x.remove_css_class("active");
                }
                my_b.add_css_class("active");
                reb();
            });
        }
        let reb1 = Rc::clone(&rebuild_library_views);
        lib_search.connect_changed(move |_| reb1());
        let reb2 = Rc::clone(&rebuild_library_views);
        showcase_search.connect_changed(move |_| reb2());

        let st_c = lib_sub_stack.clone();
        let vd = btn_view_detail.clone();
        let vg = btn_view_grid.clone();
        let vm = Rc::clone(&lib_view_mode);
        btn_view_detail.connect_clicked(move |_| {
            *vm.borrow_mut() = "detail".to_string();
            st_c.set_visible_child_name("detail");
            vd.add_css_class("active");
            vg.remove_css_class("active");
        });
        let st_c2 = lib_sub_stack.clone();
        let vd2 = btn_view_detail.clone();
        let vg2 = btn_view_grid.clone();
        let vm2 = Rc::clone(&lib_view_mode);
        let reb_g = Rc::clone(&rebuild_library_views);
        btn_view_grid.connect_clicked(move |_| {
            *vm2.borrow_mut() = "grid".to_string();
            st_c2.set_visible_child_name("grid");
            vg2.add_css_class("active");
            vd2.remove_css_class("active");
            reb_g();
        });

        let glim_m = Rc::clone(&grid_limit);
        let reb_m = Rc::clone(&rebuild_library_views);
        btn_grid_more.connect_clicked(move |_| {
            *glim_m.borrow_mut() += 60;
            reb_m();
        });

        // One-click Install via Steam protocol for uninstalled owned games
        let sel_is = Rc::clone(&selected_app_state);
        let toast_is = lib_toast_lbl.clone();
        btn_install_steam.connect_clicked(move |_| {
            if let Some(aid) = *sel_is.borrow() {
                let _ = std::process::Command::new("xdg-open")
                    .arg(format!("steam://install/{aid}"))
                    .spawn();
                toast_is.set_text(&format!("Solicitando instalação do AppID {aid} via ponte Steam..."));
            }
        });
    }

    // Sidebar row select
    {
        let sel_r = Rc::clone(&selected_app_state);
        let ref_d = Rc::clone(&refresh_detail);
        let sub_st = lib_sub_stack.clone();
        let vd = btn_view_detail.clone();
        let vg = btn_view_grid.clone();
        let vm = Rc::clone(&lib_view_mode);
        let sb_vis = lib_sidebar.clone();
        game_list.connect_row_selected(move |_, row| {
            if let Some(r) = row {
                if let Ok(aid) = r.widget_name().parse::<u32>() {
                    *sel_r.borrow_mut() = Some(aid);
                    if sb_vis.is_visible() {
                        *vm.borrow_mut() = "detail".to_string();
                        sub_st.set_visible_child_name("detail");
                        vd.add_css_class("active");
                        vg.remove_css_class("active");
                    }
                    ref_d();
                }
            }
        });
    }

    // Rescan local libraries
    {
        let cfg_r = Rc::clone(&cfg_state);
        let env_r = Rc::clone(&env_state);
        let reb = Rc::clone(&rebuild_library_views);
        let ref_d = Rc::clone(&refresh_detail);
        let rd = Rc::clone(&render_drives);
        let toast = lib_toast_lbl.clone();
        lib_refresh_btn.connect_clicked(move |_| {
            *env_r.borrow_mut() = library::scan_local_environment(&cfg_r.borrow());
            reb();
            ref_d();
            rd();
            toast.set_text("Bibliotecas multi-disco e Protons reescaneados.");
        });
    }

    // Favorite toggle & Save Per-Game Launch Options
    {
        let sel_r = Rc::clone(&selected_app_state);
        let cfg_r = Rc::clone(&cfg_state);
        let reb = Rc::clone(&rebuild_library_views);
        let ref_d = Rc::clone(&refresh_detail);
        btn_fav.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            {
                let mut cfg = cfg_r.borrow_mut();
                let mut g = cfg.game_cfg(aid);
                g.favorite = !g.favorite;
                cfg.games.insert(aid, g);
                let _ = cfg.save();
            }
            reb();
            ref_d();
        });
    }
    {
        let sel_r = Rc::clone(&selected_app_state);
        let cfg_r = Rc::clone(&cfg_state);
        let env_r = Rc::clone(&env_state);
        let dd_m = dd_mode.clone();
        let dd_p = dd_proton.clone();
        let c_ll = chk_low_latency.clone();
        let c_mh = chk_mangohud.clone();
        let c_wl = chk_wayland.clone();
        let c_gs = chk_gamescope.clone();
        let c_gm = chk_gamemode.clone();
        let e_env = entry_env.clone();
        let e_args = entry_args.clone();
        let ref_d = Rc::clone(&refresh_detail);
        let toast = lib_toast_lbl.clone();
        btn_save_cfg.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            let mode = match dd_m.selected() {
                1 => LaunchModePref::ProtonDirect,
                2 => LaunchModePref::NativeLinux,
                3 => LaunchModePref::SteamSilentBridge,
                _ => LaunchModePref::Auto,
            };
            let p_idx = dd_p.selected();
            let proton_id = if p_idx == 0 {
                String::new()
            } else {
                env_r
                    .borrow()
                    .protons
                    .get((p_idx - 1) as usize)
                    .map(|p| p.id.clone())
                    .unwrap_or_default()
            };
            {
                let mut cfg = cfg_r.borrow_mut();
                let mut g = cfg.game_cfg(aid);
                g.launch_mode = mode;
                g.proton_id = proton_id;
                g.low_latency = c_ll.is_active();
                g.mangohud = c_mh.is_active();
                g.proton_wayland = c_wl.is_active();
                g.gamescope = c_gs.is_active();
                g.gamemode = c_gm.is_active();
                g.custom_env = e_env.text().to_string();
                g.custom_args = e_args.text().to_string();
                cfg.games.insert(aid, g);
                match cfg.save() {
                    Ok(()) => toast.set_text("✓ Opções salvas em ~/.config/soberano/steam-games.toml"),
                    Err(e) => toast.set_text(&format!("Erro salvando opções: {e}")),
                }
            }
            ref_d();
        });
    }

    // Shared CDN download / resume launcher (supports switching destination disk cleanly when paused)
    let start_cdn_download: Rc<dyn Fn(u32, String, Option<PathBuf>)> = {
        let env_r = Rc::clone(&env_state);
        let cm_r = Rc::clone(&cm_client_state);
        let gen_r = Rc::clone(&download_gen_seq);
        let act_dl = Rc::clone(&active_download);
        let pau_dl = Rc::clone(&paused_download);
        let last_disc = Rc::clone(&last_discarded_dl);
        let disc_busy = Rc::clone(&discard_in_flight);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        let ref_d = Rc::clone(&refresh_detail);
        let upd_notice = Rc::clone(&update_drive_notice);
        let toast = lib_toast_lbl.clone();
        let sw = Rc::clone(&switch_nav_tab);
        let btn_dlp = btn_dl_pause.clone();
        let btn_dlr = btn_dl_retry.clone();
        let btn_dlc = btn_dl_cancel.clone();
        let dd_drv = dd_dl_drive.clone();
        let dl_st = dl_status.clone();
        Rc::new(move |aid: u32, gname: String, explicit_drive: Option<PathBuf>| {
            if *disc_busy.borrow() {
                toast.set_text("Aguarde a limpeza do staging anterior terminar...");
                sw("downloads");
                return;
            }
            if let Some(cur) = act_dl.borrow().as_ref() {
                toast.set_text(&format!(
                    "Já existe um download em andamento ({}) em {}. Pause ou cancele na aba Downloads.",
                    cur.game_name,
                    cur.drive.display()
                ));
                sw("downloads");
                return;
            }
            let Some(cm_arc) = cm_r.borrow().clone() else {
                toast.set_text(
                    "Conecte sua conta Steam na aba 'Conta & Ponte' para baixar via CDN.",
                );
                sw("account");
                return;
            };
            let env = env_r.borrow().clone();
            let sel_drv_idx = dd_drv.selected() as usize;
            let selected_lib = explicit_drive
                .or_else(|| env.libraries.get(sel_drv_idx).map(|l| l.root.clone()))
                .or_else(|| {
                    env.libraries
                        .iter()
                        .max_by_key(|l| l.free_bytes)
                        .map(|l| l.root.clone())
                })
                .or_else(|| env.steam_root.clone())
                .unwrap_or_else(|| {
                    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                        .join(".local/share/Steam")
                });

            // Capture any previous paused handle so the worker waits for in-flight writes to drain
            // before discarding old staging or resuming on disk.
            let paused_prev = pau_dl.borrow_mut().take();
            let mut old_drain: Option<(Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>, Option<PathBuf>)> = None;
            if let Some(prev) = paused_prev {
                if prev.app_id == aid {
                    let switching = prev.drive != selected_lib;
                    if switching {
                        // Also flip the draining task's StagingDirGuard so it deletes if still exiting
                        prev.prev_keep_staging.store(false, Ordering::Relaxed);
                        prev.prev_cancel.store(true, Ordering::Relaxed);
                    }
                    old_drain = Some((
                        prev.prev_cancel,
                        prev.prev_keep_staging,
                        prev.prev_done,
                        switching.then_some(prev.drive),
                    ));
                } else {
                    *pau_dl.borrow_mut() = Some(prev);
                }
            }
            *last_disc.borrow_mut() = None;

            let my_gen = {
                let mut g = gen_r.borrow_mut();
                *g = g.wrapping_add(1);
                *g
            };
            let cancel_flag = Arc::new(AtomicBool::new(false));
            let pause_flag = Arc::new(AtomicBool::new(false));
            let done_flag = Arc::new(AtomicBool::new(false));
            *act_dl.borrow_mut() = Some(ActiveDownloadState {
                gen: my_gen,
                app_id: aid,
                game_name: gname.clone(),
                drive: selected_lib.clone(),
                bytes_done: 0,
                bytes_total: 0,
                cancel: Arc::clone(&cancel_flag),
                keep_staging_on_pause: Arc::clone(&pause_flag),
                done: Arc::clone(&done_flag),
            });
            btn_dlp.set_label("⏸ Pausar");
            btn_dlp.set_sensitive(true);
            btn_dlp.set_visible(true);
            btn_dlr.set_visible(false);
            btn_dlc.set_label("Cancelar Download");
            btn_dlc.set_sensitive(true);
            dl_st.set_text(&format!(
                "{gname} — Preparando download em {}...",
                selected_lib.display()
            ));
            sw("downloads");
            upd_notice();
            ref_d();

            let http2 = Arc::clone(&http_c);
            let tx2 = tx_c.clone();
            let lib_root = selected_lib;
            rt_c.spawn(async move {
                let _done_guard = DoneFlagGuard(done_flag);
                let mut init_status = "Consultando PICS AppInfo, chaves AES-256 e CDN...".to_string();
                if let Some((_p_cancel, _p_keep, p_done, discard_old_drive)) = old_drain {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !p_done.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
                        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    }
                    if let Some(old_drv) = discard_old_drive {
                        let drv_c = old_drv.clone();
                        let res_disc = tokio::task::spawn_blocking(move || {
                            depot::discard_paused_staging(&drv_c, aid)
                        })
                        .await
                        .map_err(|e| format!("Falha aguardando limpeza do staging: {e}"))
                        .and_then(|r| r);
                        match res_disc {
                            Ok(freed) => {
                                init_status = format!(
                                    "Disco alterado de {} para {} ({} de staging anterior removido). Consultando CDN...",
                                    old_drv.display(),
                                    lib_root.display(),
                                    library::format_bytes(freed)
                                );
                            }
                            Err(err) => {
                                let _ = tx2.send(UiMsg::DownloadProgress(
                                    my_gen,
                                    DownloadProgress {
                                        app_id: aid,
                                        game_name: gname,
                                        depot_id: 0,
                                        bytes_done: 0,
                                        bytes_total: 0,
                                        speed_bps: 0.0,
                                        status: format!("Erro limpando staging anterior: {err}"),
                                        finished: true,
                                        error: Some(err),
                                    },
                                ));
                                return;
                            }
                        }
                    }
                }
                if cancel_flag.load(Ordering::Relaxed) {
                    let err = depot::cancel_reason(&pause_flag).to_string();
                    let _ = tx2.send(UiMsg::DownloadProgress(
                        my_gen,
                        DownloadProgress {
                            app_id: aid,
                            game_name: gname,
                            depot_id: 0,
                            bytes_done: 0,
                            bytes_total: 0,
                            speed_bps: 0.0,
                            status: err.clone(),
                            finished: true,
                            error: Some(err),
                        },
                    ));
                    return;
                }
                let _ = tx2.send(UiMsg::DownloadProgress(
                    my_gen,
                    DownloadProgress {
                        app_id: aid,
                        game_name: gname.clone(),
                        depot_id: 0,
                        bytes_done: 0,
                        bytes_total: 0,
                        speed_bps: 0.0,
                        status: init_status,
                        finished: false,
                        error: None,
                    },
                ));
                let res = async {
                    let meta = cm_arc.fetch_pics_app_meta(aid).await?;
                    let depots = if !meta.linux_depots.is_empty() {
                        meta.linux_depots
                    } else {
                        meta.windows_depots
                    };
                    if depots.is_empty() {
                        return Err(
                            "Nenhum depot público disponível via PICS para este AppID.".to_string(),
                        );
                    }
                    let hosts = cm_arc.fetch_cdn_hosts().await?;
                    let mut specs = Vec::new();
                    for (did, gid) in depots {
                        if cancel_flag.load(Ordering::Relaxed) {
                            return Err(depot::cancel_reason(&pause_flag).to_string());
                        }
                        let key = cm_arc.fetch_depot_key(aid, did).await?;
                        let code = cm_arc.fetch_manifest_code(aid, did, gid).await.unwrap_or(0);
                        specs.push(DepotDownloadSpec {
                            depot_id: did,
                            manifest_id: gid,
                            manifest_request_code: code,
                            depot_key: key,
                        });
                    }
                    let tx_p = tx2.clone();
                    depot::download_and_install_depots_ex(
                        &http2,
                        &hosts,
                        aid,
                        &meta.name,
                        &meta.install_dir,
                        meta.build_id,
                        cm_arc.steam_id(),
                        &lib_root,
                        &specs,
                        cancel_flag,
                        Arc::clone(&pause_flag),
                        move |p| {
                            let _ = tx_p.send(UiMsg::DownloadProgress(my_gen, p));
                        },
                    )
                    .await
                }
                .await;
                if let Err(err) = res {
                    let _ = tx2.send(UiMsg::DownloadProgress(
                        my_gen,
                        DownloadProgress {
                            app_id: aid,
                            game_name: gname,
                            depot_id: 0,
                            bytes_done: 0,
                            bytes_total: 0,
                            speed_bps: 0.0,
                            status: if pause_flag.load(Ordering::Relaxed) {
                                err.clone()
                            } else {
                                format!("Erro: {err}")
                            },
                            finished: true,
                            error: Some(err),
                        },
                    ));
                }
            });
        })
    };

    // Play / Install via CDN & Stop button
    {
        let sel_r = Rc::clone(&selected_app_state);
        let env_r = Rc::clone(&env_state);
        let cfg_r = Rc::clone(&cfg_state);
        let run_r = Rc::clone(&running_game);
        let cm_r = Rc::clone(&cm_client_state);
        let start_dl = Rc::clone(&start_cdn_download);
        let ref_d = Rc::clone(&refresh_detail);
        let toast = lib_toast_lbl.clone();
        btn_play.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            let env = env_r.borrow().clone();
            let Some(game) = env.games.iter().find(|g| g.app_id == aid).cloned() else {
                return;
            };
            let cfg = cfg_r.borrow().clone();
            let gcfg = cfg.game_cfg(aid);

            if game.installed {
                match runner::launch_game(
                    &game,
                    &env,
                    &gcfg,
                    &cfg.default_proton_id,
                    cfg.auto_shutdown_steam_bridge,
                ) {
                    Ok(rg) => {
                        let pid = rg.pid();
                        let mode_lbl = format_mode_badge(rg.mode);
                        let msg = if rg.mode == LaunchModePref::SteamSilentBridge {
                            if rg.started_steam_ourselves && rg.auto_shutdown_steam {
                                format!(
                                    "▶ {} via Ponte Steam Silenciosa (será encerrada automaticamente ao sair)",
                                    game.name
                                )
                            } else if !rg.started_steam_ourselves {
                                format!(
                                    "▶ {} via Steam já ativa (Steam será mantida aberta ao sair)",
                                    game.name
                                )
                            } else {
                                format!("▶ {} iniciado ({mode_lbl})", game.name)
                            }
                        } else {
                            format!("▶ {} iniciado (PID {pid} · {mode_lbl})", game.name)
                        };
                        if let Some(ref cm) = *cm_r.borrow() {
                            cm.announce_playing(Some(aid), Some(pid));
                        }
                        *run_r.borrow_mut() = Some(rg);
                        toast.set_text(&msg);
                        ref_d();
                    }
                    Err(e) => toast.set_text(&format!("Erro ao iniciar: {e}")),
                }
            } else {
                start_dl(aid, game.name, None);
            }
        });
    }

    // Stop running game
    {
        let run_r = Rc::clone(&running_game);
        let cm_r = Rc::clone(&cm_client_state);
        let ref_d = Rc::clone(&refresh_detail);
        let toast = lib_toast_lbl.clone();
        btn_stop.connect_clicked(move |_| {
            // Drop RefMut BEFORE calling ref_d() (which borrows `running_game` immutably)!
            let taken = run_r.borrow_mut().take();
            if let Some(mut rg) = taken {
                rg.stop();
                if let Some(ref cm) = *cm_r.borrow() {
                    cm.announce_playing(None, None);
                }
                if rg.steam_shutdown_triggered {
                    toast.set_text(&format!(
                        "■ {} encerrado + Steam silenciosa desligada (0 MB).",
                        rg.name
                    ));
                } else {
                    toast.set_text(&format!("■ {} encerrado com segurança.", rg.name));
                }
                ref_d();
            }
        });
    }

    // One-click manual shutdown of official Steam client when detected running
    {
        let toast = lib_toast_lbl.clone();
        let bks = btn_kill_steam.clone();
        btn_kill_steam.connect_clicked(move |_| {
            if runner::shutdown_silent_steam() {
                toast.set_text(
                    "✓ Comando 'steam -shutdown' enviado — liberando RAM em segundo plano.",
                );
            } else {
                bks.set_visible(false);
                toast.set_text("Steam oficial já está encerrada (0 MB).");
            }
        });
    }

    // Pause / Resume active CDN download (also lets user switch destination disk while paused!)
    {
        let act_dl = Rc::clone(&active_download);
        let pau_dl = Rc::clone(&paused_download);
        let start_dl = Rc::clone(&start_cdn_download);
        let upd_notice = Rc::clone(&update_drive_notice);
        let btn_p = btn_dl_pause.clone();
        let btn_r = btn_dl_retry.clone();
        let btn_c = btn_dl_cancel.clone();
        let dl_st = dl_status.clone();
        let dl_spd = dl_speed_lbl.clone();
        let ref_d = Rc::clone(&refresh_detail);
        btn_dl_pause.connect_clicked(move |_| {
            let taken_active = act_dl.borrow_mut().take();
            if let Some(dl) = taken_active {
                let paused = PausedDownloadState {
                    app_id: dl.app_id,
                    game_name: dl.game_name.clone(),
                    drive: dl.drive.clone(),
                    bytes_done: dl.bytes_done,
                    bytes_total: dl.bytes_total,
                    prev_cancel: Arc::clone(&dl.cancel),
                    prev_keep_staging: Arc::clone(&dl.keep_staging_on_pause),
                    prev_done: Arc::clone(&dl.done),
                };
                *pau_dl.borrow_mut() = Some(paused.clone());
                dl.keep_staging_on_pause.store(true, Ordering::Relaxed);
                dl.cancel.store(true, Ordering::Relaxed);
                btn_p.set_label("▶ Retomar");
                btn_p.set_sensitive(true);
                btn_r.set_visible(false);
                btn_c.set_label("✕ Descartar Staging");
                btn_c.set_sensitive(true);
                dl_spd.set_text(&format!(
                    "Pausado · {} / {}",
                    library::format_bytes(paused.bytes_done),
                    library::format_bytes(paused.bytes_total)
                ));
                dl_st.set_text(&format!(
                    "⏸ {} pausado em {}. Clique em '▶ Retomar' para continuar via SHA-1, ou troque o 'Disco de destino' acima antes de retomar.",
                    paused.game_name,
                    paused.drive.display()
                ));
                upd_notice();
                ref_d();
                return;
            }
            let paused = pau_dl.borrow().clone();
            if let Some(p) = paused {
                start_dl(p.app_id, p.game_name, None);
            }
        });
    }

    // One-click restart on the currently selected disk after discarding staging
    {
        let last_disc = Rc::clone(&last_discarded_dl);
        let start_dl = Rc::clone(&start_cdn_download);
        btn_dl_retry.connect_clicked(move |_| {
            let item = last_disc.borrow().clone();
            if let Some((aid, gname)) = item {
                start_dl(aid, gname, None);
            }
        });
    }

    // Cancel active CDN download OR discard paused staging cleanly (waits off-UI for draining workers!)
    {
        let act_dl = Rc::clone(&active_download);
        let pau_dl = Rc::clone(&paused_download);
        let disc_busy = Rc::clone(&discard_in_flight);
        let rt_c = Arc::clone(&rt);
        let tx_c = ui_tx.clone();
        let upd_notice = Rc::clone(&update_drive_notice);
        let btn_p = btn_dl_pause.clone();
        let btn_r = btn_dl_retry.clone();
        let btn_c = btn_dl_cancel.clone();
        let dl_st = dl_status.clone();
        let ref_d = Rc::clone(&refresh_detail);
        btn_dl_cancel.connect_clicked(move |_| {
            let taken_active = act_dl.borrow_mut().take();
            if let Some(dl) = taken_active {
                dl.keep_staging_on_pause.store(false, Ordering::Relaxed);
                dl.cancel.store(true, Ordering::Relaxed);
                btn_p.set_visible(false);
                btn_r.set_visible(false);
                btn_c.set_sensitive(false);
                btn_c.set_label("Cancelar Download");
                dl_st.set_text(&format!(
                    "Cancelando {} e limpando arquivos temporários em {}...",
                    dl.game_name,
                    dl.drive.display()
                ));
                upd_notice();
                ref_d();
                return;
            }
            let paused_snap = pau_dl.borrow().clone();
            if let Some(p) = paused_snap {
                if *disc_busy.borrow() {
                    return;
                }
                *disc_busy.borrow_mut() = true;
                // Flip the draining task's StagingDirGuard so it also deletes on exit
                p.prev_keep_staging.store(false, Ordering::Relaxed);
                p.prev_cancel.store(true, Ordering::Relaxed);
                btn_p.set_sensitive(false);
                btn_r.set_visible(false);
                btn_c.set_sensitive(false);
                dl_st.set_text(&format!(
                    "Encerrando workers e removendo staging de '{}' em {}...",
                    p.game_name,
                    p.drive.display()
                ));
                let tx2 = tx_c.clone();
                rt_c.spawn(async move {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !p.prev_done.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
                        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    }
                    let drv_c = p.drive.clone();
                    let aid = p.app_id;
                    let res = tokio::task::spawn_blocking(move || depot::discard_paused_staging(&drv_c, aid))
                        .await
                        .map_err(|e| format!("Falha aguardando remoção: {e}"))
                        .and_then(|r| r);
                    let _ = tx2.send(UiMsg::StagingDiscarded(aid, p.game_name, p.drive, res));
                });
            }
        });
    }

    // Open Install Folder
    {
        let sel_r = Rc::clone(&selected_app_state);
        let env_r = Rc::clone(&env_state);
        btn_folder.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            if let Some(dir) = env_r
                .borrow()
                .games
                .iter()
                .find(|g| g.app_id == aid)
                .and_then(|g| g.install_dir.clone())
            {
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
        });
    }

    // Verify SHA-1 Integrity
    {
        let sel_r = Rc::clone(&selected_app_state);
        let env_r = Rc::clone(&env_state);
        let tx_c = ui_tx.clone();
        let toast = lib_toast_lbl.clone();
        btn_verify.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            let env = env_r.borrow();
            let Some(g) = env.games.iter().find(|x| x.app_id == aid) else { return };
            let Some(lib_r) = g.library_root.clone() else { return };
            let Some(inst_d) = g.install_dir.clone() else { return };
            let deps = g.installed_depots.clone();
            toast.set_text(&format!("Verificando integridade SHA-1 de {}...", g.name));
            let tx2 = tx_c.clone();
            std::thread::spawn(move || {
                let res = depot::verify_installed_game(&lib_r, &inst_d, &deps);
                let _ = tx2.send(UiMsg::VerifyFinished(aid, res));
            });
        });
    }

    // Steam Cloud Inspector
    {
        let sel_r = Rc::clone(&selected_app_state);
        let cm_r = Rc::clone(&cm_client_state);
        let env_r = Rc::clone(&env_state);
        let rt_c = Arc::clone(&rt);
        let tx_c = ui_tx.clone();
        let cl_lbl = cloud_list_lbl.clone();
        btn_cloud.connect_clicked(move |_| {
            let Some(aid) = *sel_r.borrow() else { return };
            if let Some(cm_arc) = cm_r.borrow().clone() {
                cl_lbl.set_text("Consultando Steam Cloud via CM...");
                let tx2 = tx_c.clone();
                rt_c.spawn(async move {
                    let res = cm_arc.enumerate_cloud_files(aid).await;
                    let _ = tx2.send(UiMsg::CloudFilesLoaded(aid, res));
                });
            } else {
                let env = env_r.borrow();
                if let (Some(sr), Some(acc)) = (env.steam_root.as_deref(), env.accounts.first()) {
                    let files = library::read_local_cloud_files(sr, acc.steam_id, aid);
                    if files.is_empty() {
                        cl_lbl.set_text("Steam Cloud local: nenhum arquivo em remotecache.vdf (conecte ao CM para listar nuvem).");
                    } else {
                        let tot: u64 = files.iter().map(|f| f.size).sum();
                        let preview: Vec<String> = files
                            .iter()
                            .take(5)
                            .map(|f| format!("{} ({})", f.filename, library::format_bytes(f.size)))
                            .collect();
                        cl_lbl.set_text(&format!(
                            "Steam Cloud local ({} arquivos · {}): {}",
                            files.len(),
                            library::format_bytes(tot),
                            preview.join(", ")
                        ));
                    }
                }
            }
        });
    }

    // Friends status & chat wiring
    {
        for (btn, st_code) in [
            (&btn_st_online, 1u32),
            (&btn_st_away, 3u32),
            (&btn_st_invis, 7u32),
        ] {
            let cm_r = Rc::clone(&cm_client_state);
            let b1 = btn_st_online.clone();
            let b2 = btn_st_away.clone();
            let b3 = btn_st_invis.clone();
            let me = btn.clone();
            btn.connect_clicked(move |_| {
                for b in [&b1, &b2, &b3] {
                    b.remove_css_class("active");
                }
                me.add_css_class("active");
                if let Some(ref cm) = *cm_r.borrow() {
                    cm.set_persona_state(st_code);
                }
            });
        }

        let sel_f = Rc::clone(&selected_friend_state);
        let fr_r = Rc::clone(&friends_state);
        let cm_r = Rc::clone(&cm_client_state);
        let rt_c = Arc::clone(&rt);
        let tx_c = ui_tx.clone();
        let ch_hdr = chat_header.clone();
        friends_list.connect_row_selected(move |_, row| {
            let Some(r) = row else { return };
            let Ok(fid) = r.widget_name().parse::<u64>() else { return };
            *sel_f.borrow_mut() = Some(fid);
            if let Some(f) = fr_r.borrow().iter().find(|x| x.steam_id == fid) {
                ch_hdr.set_text(&format!("Chat com {} ({})", f.name, f.status_label()));
            }
            if let Some(cm_arc) = cm_r.borrow().clone() {
                let t2 = tx_c.clone();
                rt_c.spawn(async move {
                    if let Ok(lines) = cm_arc.fetch_chat_history(fid).await {
                        let _ = t2.send(UiMsg::ChatHistoryLoaded(fid, lines));
                    }
                });
            }
        });

        let send_chat = {
            let ce = chat_entry.clone();
            let sel_f = Rc::clone(&selected_friend_state);
            let cm_r = Rc::clone(&cm_client_state);
            let rt_c = Arc::clone(&rt);
            let tx_c = ui_tx.clone();
            let cbox = chat_messages_box.clone();
            Rc::new(move || {
                let txt = ce.text().to_string();
                let txt = txt.trim().to_string();
                if txt.is_empty() {
                    return;
                }
                let Some(fid) = *sel_f.borrow() else { return };
                let Some(cm_arc) = cm_r.borrow().clone() else { return };
                ce.set_text("");
                let mine = Label::new(Some(&format!("Você: {txt}")));
                mine.set_halign(Align::End);
                mine.add_css_class("steam-badge");
                cbox.append(&mine);
                let t2 = tx_c.clone();
                rt_c.spawn(async move {
                    if let Err(e) = cm_arc.send_chat_message(fid, &txt).await {
                        let _ = t2.send(UiMsg::Toast(format!("Erro enviando chat: {e}")));
                    }
                });
            })
        };
        let sc1 = Rc::clone(&send_chat);
        btn_chat_send.connect_clicked(move |_| sc1());
        let sc2 = Rc::clone(&send_chat);
        chat_entry.connect_activate(move |_| sc2());
    }

    // Helper: Ensure CM connection + optional auto-logon
    let ensure_cm_and_run = {
        let cm_r = Rc::clone(&cm_client_state);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        Rc::new(move |sess_opt: Option<SavedSteamSession>| {
            let existing = cm_r.borrow().clone();
            let h2 = Arc::clone(&http_c);
            let t2 = tx_c.clone();
            rt_c.spawn(async move {
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
                let t_ev = t2.clone();
                tokio::spawn(async move {
                    while let Some(ev) = ev_rx.recv().await {
                        let _ = t_ev.send(UiMsg::CmEvent(ev));
                    }
                });
                let cm_arc = match existing {
                    Some(c) => c,
                    None => match CmClient::connect(&h2, ev_tx.clone()).await {
                        Ok(c) => {
                            let _ = t2.send(UiMsg::CmReady(Arc::clone(&c)));
                            c
                        }
                        Err(e) => {
                            let _ = t2.send(UiMsg::CmError(e));
                            return;
                        }
                    },
                };
                if let Some(sess) = sess_opt {
                    match cm_arc.logon(&sess, &ev_tx).await {
                        Ok(()) => {
                            let (owned_res, family_res) = tokio::join!(
                                cm_arc.fetch_owned_games(),
                                cm_arc.fetch_family_shared_games(),
                            );
                            let mut mapped: Vec<(u32, String, u32, u32)> = Vec::new();
                            match owned_res {
                                Ok(owned) => {
                                    for g in owned {
                                        if let Some(id) = g.appid {
                                            let id = id as u32;
                                            let name = g.name.unwrap_or_default();
                                            let pt = g.playtime_forever.unwrap_or(0).max(0) as u32;
                                            let lp = g.rtime_last_played.unwrap_or(0);
                                            mapped.push((id, name, pt, lp));
                                        }
                                    }
                                }
                                Err(e) => {
                                    let _ = t2.send(UiMsg::Toast(format!(
                                        "Steam CM GetOwnedGames: {e} (usando licenças e cache local)"
                                    )));
                                }
                            }
                            if let Ok(family_games) = family_res {
                                mapped.extend(family_games);
                            }
                            if !mapped.is_empty() {
                                let _ = t2.send(UiMsg::OwnedGamesLoaded(mapped));
                            }
                        }
                        Err(e) => {
                            let _ = t2.send(UiMsg::CmError(e));
                        }
                    }
                }
            });
        })
    };

    if let Some(saved) = session_state.borrow().clone() {
        ensure_cm_and_run(Some(saved));
    }

    // QR Code Login button
    {
        let cm_r = Rc::clone(&cm_client_state);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        let st_lbl = auth_status_lbl.clone();
        btn_qr_gen.connect_clicked(move |_| {
            st_lbl.set_text("Conectando ao CM Steam e gerando desafio QR Code...");
            let existing = cm_r.borrow().clone();
            let h2 = Arc::clone(&http_c);
            let t2 = tx_c.clone();
            rt_c.spawn(async move {
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
                let t_ev = t2.clone();
                tokio::spawn(async move {
                    while let Some(ev) = ev_rx.recv().await {
                        let _ = t_ev.send(UiMsg::CmEvent(ev));
                    }
                });
                let cm_arc = match existing {
                    Some(c) => c,
                    None => match CmClient::connect(&h2, ev_tx).await {
                        Ok(c) => {
                            let _ = t2.send(UiMsg::CmReady(Arc::clone(&c)));
                            c
                        }
                        Err(e) => {
                            let _ = t2.send(UiMsg::AuthError(e));
                            return;
                        }
                    },
                };
                match cm_arc.begin_qr_auth().await {
                    Ok(mut pending) => {
                        let _ = t2.send(UiMsg::QrStarted(pending.clone()));
                        for _ in 0..45 {
                            tokio::time::sleep(Duration::from_secs(pending.interval_secs.max(3)))
                                .await;
                            match cm_arc.poll_auth(&mut pending).await {
                                Ok(PollResult::Authenticated(sess)) => {
                                    let _ = cm::save_session(&sess);
                                    let _ = t2.send(UiMsg::AuthSucceeded(sess));
                                    return;
                                }
                                Ok(PollResult::Waiting {
                                    rotated_url,
                                    phone_tapped,
                                }) => {
                                    if let Some(u) = rotated_url {
                                        let _ = t2.send(UiMsg::QrRotated(u));
                                    }
                                    if phone_tapped {
                                        let _ = t2.send(UiMsg::QrPhoneTapped);
                                    }
                                }
                                Err(e) => {
                                    let _ = t2.send(UiMsg::AuthError(e));
                                    return;
                                }
                            }
                        }
                        let _ = t2.send(UiMsg::AuthError(
                            "QR Code expirou. Clique em 'Gerar QR Code' novamente.".into(),
                        ));
                    }
                    Err(e) => {
                        let _ = t2.send(UiMsg::AuthError(e));
                    }
                }
            });
        });
    }

    // Credentials Login + Steam Guard Submit
    {
        let cm_r = Rc::clone(&cm_client_state);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = ui_tx.clone();
        let eu = entry_user.clone();
        let ep = entry_pass.clone();
        let st_lbl = auth_status_lbl.clone();
        btn_cred_login.connect_clicked(move |_| {
            let user = eu.text().trim().to_string();
            let pass = ep.text().to_string();
            if user.is_empty() || pass.is_empty() {
                st_lbl.set_text("Preencha nome de usuário e senha.");
                return;
            }
            st_lbl.set_text("Criptografando senha com chave RSA da Steam...");
            let existing = cm_r.borrow().clone();
            let h2 = Arc::clone(&http_c);
            let t2 = tx_c.clone();
            rt_c.spawn(async move {
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
                let t_ev = t2.clone();
                tokio::spawn(async move {
                    while let Some(ev) = ev_rx.recv().await {
                        let _ = t_ev.send(UiMsg::CmEvent(ev));
                    }
                });
                let cm_arc = match existing {
                    Some(c) => c,
                    None => match CmClient::connect(&h2, ev_tx).await {
                        Ok(c) => {
                            let _ = t2.send(UiMsg::CmReady(Arc::clone(&c)));
                            c
                        }
                        Err(e) => {
                            let _ = t2.send(UiMsg::AuthError(e));
                            return;
                        }
                    },
                };
                match cm_arc.begin_credentials_auth(&user, &pass, None).await {
                    Ok(mut pending) => {
                        let _ = t2.send(UiMsg::CredsPending(pending.clone()));
                        for _ in 0..45 {
                            tokio::time::sleep(Duration::from_secs(pending.interval_secs.max(3)))
                                .await;
                            match cm_arc.poll_auth(&mut pending).await {
                                Ok(PollResult::Authenticated(sess)) => {
                                    let _ = cm::save_session(&sess);
                                    let _ = t2.send(UiMsg::AuthSucceeded(sess));
                                    return;
                                }
                                Ok(PollResult::Waiting { .. }) => {}
                                Err(e) => {
                                    let _ = t2.send(UiMsg::AuthError(e));
                                    return;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = t2.send(UiMsg::AuthError(e));
                    }
                }
            });
        });

        let pa_r = Rc::clone(&pending_auth_state);
        let cm_r2 = Rc::clone(&cm_client_state);
        let rt_c2 = Arc::clone(&rt);
        let eg = entry_guard.clone();
        let st_lbl2 = auth_status_lbl.clone();
        btn_guard_submit.connect_clicked(move |_| {
            let code = eg.text().trim().to_string();
            let Some(pending) = pa_r.borrow().clone() else { return };
            let Some(cm_arc) = cm_r2.borrow().clone() else { return };
            st_lbl2.set_text("Validando código Steam Guard...");
            let is_email = pending.needs_email_code && !pending.needs_device_code;
            rt_c2.spawn(async move {
                let _ = cm_arc.submit_guard_code(&pending, &code, is_email).await;
            });
        });

        let sess_r = Rc::clone(&session_state);
        let cm_r3 = Rc::clone(&cm_client_state);
        let st_lbl3 = auth_status_lbl.clone();
        let cmp = cm_status_pill.clone();
        let blo = btn_logout.clone();
        btn_logout.connect_clicked(move |_| {
            cm::clear_saved_session();
            *sess_r.borrow_mut() = None;
            *cm_r3.borrow_mut() = None;
            blo.set_visible(false);
            cmp.set_text("CM: Offline (Modo Local)");
            st_lbl3.set_text("Sessão removida. Você está em Modo Local.");
        });
    }

    // ------------------------------------------------------------------ MAIN LOOP PUMP (80ms)
    let tick_counter = Rc::new(RefCell::new(0u32));
    let last_theme_fp = Rc::new(RefCell::new(theme_watch_fingerprint()));
    {
        let cm_r = Rc::clone(&cm_client_state);
        let sess_r = Rc::clone(&session_state);
        let env_r = Rc::clone(&env_state);
        let cfg_r = Rc::clone(&cfg_state);
        let run_r = Rc::clone(&running_game);
        let act_dl_r = Rc::clone(&active_download);
        let pau_dl_r = Rc::clone(&paused_download);
        let last_disc_r = Rc::clone(&last_discarded_dl);
        let disc_busy_r = Rc::clone(&discard_in_flight);
        let upd_notice_r = Rc::clone(&update_drive_notice);
        let qr_r = Rc::clone(&qr_url_state);
        let pa_r = Rc::clone(&pending_auth_state);
        let fr_r = Rc::clone(&friends_state);
        let pdb_r = Rc::clone(&protondb_cache);
        let lp_r = Rc::clone(&live_players_cache);
        let nw_r = Rc::clone(&news_cache);
        let ac_r = Rc::clone(&achiev_cache);
        let reb = Rc::clone(&rebuild_library_views);
        let ref_d = Rc::clone(&refresh_detail);
        let ren_news = Rc::clone(&render_news_box);
        let ren_ach = Rc::clone(&render_achiev_box);
        let rd = Rc::clone(&render_drives);
        let ensure_cm = Rc::clone(&ensure_cm_and_run);
        let tc = Rc::clone(&tick_counter);
        let fp_r = Rc::clone(&last_theme_fp);
        let apply_app_watch = Rc::clone(&apply_appearance);
        let sync_cust_ui = Rc::clone(&custom_handle.sync_controls_ui);
        let sel_r = Rc::clone(&selected_app_state);
        let sel_f = Rc::clone(&selected_friend_state);
        let cov_pics_p = Rc::clone(&cover_pictures);

        glib::timeout_add_local(Duration::from_millis(80), move || {
            let mut ticks = tc.borrow_mut();
            *ticks = ticks.wrapping_add(1);
            // Automatic live hot-reload when Soberano Theme, wallpaper Matugen palette,
            // or Soberano Studio's Steam layout/material changes (~every 800ms)
            if *ticks % 10 == 0 {
                let fp = theme_watch_fingerprint();
                if fp != *fp_r.borrow() {
                    *fp_r.borrow_mut() = fp;
                    cfg_r.borrow_mut().appearance.sync_from_shared_cache();
                    apply_app_watch();
                    sync_cust_ui();
                    lib_toast_lbl
                        .set_text("✓ Tema Matugen / estilo Soberano sincronizado ao vivo.");
                }
            }
            if *ticks % 30 == 0 {
                ram_pill.set_text(&format!("PSS: {:.1} MB · 0% CEF", cm::read_self_rss_mb()));
                btn_kill_steam.set_visible(runner::is_official_steam_running());
                let finished_game = {
                    let mut rg_opt = run_r.borrow_mut();
                    if let Some(ref mut rg) = *rg_opt {
                        if !rg.is_alive() {
                            Some((rg.name.clone(), rg.steam_shutdown_triggered))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some((name, steam_shut)) = finished_game {
                    *run_r.borrow_mut() = None;
                    if let Some(ref cm) = *cm_r.borrow() {
                        cm.announce_playing(None, None);
                    }
                    if steam_shut {
                        lib_toast_lbl.set_text(&format!(
                            "✓ Sessão de '{name}' finalizada — Steam silenciosa encerrada automaticamente (0 MB)."
                        ));
                    } else {
                        lib_toast_lbl.set_text(&format!("✓ Sessão de '{name}' finalizada."));
                    }
                    ref_d();
                }
            }

            while let Ok(msg) = ui_rx.try_recv() {
                match msg {
                    UiMsg::CmReady(c) => {
                        *cm_r.borrow_mut() = Some(c);
                    }
                    UiMsg::CmEvent(ev) => match ev {
                        CmEvent::Connected { server } => {
                            cm_status_pill.set_text(&format!("CM: {server}"));
                        }
                        CmEvent::LoggedOn {
                            persona, cell_id, ..
                        } => {
                            cm_status_pill.set_text(&format!("CM Online · {persona} (cell {cell_id})"));
                            auth_status_lbl.set_text(&format!("✓ Conectado ao Steam CM como {persona}"));
                            btn_logout.set_visible(true);
                        }
                        CmEvent::LicensesUpdated(pkg_ids) => {
                            let mut added = 0usize;
                            {
                                let mut env = env_r.borrow_mut();
                                let mut existing: HashSet<u32> =
                                    env.games.iter().map(|g| g.app_id).collect();
                                let mut to_add = Vec::new();
                                for pid in pkg_ids {
                                    if let Some(aids) = env.package_apps.get(&pid) {
                                        for &aid in aids {
                                            if aid == 480 || !existing.insert(aid) {
                                                continue;
                                            }
                                            if let Some(meta) = env.app_catalog.get(&aid) {
                                                if !library::is_tool_or_runtime_app(
                                                    aid,
                                                    &meta.name,
                                                    &meta.app_type,
                                                ) {
                                                    to_add.push((
                                                        aid,
                                                        meta.name.clone(),
                                                        library::platform_from_oslist(&meta.oslist),
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                                for (aid, name, platform) in to_add {
                                    added += 1;
                                    env.games.push(GameEntry {
                                        app_id: aid,
                                        name,
                                        installed: false,
                                        is_runtime_tool: false,
                                        library_root: None,
                                        install_dir: None,
                                        size_on_disk: 0,
                                        build_id: 0,
                                        last_updated: 0,
                                        last_played: 0,
                                        playtime_minutes: 0,
                                        installed_depots: Vec::new(),
                                        platform,
                                        anti_cheat: None,
                                        has_steam_drm: false,
                                        has_steam_api: false,
                                        detected_exe: None,
                                        local_cloud_files: 0,
                                    });
                                }
                                if added > 0 {
                                    env.games.sort_by(|a, b| {
                                        b.installed
                                            .cmp(&a.installed)
                                            .then_with(|| a.is_runtime_tool.cmp(&b.is_runtime_tool))
                                            .then_with(|| b.last_played.cmp(&a.last_played))
                                            .then_with(|| {
                                                a.name.to_lowercase().cmp(&b.name.to_lowercase())
                                            })
                                    });
                                }
                            }
                            if added > 0 {
                                reb();
                                lib_toast_lbl.set_text(&format!(
                                    "✓ Licenças CM sincronizadas (+{added} jogos adicionados à Biblioteca)."
                                ));
                            }
                        }
                        CmEvent::FriendsUpdated(list) => {
                            *fr_r.borrow_mut() = list.clone();
                            while let Some(c) = friends_list.first_child() {
                                friends_list.remove(&c);
                            }
                            for f in &list {
                                let b = GtkBox::new(Orientation::Vertical, 2);
                                b.add_css_class("steam-list-row");
                                let n = Label::new(Some(&f.name));
                                n.set_halign(Align::Start);
                                let st_txt = if !f.game_name.is_empty() {
                                    format!("🎮 {}", f.game_name)
                                } else {
                                    f.status_label().to_string()
                                };
                                let s = Label::new(Some(&st_txt));
                                s.add_css_class("steam-muted");
                                s.set_halign(Align::Start);
                                b.append(&n);
                                b.append(&s);
                                let row = ListBoxRow::new();
                                row.set_widget_name(&f.steam_id.to_string());
                                row.set_child(Some(&b));
                                friends_list.append(&row);
                            }
                        }
                        CmEvent::IncomingMessage {
                            from_steam_id,
                            text,
                        } => {
                            if *sel_f.borrow() == Some(from_steam_id) {
                                let l = Label::new(Some(&text));
                                l.set_halign(Align::Start);
                                l.add_css_class("steam-badge-neutral");
                                chat_messages_box.append(&l);
                            }
                        }
                        CmEvent::Disconnected(reason) => {
                            cm_status_pill.set_text(&format!("CM: {reason}"));
                        }
                    },
                    UiMsg::CmError(e) => {
                        cm_status_pill.set_text("CM: Offline");
                        lib_toast_lbl.set_text(&format!("CM Steam: {e}"));
                    }
                    UiMsg::QrStarted(pending) => {
                        *qr_r.borrow_mut() = pending.challenge_url.clone();
                        *pa_r.borrow_mut() = Some(pending);
                        qr_canvas.queue_draw();
                        auth_status_lbl.set_text("QR Code pronto! Escaneie com o app Steam Mobile.");
                    }
                    UiMsg::QrRotated(url) => {
                        *qr_r.borrow_mut() = Some(url);
                        qr_canvas.queue_draw();
                    }
                    UiMsg::QrPhoneTapped => {
                        auth_status_lbl
                            .set_text("Celular detectado! Confirme 'Aprovar' no Steam Mobile...");
                    }
                    UiMsg::CredsPending(pending) => {
                        auth_status_lbl.set_text(&pending.guard_hint);
                        let need = pending.needs_device_code || pending.needs_email_code;
                        entry_guard.set_visible(need);
                        btn_guard_submit.set_visible(need);
                        *pa_r.borrow_mut() = Some(pending);
                    }
                    UiMsg::AuthSucceeded(sess) => {
                        *sess_r.borrow_mut() = Some(sess.clone());
                        *qr_r.borrow_mut() = None;
                        qr_canvas.queue_draw();
                        entry_guard.set_visible(false);
                        btn_guard_submit.set_visible(false);
                        btn_logout.set_visible(true);
                        auth_status_lbl.set_text(&format!(
                            "✓ Autenticado como {} (SteamID {})! Sincronizando biblioteca...",
                            sess.account_name, sess.steam_id
                        ));
                        ensure_cm(Some(sess));
                    }
                    UiMsg::AuthError(e) => {
                        auth_status_lbl.set_text(&format!("Erro de autenticação: {e}"));
                    }
                    UiMsg::OwnedGamesLoaded(items) => {
                        let total_synced = items.len();
                        {
                            let mut env = env_r.borrow_mut();
                            for (aid, raw_name, pt, lp) in items {
                                let cat_meta = env.app_catalog.get(&aid).cloned();
                                let resolved_name = if !raw_name.trim().is_empty()
                                    && !raw_name.starts_with("App ")
                                {
                                    raw_name
                                } else if let Some(ref m) = cat_meta {
                                    m.name.clone()
                                } else {
                                    format!("App {aid}")
                                };
                                if let Some(ref m) = cat_meta {
                                    if library::is_tool_or_runtime_app(aid, &m.name, &m.app_type) {
                                        continue;
                                    }
                                }
                                if let Some(ex) = env.games.iter_mut().find(|g| g.app_id == aid) {
                                    if !resolved_name.starts_with("App ")
                                        && (ex.name.is_empty() || ex.name.starts_with("App "))
                                    {
                                        ex.name = resolved_name;
                                    }
                                    if pt > ex.playtime_minutes {
                                        ex.playtime_minutes = pt;
                                    }
                                    if lp > ex.last_played {
                                        ex.last_played = lp;
                                    }
                                } else {
                                    let platform = cat_meta
                                        .as_ref()
                                        .map(|m| library::platform_from_oslist(&m.oslist))
                                        .unwrap_or(DetectedPlatform::WindowsProton);
                                    env.games.push(GameEntry {
                                        app_id: aid,
                                        name: resolved_name,
                                        installed: false,
                                        is_runtime_tool: false,
                                        library_root: None,
                                        install_dir: None,
                                        size_on_disk: 0,
                                        build_id: 0,
                                        last_updated: 0,
                                        last_played: lp,
                                        playtime_minutes: pt,
                                        installed_depots: Vec::new(),
                                        platform,
                                        anti_cheat: None,
                                        has_steam_drm: false,
                                        has_steam_api: false,
                                        detected_exe: None,
                                        local_cloud_files: 0,
                                    });
                                }
                            }
                            env.games.sort_by(|a, b| {
                                b.installed
                                    .cmp(&a.installed)
                                    .then_with(|| a.is_runtime_tool.cmp(&b.is_runtime_tool))
                                    .then_with(|| b.last_played.cmp(&a.last_played))
                                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                            });
                        }
                        reb();
                        ref_d();
                        lib_toast_lbl.set_text(&format!(
                            "✓ Biblioteca completa sincronizada com sua conta Steam ({total_synced} títulos via CM)."
                        ));
                    }
                    UiMsg::ProtonDbLoaded(aid, summary) => {
                        if let Some(s) = summary {
                            let label = s.display_label();
                            pdb_r.borrow_mut().insert(aid, s);
                            if *sel_r.borrow() == Some(aid) {
                                badge_protondb.set_text(&label);
                            }
                        } else if *sel_r.borrow() == Some(aid) {
                            badge_protondb.set_text("ProtonDB: Sem dados");
                        }
                    }
                    UiMsg::LivePlayersLoaded(aid, count) => {
                        lp_r.borrow_mut().insert(aid, count);
                        if *sel_r.borrow() == Some(aid)
                            && cfg_r.borrow().appearance.show_live_players
                        {
                            if let Some(n) = count {
                                badge_live_players.set_visible(true);
                                badge_live_players.set_text(&format!(
                                    "󰀎 {} jogando agora",
                                    store_api::format_count_pt(n as u64)
                                ));
                            } else {
                                badge_live_players.set_visible(false);
                            }
                        }
                    }
                    UiMsg::AppNewsLoaded(aid, items) => {
                        nw_r.borrow_mut().insert(aid, items.clone());
                        if *sel_r.borrow() == Some(aid) {
                            ren_news(&items);
                        }
                    }
                    UiMsg::AchievementsLoaded(aid, items) => {
                        ac_r.borrow_mut().insert(aid, items.clone());
                        if *sel_r.borrow() == Some(aid) {
                            ren_ach(&items);
                        }
                    }
                    UiMsg::ArtReady(aid, kind, path) => match kind {
                        ArtKind::Hero => {
                            if *sel_r.borrow() == Some(aid)
                                && cfg_r.borrow().custom_hero_for(aid).is_none()
                            {
                                if let Some(tex) = load_texture_scaled(&path, 920, 260) {
                                    hero_banner.set_paintable(Some(&tex));
                                }
                            }
                        }
                        ArtKind::Cover => {
                            if let Some(pic) = cov_pics_p.borrow_mut().remove(&aid) {
                                if let Some(tex) = load_texture_scaled(&path, 280, 400) {
                                    pic.set_paintable(Some(&tex));
                                }
                            }
                        }
                        ArtKind::Header => {}
                    },
                    UiMsg::DownloadProgress(msg_gen, p) => {
                        let is_current = act_dl_r
                            .borrow()
                            .as_ref()
                            .map(|d| d.gen == msg_gen)
                            .unwrap_or(false);
                        if !is_current {
                            continue;
                        }
                        if let Some(dl) = act_dl_r.borrow_mut().as_mut() {
                            dl.bytes_done = p.bytes_done;
                            dl.bytes_total = p.bytes_total;
                            if !p.game_name.is_empty() && !p.game_name.starts_with("App ") {
                                dl.game_name = p.game_name.clone();
                            }
                        }
                        dl_status.set_text(&format!("{} — {}", p.game_name, p.status));
                        let frac = if p.bytes_total > 0 {
                            (p.bytes_done as f64 / p.bytes_total as f64).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        dl_progress.set_fraction(frac);
                        dl_speed_lbl.set_text(&format!(
                            "{:.1} MB/s · {} / {}",
                            p.speed_bps / (1024.0 * 1024.0),
                            library::format_bytes(p.bytes_done),
                            library::format_bytes(p.bytes_total)
                        ));
                        if p.finished {
                            let finished_dl = act_dl_r.borrow_mut().take();
                            let _ = finished_dl;
                            btn_dl_pause.set_visible(false);
                            btn_dl_cancel.set_sensitive(false);
                            btn_dl_cancel.set_label("Cancelar Download");
                            upd_notice_r();
                            if p.error.is_none() {
                                *env_r.borrow_mut() =
                                    library::scan_local_environment(&cfg_r.borrow());
                                reb();
                                ref_d();
                                rd();
                            } else {
                                ref_d();
                            }
                        }
                    }
                    UiMsg::StagingDiscarded(aid, gname, drive, res) => {
                        *disc_busy_r.borrow_mut() = false;
                        match res {
                            Ok(freed) => {
                                let _ = pau_dl_r.borrow_mut().take();
                                *last_disc_r.borrow_mut() = Some((aid, gname.clone()));
                                btn_dl_pause.set_visible(false);
                                btn_dl_retry.set_visible(true);
                                btn_dl_cancel.set_sensitive(false);
                                btn_dl_cancel.set_label("Cancelar Download");
                                dl_progress.set_fraction(0.0);
                                dl_speed_lbl.set_text("0.0 MB/s");
                                let msg = if freed > 0 {
                                    format!(
                                        "Staging de '{gname}' descartado ({} liberados em {}). Escolha o disco acima e clique em '⬇ Baixar no disco selecionado'.",
                                        library::format_bytes(freed),
                                        drive.display()
                                    )
                                } else {
                                    format!(
                                        "Staging de '{gname}' limpo (nenhum arquivo pendente em {}). Escolha o disco acima e clique em '⬇ Baixar no disco selecionado'.",
                                        drive.display()
                                    )
                                };
                                dl_status.set_text(&msg);
                                lib_toast_lbl.set_text(&msg);
                                upd_notice_r();
                                ref_d();
                            }
                            Err(err) => {
                                btn_dl_pause.set_sensitive(true);
                                btn_dl_cancel.set_sensitive(true);
                                let msg = format!("⚠ Falha ao remover staging: {err}");
                                dl_status.set_text(&msg);
                                lib_toast_lbl.set_text(&msg);
                                upd_notice_r();
                            }
                        }
                    }
                    UiMsg::ChatHistoryLoaded(fid, lines) => {
                        if *sel_f.borrow() == Some(fid) {
                            while let Some(c) = chat_messages_box.first_child() {
                                chat_messages_box.remove(&c);
                            }
                            let my_acc = cm_r
                                .borrow()
                                .as_ref()
                                .map(|c| (c.steam_id() & 0xFFFF_FFFF) as u32)
                                .unwrap_or(0);
                            for l in lines.into_iter().rev() {
                                let mine = l.account_id == my_acc;
                                let ts = cm::format_unix_short(l.timestamp);
                                let lbl = Label::new(Some(&format!("[{ts}] {}", l.text)));
                                lbl.set_wrap(true);
                                lbl.set_halign(if mine { Align::End } else { Align::Start });
                                lbl.add_css_class(if mine {
                                    "steam-badge"
                                } else {
                                    "steam-badge-neutral"
                                });
                                chat_messages_box.append(&lbl);
                            }
                        }
                    }
                    UiMsg::CloudFilesLoaded(aid, res) => {
                        if *sel_r.borrow() == Some(aid) {
                            match res {
                                Ok(files) if files.is_empty() => {
                                    cloud_list_lbl.set_text(
                                        "Steam Cloud: nenhum arquivo na nuvem para este jogo.",
                                    );
                                }
                                Ok(files) => {
                                    let tot: u64 = files.iter().map(|f| f.file_size as u64).sum();
                                    let names: Vec<String> = files
                                        .iter()
                                        .take(6)
                                        .map(|f| {
                                            format!(
                                                "{} ({})",
                                                f.filename,
                                                library::format_bytes(f.file_size as u64)
                                            )
                                        })
                                        .collect();
                                    cloud_list_lbl.set_text(&format!(
                                        "✓ Steam Cloud ({} arquivos · {}): {}",
                                        files.len(),
                                        library::format_bytes(tot),
                                        names.join(", ")
                                    ));
                                }
                                Err(e) => {
                                    cloud_list_lbl.set_text(&format!("Steam Cloud: {e}"));
                                }
                            }
                        }
                    }
                    UiMsg::VerifyFinished(aid, res) => {
                        if *sel_r.borrow() == Some(aid) {
                            match res {
                                Ok(rep) => {
                                    lib_toast_lbl.set_text(&format!(
                                        "✓ Integridade: {}/{} arquivos OK · {} ausentes · {} corrompidos",
                                        rep.ok_files,
                                        rep.checked_files,
                                        rep.missing_files.len(),
                                        rep.corrupt_files.len()
                                    ));
                                }
                                Err(e) => {
                                    lib_toast_lbl.set_text(&format!("Erro na verificação: {e}"));
                                }
                            }
                        }
                    }
                    UiMsg::Toast(t) => {
                        lib_toast_lbl.set_text(&t);
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Hand off Steam bridge auto-shutdown to a tiny (~1.5 MB, 0 GTK) detached watcher if the
    // user closes Soberano Steam while a SteamSilentBridge game is still running.
    {
        let run_close = Rc::clone(&running_game);
        win.connect_close_request(move |_| {
            if let Some(ref rg) = *run_close.borrow() {
                if rg.mode == LaunchModePref::SteamSilentBridge
                    && rg.started_steam_ourselves
                    && rg.auto_shutdown_steam
                    && !rg.steam_shutdown_triggered
                {
                    let _ = runner::spawn_detached_bridge_watcher(
                        rg.app_id,
                        rg.exe_basename.as_deref(),
                        rg.bridge_game_seen,
                    );
                }
            }
            glib::Propagation::Proceed
        });
    }

    win.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_notice_warns_on_mismatch_while_active_or_paused() {
        let a = Path::new("/mnt/nvme-data/SteamLibrary");
        let b = Path::new("/mnt/games/SteamLibrary");

        let (w1, t1) = format_drive_notice_text(true, a, Some(a));
        assert!(!w1);
        assert!(t1.contains("Gravando arquivos agora"));

        let (w2, t2) = format_drive_notice_text(true, a, Some(b));
        assert!(w2);
        assert!(t2.contains("NÃO está gravando"));
        assert!(t2.contains("/mnt/games/SteamLibrary"));
        assert!(t2.contains("/mnt/nvme-data/SteamLibrary"));

        let (w3, t3) = format_drive_notice_text(false, a, Some(a));
        assert!(!w3);
        assert!(t3.contains("Staging pausado"));

        let (w4, t4) = format_drive_notice_text(false, a, Some(b));
        assert!(w4);
        assert!(t4.contains("ainda está em"));
        assert!(t4.contains("recomeçará em"));
    }
}
