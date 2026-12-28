//! Modular GTK4 interface for `soberano-files-rs`:
//! - Virtualized `ListView` + `GridView` backed by `gio::ListStore` + `MultiSelection`
//! - Multi-tab browsing + F3 Dual Pane + Spacebar Quick Look Preview
//! - Live `gio::FileMonitor` auto-refresh for both active directories and Soberano themes
//! - Async background copy/move/extract/compress with progress bar, cancellation & Ctrl+Z Undo
//! - Native Wayland clipboard (`text/uri-list`) + Drag-and-Drop (`gdk::FileList`)

use crate::config::{
    cache_dir, config_dir, config_path, home_dir, FilesConfig, FilesLayout, FilesMaterial,
    SortKey, ViewMode,
};
use crate::fs_model::{
    disk_space, format_mtime, format_permissions, human_size, scan_directory, search_recursive,
    FileEntry, FileKind,
};
use crate::fs_ops::{
    compress_paths, copy_entries, create_dir, create_empty_file, delete_permanent, extract_archive,
    move_entries, rename_entry, set_executable, trash_paths, undo_action, ConflictPolicy,
    OpProgress, UndoAction,
};
use crate::item_obj::FileItemObject;
use crate::preview::{
    build_preview_payload, PreviewBody, PreviewPayload, ThumbCache, ThumbKey, ThumbPool,
};
use crate::style::build_css;
use crate::volumes::{
    apps_for_path, list_mounts, open_terminal_in, open_with_app, open_with_default,
    standard_places, trash_files_dir, unmount_drive,
};

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, ContentFit,
    CssProvider, DragSource, DropTarget, Entry, EventControllerKey, GestureClick, GridView, Image,
    Label, ListItem, ListView, MenuButton, MultiSelection, Orientation, Paned, Picture, Popover,
    ProgressBar, Scale, ScrolledWindow, Separator, SignalListItemFactory, Stack, TextView,
    ToggleButton, Widget, WrapMode,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub paths: Vec<PathBuf>,
    pub select_path: Option<PathBuf>,
    pub dual_pane: Option<bool>,
    pub show_preview: Option<bool>,
    pub open_appearance: bool,
    pub layout_override: Option<FilesLayout>,
    pub material_override: Option<FilesMaterial>,
    pub view_override: Option<ViewMode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipOp {
    Copy,
    Cut,
}

#[derive(Clone, Debug)]
struct FileClipboard {
    op: ClipOp,
    paths: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
struct TabState {
    dir: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    filter: String,
    recursive: bool,
}

impl TabState {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            back: Vec::new(),
            forward: Vec::new(),
            filter: String::new(),
            recursive: false,
        }
    }

    fn title(&self) -> String {
        if self.dir == trash_files_dir() {
            return "Lixeira".to_string();
        }
        self.dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| "/".to_string())
    }
}

enum OpWorkerMsg {
    Progress(OpProgress),
    Finished {
        summary: String,
        undo: Option<UndoAction>,
        is_error: bool,
    },
}

struct PaneState {
    tabs: Vec<TabState>,
    active_tab: usize,
    all_entries: Vec<FileEntry>,
    visible_entries: Vec<FileEntry>,
    store: gio::ListStore,
    selection: MultiSelection,
    root_box: GtkBox,
    banner_label: Label,
    tab_bar: GtkBox,
    crumb_stack: Stack,
    crumb_box: GtkBox,
    path_entry: Entry,
    col_header: GtkBox,
    view_stack: Stack,
    list_view: ListView,
    grid_view: GridView,
    empty_label: Label,
    dir_monitor: Option<gio::FileMonitor>,
    refresh_pending: Rc<Cell<bool>>,
    scan_gen: u64,
    search_cancel: Arc<AtomicBool>,
    pending_select: Option<PathBuf>,
}

impl PaneState {
    fn current_tab(&self) -> &TabState {
        &self.tabs[self.active_tab]
    }

    fn current_tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.active_tab]
    }

    fn current_dir(&self) -> PathBuf {
        self.tabs[self.active_tab].dir.clone()
    }

    fn selected_entries(&self) -> Vec<FileEntry> {
        let mut out = Vec::new();
        let bitset = self.selection.selection();
        let n = bitset.size();
        for i in 0..n {
            let pos = bitset.nth(i as u32);
            if let Some(obj) = self.store.item(pos).and_downcast::<FileItemObject>() {
                if let Some(entry) = obj.entry() {
                    out.push(entry);
                }
            }
        }
        out
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect()
    }
}

struct AppCtx {
    window: ApplicationWindow,
    cfg: RefCell<FilesConfig>,
    css_provider: CssProvider,
    root_box: GtkBox,
    topbar: GtkBox,
    cyber_badge: Label,
    fn_bar: GtkBox,
    statusbar: GtkBox,
    body_box: GtkBox,
    sidebar_scroll: ScrolledWindow,
    sidebar_box: GtkBox,
    panes: [Rc<RefCell<PaneState>>; 2],
    active_pane: Cell<usize>,
    places_box: GtkBox,
    bookmarks_box: GtkBox,
    mounts_box: GtkBox,
    preview_box: GtkBox,
    preview_content: GtkBox,
    preview_gen: Cell<u64>,
    search_entry: Entry,
    btn_recursive: ToggleButton,
    btn_dual: ToggleButton,
    btn_preview: ToggleButton,
    btn_hidden: ToggleButton,
    btn_view_list: ToggleButton,
    btn_view_grid: ToggleButton,
    btn_view_compact: ToggleButton,
    status_left: Label,
    status_mid: Label,
    status_right: Label,
    progress_box: GtkBox,
    progress_bar: ProgressBar,
    progress_label: Label,
    op_cancel: RefCell<Option<Arc<AtomicBool>>>,
    clipboard: RefCell<Option<FileClipboard>>,
    undo_stack: RefCell<Vec<UndoAction>>,
    theme_monitors: RefCell<Vec<gio::FileMonitor>>,
    volume_monitor: gio::VolumeMonitor,
}

pub fn run(opts: LaunchOptions) -> i32 {
    let app = Application::builder()
        .application_id("org.soberano.Files")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let opts = Rc::new(opts);
    app.connect_activate(move |app| {
        build_window(app, &opts);
    });

    app.run_with_args(&["soberano-files-rs"]).into()
}

fn build_window(app: &Application, opts: &LaunchOptions) {
    let mut cfg = FilesConfig::load();
    if let Some(dual) = opts.dual_pane {
        cfg.dual_pane = dual;
    }
    if let Some(prev) = opts.show_preview {
        cfg.show_preview = prev;
    }
    if let Some(l) = opts.layout_override {
        cfg.layout = l;
    }
    match cfg.layout {
        FilesLayout::Commander => {
            if opts.dual_pane.is_none() {
                cfg.dual_pane = true;
            }
            cfg.show_sidebar = false;
        }
        FilesLayout::Cyber => {
            if opts.dual_pane.is_none() {
                cfg.dual_pane = true;
            }
        }
        FilesLayout::Studio => {
            if opts.show_preview.is_none() {
                cfg.show_preview = true;
            }
        }
        FilesLayout::Gallery => {
            if opts.view_override.is_none() {
                cfg.view_mode = ViewMode::Grid;
            }
        }
        FilesLayout::Focus => {
            cfg.show_sidebar = false;
        }
        _ => {}
    }
    if let Some(m) = opts.material_override {
        cfg.material = m;
    }
    if let Some(v) = opts.view_override {
        cfg.view_mode = v;
    }

    apply_system_gtk_settings();

    let css_provider = CssProvider::new();
    css_provider.load_from_string(&build_css(&cfg));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Files")
        .default_width(cfg.window_width)
        .default_height(cfg.window_height)
        .build();
    window.add_css_class("sf-window");

    let initial_tabs = resolve_initial_tabs(opts);
    let thumbs = Rc::new(RefCell::new(ThumbCache::new()));
    let thumb_pool = ThumbPool::new();

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("sf-root");

    // ------------------------------------------------------------------
    // Topbar
    // ------------------------------------------------------------------
    let topbar = GtkBox::new(Orientation::Horizontal, 6);
    topbar.add_css_class("sf-topbar");

    let cyber_badge = Label::new(Some("SYS // FILES"));
    cyber_badge.add_css_class("sf-cyber-badge");
    cyber_badge.set_visible(cfg.layout == FilesLayout::Cyber);
    topbar.append(&cyber_badge);

    let btn_sidebar = ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text("Alternar Barra Lateral (F9)")
        .active(cfg.show_sidebar)
        .build();
    btn_sidebar.add_css_class("sf-tool-btn");

    let btn_back = Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text("Voltar (Alt+←)")
        .build();
    btn_back.add_css_class("sf-tool-btn");

    let btn_fwd = Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text("Avançar (Alt+→)")
        .build();
    btn_fwd.add_css_class("sf-tool-btn");

    let btn_up = Button::builder()
        .icon_name("go-up-symbolic")
        .tooltip_text("Pasta Acima (Alt+↑)")
        .build();
    btn_up.add_css_class("sf-tool-btn");

    let btn_home = Button::builder()
        .icon_name("user-home-symbolic")
        .tooltip_text("Pasta Pessoal")
        .build();
    btn_home.add_css_class("sf-tool-btn");

    let btn_refresh = Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Atualizar (F5)")
        .build();
    btn_refresh.add_css_class("sf-tool-btn");

    let search_entry = Entry::new();
    search_entry.add_css_class("sf-input");
    search_entry.set_hexpand(true);
    search_entry.set_placeholder_text(Some("Filtrar nesta pasta ou buscar... (Ctrl+F)"));
    search_entry.set_primary_icon_name(Some("system-search-symbolic"));

    let btn_recursive = ToggleButton::builder()
        .label("Subpastas")
        .tooltip_text("Busca recursiva em subpastas (assíncrona)")
        .build();
    btn_recursive.add_css_class("sf-tool-btn");

    let btn_view_list = ToggleButton::builder()
        .icon_name("view-list-symbolic")
        .tooltip_text("Modo Lista (Ctrl+1)")
        .active(cfg.view_mode == ViewMode::List)
        .build();
    btn_view_list.add_css_class("sf-tool-btn");

    let btn_view_grid = ToggleButton::builder()
        .icon_name("view-grid-symbolic")
        .tooltip_text("Modo Grade com Miniaturas (Ctrl+2)")
        .active(cfg.view_mode == ViewMode::Grid)
        .build();
    btn_view_grid.add_css_class("sf-tool-btn");

    let btn_view_compact = ToggleButton::builder()
        .icon_name("view-list-compact-symbolic")
        .tooltip_text("Modo Compacto (Ctrl+3)")
        .active(cfg.view_mode == ViewMode::Compact)
        .build();
    btn_view_compact.add_css_class("sf-tool-btn");

    let btn_dual = ToggleButton::builder()
        .icon_name("view-dual-symbolic")
        .tooltip_text("Painel Duplo (F3)")
        .active(cfg.dual_pane)
        .build();
    btn_dual.add_css_class("sf-tool-btn");

    let btn_preview = ToggleButton::builder()
        .icon_name("view-reveal-symbolic")
        .tooltip_text("Painel de Preview Rápido (Espaço)")
        .active(cfg.show_preview)
        .build();
    btn_preview.add_css_class("sf-tool-btn");

    let btn_hidden = ToggleButton::builder()
        .label(".*")
        .tooltip_text("Mostrar Arquivos Ocultos (Ctrl+H)")
        .active(cfg.show_hidden)
        .build();
    btn_hidden.add_css_class("sf-tool-btn");

    let btn_term = Button::builder()
        .icon_name("utilities-terminal-symbolic")
        .tooltip_text("Abrir Terminal na Pasta Atual (F4)")
        .build();
    btn_term.add_css_class("sf-tool-btn");

    let btn_style = MenuButton::builder()
        .icon_name("applications-graphics-symbolic")
        .tooltip_text("Aparência, Layouts & Materiais Matugen")
        .build();
    btn_style.add_css_class("sf-tool-btn");

    for w in [
        btn_sidebar.upcast_ref::<Widget>(),
        btn_back.upcast_ref(),
        btn_fwd.upcast_ref(),
        btn_up.upcast_ref(),
        btn_home.upcast_ref(),
        btn_refresh.upcast_ref(),
        search_entry.upcast_ref(),
        btn_recursive.upcast_ref(),
        btn_view_list.upcast_ref(),
        btn_view_grid.upcast_ref(),
        btn_view_compact.upcast_ref(),
        btn_dual.upcast_ref(),
        btn_preview.upcast_ref(),
        btn_hidden.upcast_ref(),
        btn_term.upcast_ref(),
        btn_style.upcast_ref(),
    ] {
        topbar.append(w);
    }
    root.append(&topbar);

    // ------------------------------------------------------------------
    // Main Body: Sidebar | Split Panes | Quick Look Preview
    // ------------------------------------------------------------------
    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_vexpand(true);
    body.set_hexpand(true);

    let sidebar_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_width(false)
        .hexpand(false)
        .width_request(216)
        .build();
    let sidebar_box = GtkBox::new(Orientation::Vertical, 4);
    sidebar_box.add_css_class("sf-sidebar");
    sidebar_box.set_hexpand(false);
    sidebar_box.set_width_request(216);

    let places_title = Label::new(Some("LOCAIS"));
    places_title.add_css_class("sf-sidebar-title");
    places_title.set_halign(Align::Start);
    let places_box = GtkBox::new(Orientation::Vertical, 2);

    let bookmarks_title = Label::new(Some("FAVORITOS"));
    bookmarks_title.add_css_class("sf-sidebar-title");
    bookmarks_title.set_halign(Align::Start);
    let bookmarks_box = GtkBox::new(Orientation::Vertical, 2);

    let mounts_title = Label::new(Some("DISCOS & VOLUMES"));
    mounts_title.add_css_class("sf-sidebar-title");
    mounts_title.set_halign(Align::Start);
    let mounts_box = GtkBox::new(Orientation::Vertical, 3);

    sidebar_box.append(&places_title);
    sidebar_box.append(&places_box);
    sidebar_box.append(&bookmarks_title);
    sidebar_box.append(&bookmarks_box);
    sidebar_box.append(&mounts_title);
    sidebar_box.append(&mounts_box);
    sidebar_scroll.set_child(Some(&sidebar_box));
    sidebar_scroll.set_visible(cfg.show_sidebar);

    let pane0 = build_pane(
        initial_tabs,
        opts.select_path.clone(),
        &cfg,
        &thumbs,
        &thumb_pool,
        "PAINEL A · ORIGEM",
    );
    let right_dir = pane0.borrow().current_dir();
    let pane1 = build_pane(
        vec![TabState::new(right_dir)],
        None,
        &cfg,
        &thumbs,
        &thumb_pool,
        "PAINEL B · DESTINO",
    );

    let split_paned = Paned::new(Orientation::Horizontal);
    split_paned.set_hexpand(true);
    split_paned.set_vexpand(true);
    split_paned.set_wide_handle(true);
    split_paned.set_start_child(Some(&pane0.borrow().root_box));
    split_paned.set_resize_start_child(true);
    split_paned.set_shrink_start_child(false);
    split_paned.set_end_child(Some(&pane1.borrow().root_box));
    split_paned.set_resize_end_child(true);
    split_paned.set_shrink_end_child(false);
    pane1.borrow().root_box.set_visible(cfg.dual_pane);

    // Quick Look Preview Drawer
    let preview_box = GtkBox::new(Orientation::Vertical, 8);
    preview_box.add_css_class("sf-preview-pane");
    preview_box.set_width_request(310);
    preview_box.set_visible(cfg.show_preview);
    let preview_header = Label::new(Some("INSPETOR · PREVIEW RÁPIDO"));
    preview_header.add_css_class("sf-preview-header");
    preview_header.set_halign(Align::Fill);
    preview_header.set_xalign(0.0);
    preview_box.append(&preview_header);
    let preview_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    let preview_content = GtkBox::new(Orientation::Vertical, 8);
    preview_scroll.set_child(Some(&preview_content));
    preview_box.append(&preview_scroll);

    body.append(&sidebar_scroll);
    body.append(&split_paned);
    body.append(&preview_box);
    root.append(&body);

    // ------------------------------------------------------------------
    // Async Operation Progress Banner (hidden when idle)
    // ------------------------------------------------------------------
    let progress_box = GtkBox::new(Orientation::Horizontal, 10);
    progress_box.add_css_class("sf-progress-bar");
    progress_box.set_visible(false);
    let progress_label = Label::new(Some("Preparando..."));
    progress_label.set_halign(Align::Start);
    progress_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    progress_label.set_hexpand(true);
    let progress_bar = ProgressBar::new();
    progress_bar.set_width_request(220);
    progress_bar.set_valign(Align::Center);
    let btn_cancel_op = Button::with_label("Cancelar");
    btn_cancel_op.add_css_class("sf-danger-btn");
    progress_box.append(&progress_label);
    progress_box.append(&progress_bar);
    progress_box.append(&btn_cancel_op);
    root.append(&progress_box);

    // ------------------------------------------------------------------
    // Commander F-Key Action Deck (visible in Commander layout)
    // ------------------------------------------------------------------
    let fn_bar = GtkBox::new(Orientation::Horizontal, 6);
    fn_bar.add_css_class("sf-fnbar");
    fn_bar.set_homogeneous(true);
    fn_bar.set_visible(cfg.layout == FilesLayout::Commander);
    let fn_dual = Button::with_label("F3 Painel Duplo");
    let fn_term = Button::with_label("F4 Terminal");
    let fn_refresh = Button::with_label("F5 Atualizar");
    let fn_mkdir = Button::with_label("F7 Nova Pasta");
    let fn_trash = Button::with_label("F8 Lixeira");
    let fn_hidden = Button::with_label("Ctrl+H Ocultos");
    for b in [&fn_dual, &fn_term, &fn_refresh, &fn_mkdir, &fn_trash, &fn_hidden] {
        b.add_css_class("sf-fn-btn");
        fn_bar.append(b);
    }
    root.append(&fn_bar);

    // ------------------------------------------------------------------
    // Statusbar
    // ------------------------------------------------------------------
    let statusbar = GtkBox::new(Orientation::Horizontal, 12);
    statusbar.add_css_class("sf-statusbar");
    let status_left = Label::new(Some("Carregando..."));
    status_left.set_halign(Align::Start);
    let status_mid = Label::new(Some(""));
    status_mid.add_css_class("sf-muted");
    status_mid.set_hexpand(true);
    status_mid.set_halign(Align::Center);
    let status_right = Label::new(Some(""));
    status_right.add_css_class("sf-mono");
    status_right.set_halign(Align::End);
    statusbar.append(&status_left);
    statusbar.append(&status_mid);
    statusbar.append(&status_right);
    root.append(&statusbar);

    window.set_child(Some(&root));

    let ctx = Rc::new(AppCtx {
        window: window.clone(),
        cfg: RefCell::new(cfg),
        css_provider,
        root_box: root.clone(),
        topbar: topbar.clone(),
        cyber_badge: cyber_badge.clone(),
        fn_bar: fn_bar.clone(),
        statusbar: statusbar.clone(),
        body_box: body.clone(),
        sidebar_scroll: sidebar_scroll.clone(),
        sidebar_box: sidebar_box.clone(),
        panes: [Rc::clone(&pane0), Rc::clone(&pane1)],
        active_pane: Cell::new(0),
        places_box,
        bookmarks_box,
        mounts_box,
        preview_box,
        preview_content,
        preview_gen: Cell::new(0),
        search_entry: search_entry.clone(),
        btn_recursive: btn_recursive.clone(),
        btn_dual: btn_dual.clone(),
        btn_preview: btn_preview.clone(),
        btn_hidden: btn_hidden.clone(),
        btn_view_list: btn_view_list.clone(),
        btn_view_grid: btn_view_grid.clone(),
        btn_view_compact: btn_view_compact.clone(),
        status_left,
        status_mid,
        status_right,
        progress_box,
        progress_bar,
        progress_label,
        op_cancel: RefCell::new(None),
        clipboard: RefCell::new(None),
        undo_stack: RefCell::new(Vec::new()),
        theme_monitors: RefCell::new(Vec::new()),
        volume_monitor: gio::VolumeMonitor::get(),
    });

    // Style customization popover
    build_style_popover(&ctx, &btn_style);

    // Wire pane interactions (activation, selection, DnD, context menu, headers, path entry)
    for pane_id in 0..2 {
        wire_pane(&ctx, pane_id);
    }

    // Wire sidebar toggle
    {
        let c = Rc::clone(&ctx);
        let sc = sidebar_scroll.clone();
        btn_sidebar.connect_toggled(move |b| {
            let vis = b.is_active();
            sc.set_visible(vis);
            c.cfg.borrow_mut().show_sidebar = vis;
            let _ = c.cfg.borrow().save();
        });
    }

    // Wire topbar navigation
    {
        let c = Rc::clone(&ctx);
        btn_back.connect_clicked(move |_| navigate_back(&c, c.active_pane.get()));
    }
    {
        let c = Rc::clone(&ctx);
        btn_fwd.connect_clicked(move |_| navigate_forward(&c, c.active_pane.get()));
    }
    {
        let c = Rc::clone(&ctx);
        btn_up.connect_clicked(move |_| navigate_up(&c, c.active_pane.get()));
    }
    {
        let c = Rc::clone(&ctx);
        btn_home.connect_clicked(move |_| navigate_to(&c, c.active_pane.get(), home_dir(), true));
    }
    {
        let c = Rc::clone(&ctx);
        btn_refresh.connect_clicked(move |_| {
            reload_pane(&c, c.active_pane.get());
            rebuild_sidebar(&c);
        });
    }
    {
        let c = Rc::clone(&ctx);
        btn_term.connect_clicked(move |_| {
            let dir = c.panes[c.active_pane.get()].borrow().current_dir();
            let pref = c.cfg.borrow().terminal_cmd.clone();
            if let Err(e) = open_terminal_in(&dir, &pref) {
                set_toast(&c, &e);
            }
        });
    }

    // Wire Commander F-key bar actions
    {
        let b_dual = btn_dual.clone();
        fn_dual.connect_clicked(move |_| b_dual.set_active(!b_dual.is_active()));
    }
    {
        let c = Rc::clone(&ctx);
        fn_term.connect_clicked(move |_| {
            let dir = c.panes[c.active_pane.get()].borrow().current_dir();
            let pref = c.cfg.borrow().terminal_cmd.clone();
            if let Err(e) = open_terminal_in(&dir, &pref) {
                set_toast(&c, &e);
            }
        });
    }
    {
        let c = Rc::clone(&ctx);
        fn_refresh.connect_clicked(move |_| {
            reload_pane(&c, c.active_pane.get());
            rebuild_sidebar(&c);
        });
    }
    {
        let c = Rc::clone(&ctx);
        fn_mkdir.connect_clicked(move |_| prompt_new_folder(&c, c.active_pane.get()));
    }
    {
        let c = Rc::clone(&ctx);
        fn_trash.connect_clicked(move |_| trash_selected(&c, c.active_pane.get()));
    }
    {
        let b_hid = btn_hidden.clone();
        fn_hidden.connect_clicked(move |_| b_hid.set_active(!b_hid.is_active()));
    }

    // Cancel async operation
    {
        let c = Rc::clone(&ctx);
        btn_cancel_op.connect_clicked(move |_| {
            if let Some(flag) = c.op_cancel.borrow().as_ref() {
                flag.store(true, Ordering::Relaxed);
            }
        });
    }

    // Search / filter wiring
    {
        let c = Rc::clone(&ctx);
        search_entry.connect_changed(move |entry| {
            let pid = c.active_pane.get();
            let q = entry.text().to_string();
            let rec = c.btn_recursive.is_active();
            {
                let mut p = c.panes[pid].borrow_mut();
                p.current_tab_mut().filter = q;
                p.current_tab_mut().recursive = rec;
            }
            apply_filter_or_search(&c, pid);
        });
    }
    {
        let c = Rc::clone(&ctx);
        btn_recursive.connect_toggled(move |b| {
            let pid = c.active_pane.get();
            c.panes[pid].borrow_mut().current_tab_mut().recursive = b.is_active();
            apply_filter_or_search(&c, pid);
        });
    }

    // View mode buttons
    {
        let c = Rc::clone(&ctx);
        btn_view_list.connect_clicked(move |_| set_view_mode(&c, ViewMode::List));
    }
    {
        let c = Rc::clone(&ctx);
        btn_view_grid.connect_clicked(move |_| set_view_mode(&c, ViewMode::Grid));
    }
    {
        let c = Rc::clone(&ctx);
        btn_view_compact.connect_clicked(move |_| set_view_mode(&c, ViewMode::Compact));
    }

    // Dual pane, preview, hidden toggles
    {
        let c = Rc::clone(&ctx);
        btn_dual.connect_toggled(move |b| {
            let on = b.is_active();
            c.cfg.borrow_mut().dual_pane = on;
            let _ = c.cfg.borrow().save();
            c.panes[1].borrow().root_box.set_visible(on);
            if on {
                let d0 = c.panes[0].borrow().current_dir();
                if c.panes[1].borrow().all_entries.is_empty() {
                    navigate_to(&c, 1, d0, false);
                }
            } else {
                set_active_pane(&c, 0);
            }
            update_pane_focus_styles(&c);
        });
    }
    {
        let c = Rc::clone(&ctx);
        btn_preview.connect_toggled(move |b| {
            let on = b.is_active();
            c.cfg.borrow_mut().show_preview = on;
            let _ = c.cfg.borrow().save();
            c.preview_box.set_visible(on);
            if on {
                refresh_preview(&c);
            }
        });
    }
    {
        let c = Rc::clone(&ctx);
        btn_hidden.connect_toggled(move |b| {
            c.cfg.borrow_mut().show_hidden = b.is_active();
            let _ = c.cfg.borrow().save();
            reload_pane(&c, 0);
            if c.cfg.borrow().dual_pane {
                reload_pane(&c, 1);
            }
        });
    }

    // Global keyboard shortcuts
    wire_keyboard_shortcuts(&ctx, &btn_sidebar);

    // Live theme & volume hot-reload monitors
    install_theme_monitors(&ctx);
    {
        let c = Rc::clone(&ctx);
        ctx.volume_monitor.connect_mount_added(move |_, _| rebuild_sidebar(&c));
    }
    {
        let c = Rc::clone(&ctx);
        ctx.volume_monitor.connect_mount_removed(move |_, _| rebuild_sidebar(&c));
    }

    // Persist window geometry cleanly on close
    {
        let c = Rc::clone(&ctx);
        window.connect_close_request(move |w| {
            let mut cfg = c.cfg.borrow_mut();
            let (ww, wh) = (w.width(), w.height());
            if ww >= 680 && wh >= 460 {
                cfg.window_width = ww;
                cfg.window_height = wh;
                let _ = cfg.save();
            }
            glib::Propagation::Proceed
        });
    }

    // Initial load
    apply_files_layout_chrome(&ctx);
    update_pane_focus_styles(&ctx);
    rebuild_sidebar(&ctx);
    reload_pane(&ctx, 0);
    if ctx.cfg.borrow().dual_pane {
        reload_pane(&ctx, 1);
    }

    window.present();
    if opts.open_appearance {
        let b = btn_style.clone();
        glib::timeout_add_local_once(Duration::from_millis(250), move || {
            b.popup();
        });
    }
}

fn resolve_initial_tabs(opts: &LaunchOptions) -> Vec<TabState> {
    let mut tabs = Vec::new();
    for p in &opts.paths {
        let dir = if p.is_dir() {
            p.clone()
        } else if let Some(parent) = p.parent() {
            if parent.is_dir() {
                parent.to_path_buf()
            } else {
                home_dir()
            }
        } else {
            home_dir()
        };
        tabs.push(TabState::new(dir));
    }
    if tabs.is_empty() {
        if let Some(sel) = &opts.select_path {
            let dir = sel
                .parent()
                .filter(|p| p.is_dir())
                .map(Path::to_path_buf)
                .unwrap_or_else(home_dir);
            tabs.push(TabState::new(dir));
        } else {
            tabs.push(TabState::new(home_dir()));
        }
    }
    tabs
}

fn build_pane(
    tabs: Vec<TabState>,
    pending_select: Option<PathBuf>,
    cfg: &FilesConfig,
    thumbs: &Rc<RefCell<ThumbCache>>,
    thumb_pool: &ThumbPool,
    banner_title: &str,
) -> Rc<RefCell<PaneState>> {
    let root_box = GtkBox::new(Orientation::Vertical, 0);
    root_box.add_css_class("sf-pane");
    root_box.set_hexpand(true);
    root_box.set_vexpand(true);

    let banner_label = Label::new(Some(banner_title));
    banner_label.add_css_class("sf-pane-banner");
    banner_label.set_halign(Align::Fill);
    banner_label.set_xalign(0.0);
    banner_label.set_visible(matches!(
        cfg.layout,
        FilesLayout::Commander | FilesLayout::Cyber
    ));

    // Tab bar
    let tab_bar = GtkBox::new(Orientation::Horizontal, 4);
    tab_bar.add_css_class("sf-tabbar");

    // Pathbar (breadcrumbs <-> editable entry)
    let path_row = GtkBox::new(Orientation::Horizontal, 6);
    path_row.set_margin_start(8);
    path_row.set_margin_end(8);
    path_row.set_margin_top(6);
    path_row.set_margin_bottom(4);

    let crumb_stack = Stack::new();
    crumb_stack.set_hexpand(true);

    let crumb_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .build();
    let crumb_box = GtkBox::new(Orientation::Horizontal, 2);
    crumb_box.add_css_class("sf-pathbar");
    crumb_scroll.set_child(Some(&crumb_box));

    let path_entry = Entry::new();
    path_entry.add_css_class("sf-input");
    path_entry.set_hexpand(true);

    crumb_stack.add_named(&crumb_scroll, Some("crumbs"));
    crumb_stack.add_named(&path_entry, Some("edit"));
    crumb_stack.set_visible_child_name("crumbs");

    let btn_edit_path = Button::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text("Editar caminho (Ctrl+L)")
        .build();
    btn_edit_path.add_css_class("sf-tool-btn");
    {
        let st = crumb_stack.clone();
        let pe = path_entry.clone();
        btn_edit_path.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() == Some("edit") {
                st.set_visible_child_name("crumbs");
            } else {
                st.set_visible_child_name("edit");
                pe.grab_focus();
                pe.select_region(0, -1);
            }
        });
    }

    path_row.append(&crumb_stack);
    path_row.append(&btn_edit_path);

    // Column sort header (visible in List / Compact modes)
    let col_header = GtkBox::new(Orientation::Horizontal, 8);
    col_header.add_css_class("sf-col-header");
    col_header.set_visible(cfg.view_mode != ViewMode::Grid);

    let store = gio::ListStore::new::<FileItemObject>();
    let selection = MultiSelection::new(Some(store.clone()));

    // ListView factory (virtualized!)
    let list_factory = SignalListItemFactory::new();
    list_factory.connect_setup(|_, obj| {
        let item = obj.downcast_ref::<ListItem>().unwrap();
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.set_hexpand(true);

        let icon = Image::new();
        icon.set_pixel_size(18);
        let name = Label::new(None);
        name.set_halign(Align::Start);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let kind = Label::new(None);
        kind.add_css_class("sf-muted");
        kind.set_width_request(95);
        kind.set_halign(Align::Start);

        let size = Label::new(None);
        size.add_css_class("sf-muted");
        size.add_css_class("sf-mono");
        size.set_width_request(88);
        size.set_halign(Align::End);

        let mtime = Label::new(None);
        mtime.add_css_class("sf-muted");
        mtime.set_width_request(112);
        mtime.set_halign(Align::End);

        row.append(&icon);
        row.append(&name);
        row.append(&kind);
        row.append(&size);
        row.append(&mtime);
        item.set_child(Some(&row));
    });
    list_factory.connect_bind(|_, obj| {
        let item = obj.downcast_ref::<ListItem>().unwrap();
        let Some(fobj) = item.item().and_downcast::<FileItemObject>() else {
            return;
        };
        let Some(entry) = fobj.entry() else { return };
        let Some(row) = item.child().and_downcast::<GtkBox>() else {
            return;
        };
        let mut child = row.first_child();
        let icon = child.as_ref().and_then(|w| w.downcast_ref::<Image>()).cloned();
        child = child.and_then(|w| w.next_sibling());
        let name = child.as_ref().and_then(|w| w.downcast_ref::<Label>()).cloned();
        child = child.and_then(|w| w.next_sibling());
        let kind = child.as_ref().and_then(|w| w.downcast_ref::<Label>()).cloned();
        child = child.and_then(|w| w.next_sibling());
        let size = child.as_ref().and_then(|w| w.downcast_ref::<Label>()).cloned();
        child = child.and_then(|w| w.next_sibling());
        let mtime = child.as_ref().and_then(|w| w.downcast_ref::<Label>()).cloned();

        if let Some(ic) = icon {
            ic.set_from_gicon(&entry.gicon());
        }
        if let Some(lbl) = name {
            lbl.remove_css_class("sf-dir-name");
            lbl.remove_css_class("sf-file-name");
            lbl.remove_css_class("sf-symlink-name");
            if entry.is_symlink {
                lbl.add_css_class("sf-symlink-name");
                lbl.set_text(&format!("{} →", entry.name));
            } else if entry.is_dir {
                lbl.add_css_class("sf-dir-name");
                lbl.set_text(&entry.name);
            } else {
                lbl.add_css_class("sf-file-name");
                lbl.set_text(&entry.name);
            }
        }
        if let Some(k) = kind {
            if entry.ext_lower.is_empty() {
                k.set_text(entry.kind.label());
            } else {
                k.set_text(&entry.ext_lower.to_ascii_uppercase());
            }
        }
        if let Some(sz) = size {
            sz.set_text(&if entry.is_dir {
                "—".to_string()
            } else {
                human_size(entry.size)
            });
        }
        if let Some(mt) = mtime {
            mt.set_text(&format_mtime(entry.modified_secs));
        }
    });

    let list_view = ListView::new(Some(selection.clone()), Some(list_factory));
    list_view.add_css_class("sf-listview");
    list_view.set_single_click_activate(false);

    // GridView factory (virtualized + bounded 3-worker thumbnail pool + disk cache!)
    let thumb_size = cfg.thumb_size as i32;
    let grid_factory = SignalListItemFactory::new();
    let thumbs_bind = Rc::clone(thumbs);
    let pool_bind = thumb_pool.clone();
    let pending_waiters: Rc<
        RefCell<std::collections::HashMap<ThumbKey, Vec<(glib::WeakRef<Stack>, glib::WeakRef<ListItem>)>>>,
    > = Rc::new(RefCell::new(std::collections::HashMap::new()));
    grid_factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<ListItem>().unwrap();
        let tile = GtkBox::new(Orientation::Vertical, 6);
        tile.set_size_request(thumb_size + 34, thumb_size + 52);
        tile.set_halign(Align::Center);

        let stack = Stack::new();
        stack.set_size_request(thumb_size, thumb_size);
        stack.set_halign(Align::Center);
        let icon = Image::new();
        icon.set_pixel_size((thumb_size / 2).clamp(32, 64));
        let pic = Picture::new();
        pic.set_content_fit(ContentFit::Contain);
        pic.set_size_request(thumb_size, thumb_size);
        stack.add_named(&icon, Some("icon"));
        stack.add_named(&pic, Some("thumb"));
        stack.set_visible_child_name("icon");

        let name = Label::new(None);
        name.set_max_width_chars(16);
        name.set_lines(2);
        name.set_wrap(true);
        name.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name.set_justify(gtk4::Justification::Center);
        name.set_halign(Align::Center);

        tile.append(&stack);
        tile.append(&name);
        item.set_child(Some(&tile));
    });
    grid_factory.connect_bind(move |_, obj| {
        let item = obj.downcast_ref::<ListItem>().unwrap();
        let Some(fobj) = item.item().and_downcast::<FileItemObject>() else {
            return;
        };
        let Some(entry) = fobj.entry() else { return };
        let Some(tile) = item.child().and_downcast::<GtkBox>() else {
            return;
        };
        let Some(stack) = tile.first_child().and_downcast::<Stack>() else {
            return;
        };
        let Some(name) = stack.next_sibling().and_downcast::<Label>() else {
            return;
        };
        name.set_text(&entry.name);
        name.remove_css_class("sf-dir-name");
        name.remove_css_class("sf-file-name");
        name.add_css_class(if entry.is_dir {
            "sf-dir-name"
        } else {
            "sf-file-name"
        });

        if let Some(ic) = stack.child_by_name("icon").and_downcast::<Image>() {
            ic.set_from_gicon(&entry.gicon());
        }
        stack.set_visible_child_name("icon");

        if matches!(entry.kind, FileKind::Image | FileKind::Video) {
            let key = ThumbKey {
                path: entry.path.clone(),
                mtime: entry.modified_secs,
                size: thumb_size,
            };
            let cached_tex = thumbs_bind.borrow().get(&key);
            if let Some(tex) = cached_tex {
                if let Some(pic) = stack.child_by_name("thumb").and_downcast::<Picture>() {
                    pic.set_paintable(Some(&tex));
                    stack.set_visible_child_name("thumb");
                }
            } else {
                let first_waiter = {
                    let mut map = pending_waiters.borrow_mut();
                    let list = map.entry(key.clone()).or_default();
                    list.push((stack.downgrade(), item.downgrade()));
                    list.len() == 1
                };
                if first_waiter {
                    let rx = pool_bind.enqueue(key.clone(), entry.kind);
                    let key_bg = key;
                    let thumbs_bg = Rc::clone(&thumbs_bind);
                    let waiters_bg = Rc::clone(&pending_waiters);
                    glib::timeout_add_local(Duration::from_millis(24), move || match rx.try_recv() {
                        Ok(Some(img)) => {
                            let tex = img.into_texture();
                            thumbs_bg.borrow_mut().insert(key_bg.clone(), tex.clone());
                            let waiters = waiters_bg.borrow_mut().remove(&key_bg);
                            if let Some(waiters) = waiters {
                                for (stack_weak, item_weak) in waiters {
                                    if let (Some(st), Some(li)) =
                                        (stack_weak.upgrade(), item_weak.upgrade())
                                    {
                                        let still_same = li
                                            .item()
                                            .and_downcast::<FileItemObject>()
                                            .and_then(|o| o.entry())
                                            .map(|e| e.path == key_bg.path)
                                            .unwrap_or(false);
                                        if still_same {
                                            if let Some(pic) =
                                                st.child_by_name("thumb").and_downcast::<Picture>()
                                            {
                                                pic.set_paintable(Some(&tex));
                                                st.set_visible_child_name("thumb");
                                            }
                                        }
                                    }
                                }
                            }
                            glib::ControlFlow::Break
                        }
                        Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                            waiters_bg.borrow_mut().remove(&key_bg);
                            glib::ControlFlow::Break
                        }
                        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    });
                }
            }
        }
    });

    let grid_view = GridView::new(Some(selection.clone()), Some(grid_factory));
    grid_view.add_css_class("sf-gridview");
    grid_view.set_single_click_activate(false);
    grid_view.set_min_columns(2);
    grid_view.set_max_columns(12);

    let list_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .child(&list_view)
        .build();
    let grid_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .child(&grid_view)
        .build();

    let empty_label = Label::new(Some("Pasta vazia"));
    empty_label.add_css_class("sf-muted");
    empty_label.set_vexpand(true);
    empty_label.set_hexpand(true);
    empty_label.set_halign(Align::Center);
    empty_label.set_valign(Align::Center);

    let view_stack = Stack::new();
    view_stack.set_vexpand(true);
    view_stack.set_hexpand(true);
    view_stack.add_named(&list_scroll, Some("list"));
    view_stack.add_named(&grid_scroll, Some("grid"));
    view_stack.add_named(&empty_label, Some("empty"));
    view_stack.set_visible_child_name(if cfg.view_mode == ViewMode::Grid {
        "grid"
    } else {
        "list"
    });

    root_box.append(&banner_label);
    root_box.append(&tab_bar);
    root_box.append(&path_row);
    root_box.append(&col_header);
    root_box.append(&view_stack);

    Rc::new(RefCell::new(PaneState {
        tabs,
        active_tab: 0,
        all_entries: Vec::new(),
        visible_entries: Vec::new(),
        store,
        selection,
        root_box,
        banner_label,
        tab_bar,
        crumb_stack,
        crumb_box,
        path_entry,
        col_header,
        view_stack,
        list_view,
        grid_view,
        empty_label,
        dir_monitor: None,
        refresh_pending: Rc::new(Cell::new(false)),
        scan_gen: 0,
        search_cancel: Arc::new(AtomicBool::new(false)),
        pending_select,
    }))
}

fn wire_pane(ctx: &Rc<AppCtx>, pane_id: usize) {
    let pane = Rc::clone(&ctx.panes[pane_id]);

    // Rebuild sort column headers
    rebuild_col_headers(ctx, pane_id);

    // Focus tracking on click
    {
        let c = Rc::clone(ctx);
        let click = GestureClick::new();
        click.set_button(0);
        click.connect_pressed(move |_, _, _, _| {
            set_active_pane(&c, pane_id);
        });
        pane.borrow().root_box.add_controller(click);
    }

    // Path entry Enter / Escape
    {
        let c = Rc::clone(ctx);
        let pe = pane.borrow().path_entry.clone();
        let st = pane.borrow().crumb_stack.clone();
        pe.connect_activate(move |entry| {
            let raw = entry.text().to_string();
            let expanded = expand_user_path(&raw);
            if expanded.is_dir() {
                navigate_to(&c, pane_id, expanded, true);
                st.set_visible_child_name("crumbs");
            } else if expanded.is_file() {
                if let Some(parent) = expanded.parent() {
                    c.panes[pane_id].borrow_mut().pending_select = Some(expanded.clone());
                    navigate_to(&c, pane_id, parent.to_path_buf(), true);
                    st.set_visible_child_name("crumbs");
                }
            } else {
                set_toast(&c, &format!("Caminho não encontrado: {}", expanded.display()));
            }
        });

        let st_esc = pane.borrow().crumb_stack.clone();
        let key = EventControllerKey::new();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                st_esc.set_visible_child_name("crumbs");
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        pe.add_controller(key);
    }

    // Double-click / Enter activation on ListView & GridView
    {
        let c = Rc::clone(ctx);
        pane.borrow().list_view.connect_activate(move |_, pos| {
            set_active_pane(&c, pane_id);
            activate_item_at(&c, pane_id, pos);
        });
    }
    {
        let c = Rc::clone(ctx);
        pane.borrow().grid_view.connect_activate(move |_, pos| {
            set_active_pane(&c, pane_id);
            activate_item_at(&c, pane_id, pos);
        });
    }

    // Selection change -> statusbar + preview
    {
        let c = Rc::clone(ctx);
        pane.borrow().selection.connect_selection_changed(move |_, _, _| {
            if c.active_pane.get() == pane_id {
                update_statusbar(&c);
                if c.cfg.borrow().show_preview {
                    refresh_preview(&c);
                }
            }
        });
    }

    // Right-click context menu on both ListView and GridView
    for view_w in [
        pane.borrow().list_view.clone().upcast::<Widget>(),
        pane.borrow().grid_view.clone().upcast::<Widget>(),
    ] {
        let c = Rc::clone(ctx);
        let target_w = view_w.clone();
        let rclick = GestureClick::new();
        rclick.set_button(3);
        rclick.connect_pressed(move |_, _, x, y| {
            set_active_pane(&c, pane_id);
            show_context_menu(&c, pane_id, &target_w, x, y);
        });
        view_w.add_controller(rclick);
    }

    // DragSource (export selected files as gdk::FileList -> works across Wayland apps!)
    for view_w in [
        pane.borrow().list_view.clone().upcast::<Widget>(),
        pane.borrow().grid_view.clone().upcast::<Widget>(),
    ] {
        let c = Rc::clone(ctx);
        let drag = DragSource::new();
        drag.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
        drag.connect_prepare(move |_, _, _| {
            let paths = c.panes[pane_id].borrow().selected_paths();
            if paths.is_empty() {
                return None;
            }
            let files: Vec<gio::File> = paths.iter().map(gio::File::for_path).collect();
            let list = gdk::FileList::from_array(&files);
            Some(gdk::ContentProvider::for_value(&list.to_value()))
        });
        view_w.add_controller(drag);
    }

    // DropTarget (accept dropped files from other panes or external apps!)
    {
        let c = Rc::clone(ctx);
        let drop_t = DropTarget::new(
            gdk::FileList::static_type(),
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        drop_t.connect_drop(move |target, val, _, _| {
            let Ok(flist) = val.get::<gdk::FileList>() else {
                return false;
            };
            let sources: Vec<PathBuf> = flist.files().into_iter().filter_map(|f| f.path()).collect();
            if sources.is_empty() {
                return false;
            }
            let dest_dir = c.panes[pane_id].borrow().current_dir();
            let is_move = target
                .current_drop()
                .map(|d| d.actions().contains(gdk::DragAction::MOVE))
                .unwrap_or(false)
                && sources
                    .first()
                    .and_then(|p| p.parent())
                    .map(|p| p != dest_dir)
                    .unwrap_or(true);
            run_transfer_op(&c, sources, dest_dir, is_move);
            true
        });
        pane.borrow().view_stack.add_controller(drop_t);
    }
}

fn wire_keyboard_shortcuts(ctx: &Rc<AppCtx>, btn_sidebar: &ToggleButton) {
    let key = EventControllerKey::new();
    let c = Rc::clone(ctx);
    let bs = btn_sidebar.clone();
    key.connect_key_pressed(move |_, k, _, mods| {
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = mods.contains(gdk::ModifierType::ALT_MASK);
        let pid = c.active_pane.get();

        // Don't hijack typing when focus is inside an Entry!
        let focus_is_entry = gtk4::prelude::GtkWindowExt::focus(&c.window)
            .map(|w| w.is::<Entry>())
            .unwrap_or(false);

        if alt && k == gdk::Key::Left {
            navigate_back(&c, pid);
            return glib::Propagation::Stop;
        }
        if alt && k == gdk::Key::Right {
            navigate_forward(&c, pid);
            return glib::Propagation::Stop;
        }
        if alt && k == gdk::Key::Up {
            navigate_up(&c, pid);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::F3 {
            let cur = c.btn_dual.is_active();
            c.btn_dual.set_active(!cur);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::F4 {
            let dir = c.panes[pid].borrow().current_dir();
            let pref = c.cfg.borrow().terminal_cmd.clone();
            if let Err(e) = open_terminal_in(&dir, &pref) {
                set_toast(&c, &e);
            }
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::F5 {
            reload_pane(&c, pid);
            rebuild_sidebar(&c);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::F9 {
            bs.set_active(!bs.is_active());
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::l {
            let p = c.panes[pid].borrow();
            p.crumb_stack.set_visible_child_name("edit");
            p.path_entry.grab_focus();
            p.path_entry.select_region(0, -1);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::f {
            c.search_entry.grab_focus();
            c.search_entry.select_region(0, -1);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::h {
            c.btn_hidden.set_active(!c.btn_hidden.is_active());
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::t {
            let dir = c.panes[pid].borrow().current_dir();
            open_new_tab(&c, pid, dir);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::w {
            close_active_tab(&c, pid);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::d {
            let dir = c.panes[pid].borrow().current_dir();
            let added = c.cfg.borrow_mut().toggle_bookmark(&dir);
            let _ = c.cfg.borrow().save();
            rebuild_sidebar(&c);
            set_toast(
                &c,
                if added {
                    "Favorito adicionado"
                } else {
                    "Favorito removido"
                },
            );
            return glib::Propagation::Stop;
        }
        if ctrl && shift && (k == gdk::Key::N || k == gdk::Key::n) {
            prompt_new_folder(&c, pid);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::_1 {
            set_view_mode(&c, ViewMode::List);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::_2 {
            set_view_mode(&c, ViewMode::Grid);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::_3 {
            set_view_mode(&c, ViewMode::Compact);
            return glib::Propagation::Stop;
        }

        if focus_is_entry {
            return glib::Propagation::Proceed;
        }

        if k == gdk::Key::space {
            c.btn_preview.set_active(!c.btn_preview.is_active());
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::BackSpace {
            navigate_up(&c, pid);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::F2 {
            prompt_rename_selected(&c, pid);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::Delete {
            if shift {
                confirm_permanent_delete(&c, pid);
            } else {
                trash_selected(&c, pid);
            }
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::a {
            let sel = c.panes[pid].borrow().selection.clone();
            sel.select_all();
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::c {
            copy_or_cut_selected(&c, pid, ClipOp::Copy);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::x {
            copy_or_cut_selected(&c, pid, ClipOp::Cut);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::v {
            paste_into_pane(&c, pid);
            return glib::Propagation::Stop;
        }
        if ctrl && k == gdk::Key::z {
            perform_undo(&c);
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::Tab && c.cfg.borrow().dual_pane {
            set_active_pane(&c, 1 - pid);
            return glib::Propagation::Stop;
        }

        glib::Propagation::Proceed
    });
    ctx.window.add_controller(key);
}

fn set_active_pane(ctx: &Rc<AppCtx>, pane_id: usize) {
    if ctx.active_pane.get() == pane_id {
        return;
    }
    ctx.active_pane.set(pane_id);
    update_pane_focus_styles(ctx);
    let tab = ctx.panes[pane_id].borrow().current_tab().clone();
    ctx.search_entry.set_text(&tab.filter);
    ctx.btn_recursive.set_active(tab.recursive);
    update_statusbar(ctx);
    if ctx.cfg.borrow().show_preview {
        refresh_preview(ctx);
    }
}

fn update_pane_focus_styles(ctx: &Rc<AppCtx>) {
    let dual = ctx.cfg.borrow().dual_pane;
    let active = ctx.active_pane.get();
    for id in 0..2 {
        let root = &ctx.panes[id].borrow().root_box;
        if dual && id == active {
            root.add_css_class("sf-pane-focused");
        } else {
            root.remove_css_class("sf-pane-focused");
        }
    }
}

fn set_view_mode(ctx: &Rc<AppCtx>, mode: ViewMode) {
    ctx.cfg.borrow_mut().view_mode = mode;
    let _ = ctx.cfg.borrow().save();

    ctx.btn_view_list.set_active(mode == ViewMode::List);
    ctx.btn_view_grid.set_active(mode == ViewMode::Grid);
    ctx.btn_view_compact.set_active(mode == ViewMode::Compact);

    let child = if mode == ViewMode::Grid { "grid" } else { "list" };
    for id in 0..2 {
        let p = ctx.panes[id].borrow();
        p.col_header.set_visible(mode != ViewMode::Grid);
        if !p.visible_entries.is_empty() {
            p.view_stack.set_visible_child_name(child);
        }
    }
    reload_css(ctx);
}

fn apply_system_gtk_settings() {
    let Some(settings) = gtk4::Settings::default() else {
        return;
    };
    settings.set_gtk_application_prefer_dark_theme(!soberano_theme_style::is_light_theme_active());

    let ini_path = config_dir().join("gtk-4.0/settings.ini");
    let Ok(raw) = std::fs::read_to_string(ini_path) else {
        return;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "gtk-icon-theme-name" => settings.set_gtk_icon_theme_name(Some(val)),
            "gtk-font-name" => settings.set_gtk_font_name(Some(val)),
            "gtk-cursor-theme-name" => settings.set_gtk_cursor_theme_name(Some(val)),
            "gtk-cursor-theme-size" => {
                if let Ok(sz) = val.parse::<i32>() {
                    settings.set_gtk_cursor_theme_size(sz);
                }
            }
            _ => {}
        }
    }
}

fn apply_files_layout_chrome(ctx: &Rc<AppCtx>) {
    let lay = ctx.cfg.borrow().layout;
    for l in FilesLayout::ALL {
        ctx.root_box.remove_css_class(&format!("sf-lay-{}", l.slug()));
    }
    ctx.root_box.add_css_class(&format!("sf-lay-{}", lay.slug()));
    ctx.topbar.remove_css_class("sf-topbar-bottom");
    ctx.sidebar_box.remove_css_class("sf-sidebar-right");

    let sb_width = if lay == FilesLayout::Compact { 174 } else { 216 };
    ctx.sidebar_scroll.set_width_request(sb_width);
    ctx.sidebar_box.set_width_request(sb_width);
    ctx.cyber_badge.set_visible(lay == FilesLayout::Cyber);
    ctx.fn_bar.set_visible(lay == FilesLayout::Commander);
    ctx.statusbar.set_visible(lay != FilesLayout::Focus);
    ctx.preview_box
        .set_width_request(if lay == FilesLayout::Studio { 340 } else { 310 });

    let show_banners = matches!(lay, FilesLayout::Commander | FilesLayout::Cyber);
    for id in 0..2 {
        ctx.panes[id].borrow().banner_label.set_visible(show_banners);
    }

    // Topbar at top vs bottom deck
    if lay == FilesLayout::BottomBar {
        ctx.topbar.add_css_class("sf-topbar-bottom");
        ctx.root_box
            .reorder_child_after(&ctx.topbar, Some(&ctx.progress_box));
    } else {
        ctx.root_box
            .reorder_child_after(&ctx.topbar, None::<&Widget>);
    }

    // Sidebar on left vs mirrored right
    if lay == FilesLayout::RightSidebar {
        ctx.sidebar_box.add_css_class("sf-sidebar-right");
        ctx.body_box
            .reorder_child_after(&ctx.sidebar_scroll, Some(&ctx.preview_box));
    } else {
        ctx.body_box
            .reorder_child_after(&ctx.sidebar_scroll, None::<&Widget>);
    }

    // Structural visibility presets for distinct layouts
    match lay {
        FilesLayout::Focus => {
            ctx.sidebar_scroll.set_visible(false);
            ctx.panes[1].borrow().root_box.set_visible(false);
            ctx.preview_box.set_visible(false);
        }
        FilesLayout::Commander => {
            ctx.sidebar_scroll.set_visible(false);
            ctx.panes[1].borrow().root_box.set_visible(true);
            ctx.preview_box.set_visible(false);
            ctx.btn_dual.set_active(true);
        }
        FilesLayout::Cyber => {
            ctx.sidebar_scroll.set_visible(ctx.cfg.borrow().show_sidebar);
            ctx.panes[1].borrow().root_box.set_visible(true);
            ctx.btn_dual.set_active(true);
        }
        FilesLayout::Studio => {
            ctx.sidebar_scroll.set_visible(ctx.cfg.borrow().show_sidebar);
            ctx.panes[1].borrow().root_box.set_visible(false);
            ctx.preview_box.set_visible(true);
            ctx.btn_preview.set_active(true);
        }
        FilesLayout::Gallery => {
            ctx.sidebar_scroll.set_visible(ctx.cfg.borrow().show_sidebar);
            ctx.panes[1].borrow().root_box.set_visible(false);
            ctx.preview_box.set_visible(false);
            for id in 0..2 {
                let p = ctx.panes[id].borrow();
                p.col_header.set_visible(false);
                if !p.visible_entries.is_empty() {
                    p.view_stack.set_visible_child_name("grid");
                }
            }
        }
        _ => {
            let (show_sb, dual, prev, mode) = {
                let c = ctx.cfg.borrow();
                (c.show_sidebar, c.dual_pane, c.show_preview, c.view_mode)
            };
            ctx.sidebar_scroll.set_visible(show_sb);
            ctx.panes[1].borrow().root_box.set_visible(dual);
            ctx.preview_box.set_visible(prev);
            let child = if mode == ViewMode::Grid { "grid" } else { "list" };
            for id in 0..2 {
                let p = ctx.panes[id].borrow();
                p.col_header.set_visible(mode != ViewMode::Grid);
                if !p.visible_entries.is_empty() {
                    p.view_stack.set_visible_child_name(child);
                }
            }
        }
    }
    update_pane_focus_styles(ctx);
}

fn reload_css(ctx: &Rc<AppCtx>) {
    apply_system_gtk_settings();
    apply_files_layout_chrome(ctx);
    let mut cfg = ctx.cfg.borrow().clone();
    if cfg.view_mode == ViewMode::Compact && cfg.layout == FilesLayout::Auto {
        cfg.layout = FilesLayout::Compact;
    }
    ctx.css_provider.load_from_string(&build_css(&cfg));
}

fn expand_user_path(raw: &str) -> PathBuf {
    let t = raw.trim();
    if t == "~" {
        home_dir()
    } else if let Some(rest) = t.strip_prefix("~/") {
        home_dir().join(rest)
    } else {
        PathBuf::from(t)
    }
}

fn navigate_to(ctx: &Rc<AppCtx>, pane_id: usize, dir: PathBuf, record_history: bool) {
    if !dir.is_dir() {
        set_toast(ctx, &format!("Pasta indisponível: {}", dir.display()));
        return;
    }
    {
        let mut p = ctx.panes[pane_id].borrow_mut();
        let prev = p.current_dir();
        if record_history && prev != dir {
            p.current_tab_mut().back.push(prev);
            p.current_tab_mut().forward.clear();
        }
        p.current_tab_mut().dir = dir;
        p.current_tab_mut().filter.clear();
        p.current_tab_mut().recursive = false;
    }
    if ctx.active_pane.get() == pane_id {
        ctx.search_entry.set_text("");
        ctx.btn_recursive.set_active(false);
    }
    reload_pane(ctx, pane_id);
    rebuild_sidebar(ctx);
}

fn navigate_back(ctx: &Rc<AppCtx>, pane_id: usize) {
    let target = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        let cur = p.current_dir();
        let prev = p.current_tab_mut().back.pop();
        if let Some(dest) = prev {
            p.current_tab_mut().forward.push(cur);
            p.current_tab_mut().dir = dest.clone();
            Some(dest)
        } else {
            None
        }
    };
    if target.is_some() {
        reload_pane(ctx, pane_id);
        rebuild_sidebar(ctx);
    }
}

fn navigate_forward(ctx: &Rc<AppCtx>, pane_id: usize) {
    let target = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        let cur = p.current_dir();
        let next = p.current_tab_mut().forward.pop();
        if let Some(dest) = next {
            p.current_tab_mut().back.push(cur);
            p.current_tab_mut().dir = dest.clone();
            Some(dest)
        } else {
            None
        }
    };
    if target.is_some() {
        reload_pane(ctx, pane_id);
        rebuild_sidebar(ctx);
    }
}

fn navigate_up(ctx: &Rc<AppCtx>, pane_id: usize) {
    let cur = ctx.panes[pane_id].borrow().current_dir();
    if let Some(parent) = cur.parent() {
        if parent != cur {
            ctx.panes[pane_id].borrow_mut().pending_select = Some(cur.clone());
            navigate_to(ctx, pane_id, parent.to_path_buf(), true);
        }
    }
}

fn open_new_tab(ctx: &Rc<AppCtx>, pane_id: usize, dir: PathBuf) {
    {
        let mut p = ctx.panes[pane_id].borrow_mut();
        p.tabs.push(TabState::new(dir));
        p.active_tab = p.tabs.len() - 1;
    }
    reload_pane(ctx, pane_id);
}

fn close_active_tab(ctx: &Rc<AppCtx>, pane_id: usize) {
    let should_reload = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        if p.tabs.len() <= 1 {
            false
        } else {
            let idx = p.active_tab;
            p.tabs.remove(idx);
            if p.active_tab >= p.tabs.len() {
                p.active_tab = p.tabs.len() - 1;
            }
            true
        }
    };
    if should_reload {
        reload_pane(ctx, pane_id);
    }
}

fn reload_pane(ctx: &Rc<AppCtx>, pane_id: usize) {
    let (dir, gen_id, show_hidden, sort_key, sort_asc, dirs_first) = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        p.scan_gen = p.scan_gen.wrapping_add(1);
        p.search_cancel.store(true, Ordering::Relaxed);
        p.search_cancel = Arc::new(AtomicBool::new(false));
        let cfg = ctx.cfg.borrow();
        (
            p.current_dir(),
            p.scan_gen,
            cfg.show_hidden,
            cfg.sort_key,
            cfg.sort_asc,
            cfg.dirs_first,
        )
    };

    rebuild_tabs(ctx, pane_id);
    rebuild_breadcrumbs(ctx, pane_id);
    install_dir_monitor(ctx, pane_id, &dir);

    let title_dir = ctx.panes[ctx.active_pane.get()].borrow().current_tab().title();
    ctx.window.set_title(Some(&format!("{title_dir} — Soberano Files")));

    let (tx, rx) = mpsc::channel();
    let dir_bg = dir.clone();
    std::thread::spawn(move || {
        let res = scan_directory(&dir_bg, show_hidden, sort_key, sort_asc, dirs_first);
        let _ = tx.send(res);
    });

    let c = Rc::clone(ctx);
    glib::timeout_add_local(Duration::from_millis(16), move || match rx.try_recv() {
        Ok(res) => {
            if c.panes[pane_id].borrow().scan_gen != gen_id {
                return glib::ControlFlow::Break;
            }
            match res {
                Ok(entries) => {
                    c.panes[pane_id].borrow_mut().all_entries = entries;
                    apply_filter_or_search(&c, pane_id);
                }
                Err(e) => {
                    c.panes[pane_id].borrow_mut().all_entries.clear();
                    populate_pane_store(&c, pane_id, Vec::new(), Some(&format!("Sem acesso: {e}")));
                }
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn apply_filter_or_search(ctx: &Rc<AppCtx>, pane_id: usize) {
    let (query, recursive, dir, show_hidden) = {
        let p = ctx.panes[pane_id].borrow();
        let tab = p.current_tab();
        (
            tab.filter.trim().to_string(),
            tab.recursive,
            tab.dir.clone(),
            ctx.cfg.borrow().show_hidden,
        )
    };

    if query.is_empty() {
        let all = ctx.panes[pane_id].borrow().all_entries.clone();
        populate_pane_store(ctx, pane_id, all, None);
        return;
    }

    if !recursive {
        let ql = query.to_ascii_lowercase();
        let filtered: Vec<FileEntry> = ctx.panes[pane_id]
            .borrow()
            .all_entries
            .iter()
            .filter(|e| e.name.to_ascii_lowercase().contains(&ql))
            .cloned()
            .collect();
        populate_pane_store(ctx, pane_id, filtered, Some("Nenhum item corresponde ao filtro"));
        return;
    }

    // Off-thread cancellable recursive search
    let (gen_id, cancel) = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        p.scan_gen = p.scan_gen.wrapping_add(1);
        p.search_cancel.store(true, Ordering::Relaxed);
        let flag = Arc::new(AtomicBool::new(false));
        p.search_cancel = Arc::clone(&flag);
        (p.scan_gen, flag)
    };

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let hits = search_recursive(&dir, &query, show_hidden, 1000, &cancel);
        let _ = tx.send(hits);
    });

    let c = Rc::clone(ctx);
    glib::timeout_add_local(Duration::from_millis(24), move || match rx.try_recv() {
        Ok(hits) => {
            if c.panes[pane_id].borrow().scan_gen != gen_id {
                return glib::ControlFlow::Break;
            }
            populate_pane_store(&c, pane_id, hits, Some("Nenhum arquivo encontrado nas subpastas"));
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn populate_pane_store(
    ctx: &Rc<AppCtx>,
    pane_id: usize,
    entries: Vec<FileEntry>,
    empty_msg: Option<&str>,
) {
    let is_empty = entries.is_empty();
    let objs: Vec<FileItemObject> = entries.iter().cloned().map(FileItemObject::new).collect();

    // Update Rust state and clone GTK handles, then DROP `borrow_mut` completely
    // before mutating `ListStore` or `MultiSelection` (which fire signals synchronously!).
    let auto_select_studio = {
        let c = ctx.cfg.borrow();
        (c.show_preview || c.layout == FilesLayout::Studio) && ctx.active_pane.get() == pane_id
    };
    let (store, empty_label, view_stack, selection, select_idx) = {
        let mut p = ctx.panes[pane_id].borrow_mut();
        p.visible_entries = entries;
        let pending_sel = p.pending_select.take();
        let select_idx = pending_sel
            .as_ref()
            .and_then(|target| p.visible_entries.iter().position(|e| &e.path == target))
            .or_else(|| {
                if auto_select_studio && !p.visible_entries.is_empty() {
                    p.visible_entries
                        .iter()
                        .position(|e| !e.is_dir && matches!(e.kind, FileKind::Image | FileKind::Code | FileKind::Document))
                        .or_else(|| p.visible_entries.iter().position(|e| !e.is_dir))
                        .or(Some(0))
                } else {
                    None
                }
            });
        (
            p.store.clone(),
            p.empty_label.clone(),
            p.view_stack.clone(),
            p.selection.clone(),
            select_idx,
        )
    };

    store.splice(0, store.n_items(), &objs);

    if is_empty {
        empty_label.set_text(empty_msg.unwrap_or("Pasta vazia"));
        view_stack.set_visible_child_name("empty");
    } else {
        let mode = ctx.cfg.borrow().view_mode;
        view_stack.set_visible_child_name(if mode == ViewMode::Grid { "grid" } else { "list" });
    }

    if let Some(idx) = select_idx {
        selection.select_item(idx as u32, true);
    }

    if ctx.active_pane.get() == pane_id {
        update_statusbar(ctx);
        if ctx.cfg.borrow().show_preview {
            refresh_preview(ctx);
        }
    }
}

fn install_dir_monitor(ctx: &Rc<AppCtx>, pane_id: usize, dir: &Path) {
    let gfile = gio::File::for_path(dir);
    let Ok(mon) = gfile.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    else {
        return;
    };
    let pending = Rc::clone(&ctx.panes[pane_id].borrow().refresh_pending);
    let c = Rc::clone(ctx);
    mon.connect_changed(move |_, _, _, ev| {
        use gio::FileMonitorEvent as E;
        if !matches!(
            ev,
            E::Created | E::Deleted | E::MovedIn | E::MovedOut | E::Renamed | E::ChangesDoneHint
        ) {
            return;
        }
        if pending.replace(true) {
            return;
        }
        let pflag = Rc::clone(&pending);
        let c2 = Rc::clone(&c);
        glib::timeout_add_local_once(Duration::from_millis(160), move || {
            pflag.set(false);
            // Don't blow away an active recursive search on background filesystem noise
            if !c2.panes[pane_id].borrow().current_tab().recursive {
                reload_pane(&c2, pane_id);
            }
        });
    });
    ctx.panes[pane_id].borrow_mut().dir_monitor = Some(mon);
}

fn rebuild_tabs(ctx: &Rc<AppCtx>, pane_id: usize) {
    let (tab_bar, titles, active) = {
        let p = ctx.panes[pane_id].borrow();
        let titles: Vec<String> = p.tabs.iter().map(TabState::title).collect();
        (p.tab_bar.clone(), titles, p.active_tab)
    };
    clear_box(&tab_bar);

    for (idx, title) in titles.iter().enumerate() {
        let tab_group = GtkBox::new(Orientation::Horizontal, 2);
        let btn = Button::with_label(title);
        btn.add_css_class("sf-tab-btn");
        if idx == active {
            btn.add_css_class("sf-tab-active");
        }
        {
            let c = Rc::clone(ctx);
            btn.connect_clicked(move |_| {
                set_active_pane(&c, pane_id);
                c.panes[pane_id].borrow_mut().active_tab = idx;
                reload_pane(&c, pane_id);
            });
        }
        tab_group.append(&btn);

        if titles.len() > 1 {
            let xbtn = Button::builder()
                .icon_name("window-close-symbolic")
                .tooltip_text("Fechar aba (Ctrl+W)")
                .build();
            xbtn.add_css_class("sf-tab-btn");
            let c = Rc::clone(ctx);
            xbtn.connect_clicked(move |_| {
                {
                    let mut p = c.panes[pane_id].borrow_mut();
                    if p.tabs.len() > 1 {
                        p.tabs.remove(idx);
                        if p.active_tab >= p.tabs.len() {
                            p.active_tab = p.tabs.len() - 1;
                        }
                    }
                }
                reload_pane(&c, pane_id);
            });
            tab_group.append(&xbtn);
        }
        tab_bar.append(&tab_group);
    }

    let add_btn = Button::builder()
        .icon_name("tab-new-symbolic")
        .tooltip_text("Nova Aba (Ctrl+T)")
        .build();
    add_btn.add_css_class("sf-tab-btn");
    {
        let c = Rc::clone(ctx);
        add_btn.connect_clicked(move |_| {
            let dir = c.panes[pane_id].borrow().current_dir();
            open_new_tab(&c, pane_id, dir);
        });
    }
    tab_bar.append(&add_btn);
}

fn rebuild_breadcrumbs(ctx: &Rc<AppCtx>, pane_id: usize) {
    let (crumb_box, path_entry, dir) = {
        let p = ctx.panes[pane_id].borrow();
        (p.crumb_box.clone(), p.path_entry.clone(), p.current_dir())
    };
    path_entry.set_text(&dir.to_string_lossy());
    clear_box(&crumb_box);

    let mut acc = PathBuf::new();
    let comps: Vec<PathBuf> = dir
        .components()
        .map(|comp| {
            acc.push(comp.as_os_str());
            acc.clone()
        })
        .collect();

    let total = comps.len();
    for (idx, p) in comps.into_iter().enumerate() {
        let label = p
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("/");
        let btn = Button::with_label(label);
        btn.add_css_class("sf-crumb");
        if idx + 1 == total {
            btn.add_css_class("sf-crumb-current");
        }
        let c = Rc::clone(ctx);
        let dest = p.clone();
        btn.connect_clicked(move |_| {
            set_active_pane(&c, pane_id);
            navigate_to(&c, pane_id, dest.clone(), true);
        });
        crumb_box.append(&btn);
        if idx + 1 < total {
            let sep = Label::new(Some("›"));
            sep.add_css_class("sf-crumb-sep");
            crumb_box.append(&sep);
        }
    }
}

fn rebuild_col_headers(ctx: &Rc<AppCtx>, pane_id: usize) {
    let header = ctx.panes[pane_id].borrow().col_header.clone();
    clear_box(&header);
    let (cur_key, asc) = {
        let cfg = ctx.cfg.borrow();
        (cfg.sort_key, cfg.sort_asc)
    };
    let arrow = if asc { " ▲" } else { " ▼" };

    let cols = [
        (SortKey::Name, true, 0, Align::Start),
        (SortKey::Kind, false, 95, Align::Start),
        (SortKey::Size, false, 88, Align::End),
        (SortKey::Modified, false, 112, Align::End),
    ];
    for (key, expand, width, align) in cols {
        let text = if key == cur_key {
            format!("{}{arrow}", key.label())
        } else {
            key.label().to_string()
        };
        let btn = Button::with_label(&text);
        btn.add_css_class("sf-col-btn");
        btn.set_hexpand(expand);
        if width > 0 {
            btn.set_width_request(width);
        }
        btn.set_halign(if expand { Align::Fill } else { align });
        let c = Rc::clone(ctx);
        btn.connect_clicked(move |_| {
            {
                let mut cfg = c.cfg.borrow_mut();
                if cfg.sort_key == key {
                    cfg.sort_asc = !cfg.sort_asc;
                } else {
                    cfg.sort_key = key;
                    cfg.sort_asc = true;
                }
                let _ = cfg.save();
            }
            for id in 0..2 {
                rebuild_col_headers(&c, id);
                reload_pane(&c, id);
            }
        });
        header.append(&btn);
    }
}

fn rebuild_sidebar(ctx: &Rc<AppCtx>) {
    let active_dir = ctx.panes[ctx.active_pane.get()].borrow().current_dir();

    // 1. Standard XDG places + Trash
    clear_box(&ctx.places_box);
    for pl in standard_places() {
        let btn = make_sidebar_btn(&pl.label, pl.icon, pl.path == active_dir);
        let c = Rc::clone(ctx);
        let dest = pl.path.clone();
        btn.connect_clicked(move |_| {
            navigate_to(&c, c.active_pane.get(), dest.clone(), true);
        });
        ctx.places_box.append(&btn);
    }

    // 2. Bookmarks
    clear_box(&ctx.bookmarks_box);
    let bookmarks = ctx.cfg.borrow().bookmarks.clone();
    if bookmarks.is_empty() {
        let hint = Label::new(Some("Ctrl+D fixa a pasta atual"));
        hint.add_css_class("sf-muted");
        hint.set_halign(Align::Start);
        hint.set_margin_start(8);
        ctx.bookmarks_box.append(&hint);
    } else {
        for bm in bookmarks {
            let row = GtkBox::new(Orientation::Horizontal, 2);
            let btn = make_sidebar_btn(&bm.label, "starred-symbolic", bm.path == active_dir);
            btn.set_hexpand(true);
            let c = Rc::clone(ctx);
            let dest = bm.path.clone();
            btn.connect_clicked(move |_| {
                navigate_to(&c, c.active_pane.get(), dest.clone(), true);
            });
            let rm = Button::builder()
                .icon_name("window-close-symbolic")
                .tooltip_text("Remover favorito")
                .build();
            rm.add_css_class("sf-place-btn");
            let c2 = Rc::clone(ctx);
            let rm_path = bm.path.clone();
            rm.connect_clicked(move |_| {
                c2.cfg.borrow_mut().toggle_bookmark(&rm_path);
                let _ = c2.cfg.borrow().save();
                rebuild_sidebar(&c2);
            });
            row.append(&btn);
            row.append(&rm);
            ctx.bookmarks_box.append(&row);
        }
    }

    // 3. Mounted Drives / GVFS / USB
    clear_box(&ctx.mounts_box);
    for m in list_mounts() {
        let card = GtkBox::new(Orientation::Vertical, 2);
        let top = GtkBox::new(Orientation::Horizontal, 2);
        let btn = make_sidebar_btn(&m.name, &m.icon, m.root == active_dir);
        btn.set_hexpand(true);
        let c = Rc::clone(ctx);
        let dest = m.root.clone();
        btn.connect_clicked(move |_| {
            navigate_to(&c, c.active_pane.get(), dest.clone(), true);
        });
        top.append(&btn);

        if m.can_unmount {
            if let Some(mobj) = m.mount_obj.clone() {
                let eject = Button::builder()
                    .icon_name("media-eject-symbolic")
                    .tooltip_text("Ejetar / Desmontar com segurança")
                    .build();
                eject.add_css_class("sf-place-btn");
                let c2 = Rc::clone(ctx);
                eject.connect_clicked(move |_| {
                    let c3 = Rc::clone(&c2);
                    unmount_drive(&mobj, move |res| match res {
                        Ok(()) => {
                            set_toast(&c3, "Volume desmontado com segurança");
                            rebuild_sidebar(&c3);
                        }
                        Err(e) => set_toast(&c3, &format!("Falha ao desmontar: {e}")),
                    });
                });
                top.append(&eject);
            }
        }
        card.append(&top);

        if let Some(sp) = m.space {
            let bar = ProgressBar::new();
            bar.add_css_class("sf-drive-bar");
            bar.set_fraction(sp.used_fraction());
            bar.set_margin_start(8);
            bar.set_margin_end(8);
            bar.set_tooltip_text(Some(&format!(
                "{} livres de {}",
                human_size(sp.free_bytes),
                human_size(sp.total_bytes)
            )));
            card.append(&bar);
        }
        ctx.mounts_box.append(&card);
    }
}

fn make_sidebar_btn(label: &str, icon_name: &str, active: bool) -> Button {
    let b = Button::new();
    b.add_css_class("sf-place-btn");
    if active {
        b.add_css_class("sf-place-active");
    }
    let inner = GtkBox::new(Orientation::Horizontal, 8);
    let ic = Image::from_icon_name(icon_name);
    ic.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    lbl.set_hexpand(true);
    inner.append(&ic);
    inner.append(&lbl);
    b.set_child(Some(&inner));
    b
}

fn activate_item_at(ctx: &Rc<AppCtx>, pane_id: usize, pos: u32) {
    let entry = ctx.panes[pane_id]
        .borrow()
        .store
        .item(pos)
        .and_downcast::<FileItemObject>()
        .and_then(|o| o.entry());
    let Some(entry) = entry else { return };
    if entry.is_dir {
        navigate_to(ctx, pane_id, entry.path, true);
    } else if let Err(e) = open_with_default(&entry.path) {
        set_toast(ctx, &e);
    }
}

fn update_statusbar(ctx: &Rc<AppCtx>) {
    let pid = ctx.active_pane.get();
    let (total_items, selected, dir) = {
        let p = ctx.panes[pid].borrow();
        (p.visible_entries.len(), p.selected_entries(), p.current_dir())
    };
    let left = if selected.is_empty() {
        format!("{total_items} item(ns)")
    } else {
        let sel_bytes: u64 = selected.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        if sel_bytes > 0 {
            format!(
                "{total_items} item(ns) • {} selecionado(s) ({})",
                selected.len(),
                human_size(sel_bytes)
            )
        } else {
            format!("{total_items} item(ns) • {} selecionado(s)", selected.len())
        }
    };
    ctx.status_left.set_text(&left);

    if let Some(sp) = disk_space(&dir) {
        ctx.status_right.set_text(&format!(
            "Livre: {} / {}",
            human_size(sp.free_bytes),
            human_size(sp.total_bytes)
        ));
    } else {
        ctx.status_right.set_text("");
    }
}

fn set_toast(ctx: &Rc<AppCtx>, msg: &str) {
    ctx.status_mid.set_text(msg);
    let lbl = ctx.status_mid.clone();
    let expected = msg.to_string();
    glib::timeout_add_local_once(Duration::from_secs(4), move || {
        if lbl.text().as_str() == expected {
            lbl.set_text("");
        }
    });
}

fn refresh_preview(ctx: &Rc<AppCtx>) {
    let pid = ctx.active_pane.get();
    let sel = ctx.panes[pid].borrow().selected_entries();
    clear_box(&ctx.preview_content);

    let Some(entry) = sel.first().cloned() else {
        let empty = Label::new(Some("Selecione um arquivo ou pasta para inspecionar."));
        empty.add_css_class("sf-muted");
        empty.set_wrap(true);
        ctx.preview_content.append(&empty);
        return;
    };

    let gen = ctx.preview_gen.get().wrapping_add(1);
    ctx.preview_gen.set(gen);

    let loading = Label::new(Some(&format!("Carregando preview de {}...", entry.name)));
    loading.add_css_class("sf-muted");
    loading.set_wrap(true);
    ctx.preview_content.append(&loading);

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let payload = build_preview_payload(&entry);
        let _ = tx.send(payload);
    });

    let c = Rc::clone(ctx);
    glib::timeout_add_local(Duration::from_millis(16), move || match rx.try_recv() {
        Ok(payload) => {
            if c.preview_gen.get() == gen {
                render_preview_payload(&c, payload);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn render_preview_payload(ctx: &Rc<AppCtx>, p: PreviewPayload) {
    clear_box(&ctx.preview_content);

    let title = Label::new(Some(&p.title));
    title.add_css_class("sf-brand");
    title.set_halign(Align::Start);
    title.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    title.set_tooltip_text(Some(&p.title));
    ctx.preview_content.append(&title);

    let kind_pill = Label::new(Some(&p.kind_label));
    kind_pill.add_css_class("sf-pill");
    kind_pill.set_halign(Align::Start);
    ctx.preview_content.append(&kind_pill);

    match p.body {
        PreviewBody::Image {
            image,
            orig_w,
            orig_h,
        } => {
            let tex = image.into_texture();
            let pic = Picture::for_paintable(&tex);
            pic.set_content_fit(ContentFit::Contain);
            pic.set_size_request(260, 220);
            ctx.preview_content.append(&pic);
            let dim = Label::new(Some(&format!("Resolução: {orig_w} × {orig_h} px")));
            dim.add_css_class("sf-muted");
            dim.set_halign(Align::Start);
            ctx.preview_content.append(&dim);
        }
        PreviewBody::Text(text) => {
            let tv = TextView::new();
            tv.add_css_class("sf-preview-text");
            tv.set_editable(false);
            tv.set_cursor_visible(false);
            tv.set_wrap_mode(WrapMode::WordChar);
            tv.buffer().set_text(&text);
            let sc = ScrolledWindow::builder()
                .height_request(280)
                .child(&tv)
                .build();
            ctx.preview_content.append(&sc);
        }
        PreviewBody::Directory {
            dirs,
            files,
            immediate_bytes,
        } => {
            let card = GtkBox::new(Orientation::Vertical, 4);
            card.add_css_class("sf-card");
            let l1 = Label::new(Some(&format!("{dirs} subpasta(s) • {files} arquivo(s)")));
            l1.set_halign(Align::Start);
            let l2 = Label::new(Some(&format!(
                "Conteúdo direto: {}",
                human_size(immediate_bytes)
            )));
            l2.add_css_class("sf-muted");
            l2.set_halign(Align::Start);
            card.append(&l1);
            card.append(&l2);
            ctx.preview_content.append(&card);
        }
        PreviewBody::ArchiveList(items) => {
            let hdr = Label::new(Some(&format!("Conteúdo (primeiros {} itens):", items.len())));
            hdr.add_css_class("sf-muted");
            hdr.set_halign(Align::Start);
            ctx.preview_content.append(&hdr);
            let tv = TextView::new();
            tv.add_css_class("sf-preview-text");
            tv.set_editable(false);
            tv.set_cursor_visible(false);
            tv.buffer().set_text(&items.join("\n"));
            let sc = ScrolledWindow::builder()
                .height_request(220)
                .child(&tv)
                .build();
            ctx.preview_content.append(&sc);
        }
        PreviewBody::MetadataOnly => {}
    }

    let meta_card = GtkBox::new(Orientation::Vertical, 4);
    meta_card.add_css_class("sf-card");
    for (k, v) in [
        ("Tamanho", p.size_label),
        ("Modificado", p.modified_label),
        ("Permissões", p.perms_label),
    ] {
        let row = GtkBox::new(Orientation::Horizontal, 6);
        let kl = Label::new(Some(k));
        kl.add_css_class("sf-muted");
        kl.set_halign(Align::Start);
        kl.set_hexpand(true);
        let vl = Label::new(Some(&v));
        vl.add_css_class("sf-mono");
        vl.set_halign(Align::End);
        row.append(&kl);
        row.append(&vl);
        meta_card.append(&row);
    }
    if let Some(tgt) = p.symlink_target {
        let l = Label::new(Some(&format!("Alvo symlink: {tgt}")));
        l.add_css_class("sf-muted");
        l.set_wrap(true);
        l.set_halign(Align::Start);
        meta_card.append(&l);
    }
    ctx.preview_content.append(&meta_card);
}

fn show_context_menu(ctx: &Rc<AppCtx>, pane_id: usize, anchor: &Widget, x: f64, y: f64) {
    let selected = ctx.panes[pane_id].borrow().selected_entries();
    let cur_dir = ctx.panes[pane_id].borrow().current_dir();
    let has_clip = ctx.clipboard.borrow().is_some();

    let pop = Popover::new();
    pop.set_parent(anchor);
    pop.set_has_arrow(false);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

    let menu = GtkBox::new(Orientation::Vertical, 2);
    menu.set_width_request(220);

    let add_item = |label: &str, danger: bool, pop_ref: &Popover, cb: Box<dyn Fn()>| {
        let b = Button::with_label(label);
        b.add_css_class("sf-menu-item");
        if danger {
            b.add_css_class("sf-menu-danger");
        }
        if let Some(l) = b.child().and_downcast::<Label>() {
            l.set_halign(Align::Start);
        }
        let p = pop_ref.clone();
        b.connect_clicked(move |_| {
            p.popdown();
            cb();
        });
        menu.append(&b);
    };

    if let Some(first) = selected.first().cloned() {
        let c = Rc::clone(ctx);
        let f1 = first.clone();
        add_item("Abrir", false, &pop, Box::new(move || {
            if f1.is_dir {
                navigate_to(&c, pane_id, f1.path.clone(), true);
            } else if let Err(e) = open_with_default(&f1.path) {
                set_toast(&c, &e);
            }
        }));

        if first.is_dir {
            let c = Rc::clone(ctx);
            let dir_p = first.path.clone();
            add_item("Abrir em nova aba", false, &pop, Box::new(move || {
                open_new_tab(&c, pane_id, dir_p.clone());
            }));
        } else {
            let apps = apps_for_path(&first.path);
            if !apps.is_empty() {
                let c = Rc::clone(ctx);
                let fp = first.path.clone();
                add_item("Abrir com...", false, &pop, Box::new(move || {
                    show_open_with_dialog(&c, &fp, apps.clone());
                }));
            }
        }
        menu.append(&Separator::new(Orientation::Horizontal));
    }

    {
        let c = Rc::clone(ctx);
        add_item("Nova Pasta (Ctrl+Shift+N)", false, &pop, Box::new(move || {
            prompt_new_folder(&c, pane_id);
        }));
    }
    {
        let c = Rc::clone(ctx);
        add_item("Novo Arquivo Vazio", false, &pop, Box::new(move || {
            prompt_new_file(&c, pane_id);
        }));
    }
    {
        let c = Rc::clone(ctx);
        let target_dir = selected
            .first()
            .filter(|e| e.is_dir)
            .map(|e| e.path.clone())
            .unwrap_or_else(|| cur_dir.clone());
        add_item("Abrir no Terminal (F4)", false, &pop, Box::new(move || {
            let pref = c.cfg.borrow().terminal_cmd.clone();
            if let Err(e) = open_terminal_in(&target_dir, &pref) {
                set_toast(&c, &e);
            }
        }));
    }

    menu.append(&Separator::new(Orientation::Horizontal));

    if !selected.is_empty() {
        let c = Rc::clone(ctx);
        add_item("Recortar (Ctrl+X)", false, &pop, Box::new(move || {
            copy_or_cut_selected(&c, pane_id, ClipOp::Cut);
        }));
        let c = Rc::clone(ctx);
        add_item("Copiar (Ctrl+C)", false, &pop, Box::new(move || {
            copy_or_cut_selected(&c, pane_id, ClipOp::Copy);
        }));
    }
    if has_clip {
        let c = Rc::clone(ctx);
        add_item("Colar aqui (Ctrl+V)", false, &pop, Box::new(move || {
            paste_into_pane(&c, pane_id);
        }));
    }

    if let Some(first) = selected.first().cloned() {
        if selected.len() == 1 {
            let c = Rc::clone(ctx);
            add_item("Renomear (F2)", false, &pop, Box::new(move || {
                prompt_rename_selected(&c, pane_id);
            }));
        }
        let c = Rc::clone(ctx);
        let copy_path = first.path.to_string_lossy().into_owned();
        add_item("Copiar caminho", false, &pop, Box::new(move || {
            if let Some(disp) = gdk::Display::default() {
                disp.clipboard().set_text(&copy_path);
                set_toast(&c, "Caminho copiado");
            }
        }));

        if selected.len() == 1 && first.is_archive() {
            let c = Rc::clone(ctx);
            let arc = first.path.clone();
            let dest = cur_dir.clone();
            add_item("Extrair aqui (subpasta segura)", false, &pop, Box::new(move || {
                run_extract_op(&c, arc.clone(), dest.clone());
            }));
        }

        let c_zip = Rc::clone(ctx);
        let srcs_zip: Vec<PathBuf> = selected.iter().map(|e| e.path.clone()).collect();
        let base_zip = cur_dir.clone();
        let stem = first.name.clone();
        add_item("Compactar em .zip", false, &pop, Box::new(move || {
            run_compress_op(&c_zip, srcs_zip.clone(), base_zip.clone(), format!("{stem}.zip"));
        }));

        let c_zst = Rc::clone(ctx);
        let srcs_zst: Vec<PathBuf> = selected.iter().map(|e| e.path.clone()).collect();
        let base_zst = cur_dir.clone();
        let stem2 = first.name.clone();
        add_item("Compactar em .tar.zst", false, &pop, Box::new(move || {
            run_compress_op(&c_zst, srcs_zst.clone(), base_zst.clone(), format!("{stem2}.tar.zst"));
        }));

        menu.append(&Separator::new(Orientation::Horizontal));

        let c_tr = Rc::clone(ctx);
        add_item("Mover para Lixeira (Del)", true, &pop, Box::new(move || {
            trash_selected(&c_tr, pane_id);
        }));
        let c_rm = Rc::clone(ctx);
        add_item("Excluir Permanentemente (Shift+Del)", true, &pop, Box::new(move || {
            confirm_permanent_delete(&c_rm, pane_id);
        }));

        menu.append(&Separator::new(Orientation::Horizontal));
        let c_prop = Rc::clone(ctx);
        add_item("Propriedades & Permissões", false, &pop, Box::new(move || {
            show_properties_dialog(&c_prop, &first);
        }));
    }

    pop.set_child(Some(&menu));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

fn copy_or_cut_selected(ctx: &Rc<AppCtx>, pane_id: usize, op: ClipOp) {
    let paths = ctx.panes[pane_id].borrow().selected_paths();
    if paths.is_empty() {
        return;
    }
    let count = paths.len();
    *ctx.clipboard.borrow_mut() = Some(FileClipboard {
        op,
        paths: paths.clone(),
    });

    // Export to native Wayland clipboard (text/uri-list) for interoperability
    if let Some(disp) = gdk::Display::default() {
        let uris: String = paths
            .iter()
            .map(|p| format!("{}\r\n", gio::File::for_path(p).uri()))
            .collect();
        let gnome_prefix = if op == ClipOp::Cut { "cut\n" } else { "copy\n" };
        let gnome_payload = format!(
            "{gnome_prefix}{}",
            paths
                .iter()
                .map(|p| gio::File::for_path(p).uri().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        );
        let p_uri = gdk::ContentProvider::for_bytes("text/uri-list", &glib::Bytes::from(uris.as_bytes()));
        let p_gnome = gdk::ContentProvider::for_bytes(
            "x-special/gnome-copied-files",
            &glib::Bytes::from(gnome_payload.as_bytes()),
        );
        let union = gdk::ContentProvider::new_union(&[p_uri, p_gnome]);
        let _ = disp.clipboard().set_content(Some(&union));
    }

    set_toast(
        ctx,
        &format!(
            "{} {count} item(ns)",
            if op == ClipOp::Cut {
                "Recortado(s):"
            } else {
                "Copiado(s):"
            }
        ),
    );
}

fn paste_into_pane(ctx: &Rc<AppCtx>, pane_id: usize) {
    let dest_dir = ctx.panes[pane_id].borrow().current_dir();
    let clip = ctx.clipboard.borrow().clone();
    if let Some(clip) = clip {
        let is_move = clip.op == ClipOp::Cut;
        if is_move {
            *ctx.clipboard.borrow_mut() = None;
        }
        run_transfer_op(ctx, clip.paths, dest_dir, is_move);
    } else {
        set_toast(ctx, "Área de transferência vazia");
    }
}

fn run_transfer_op(ctx: &Rc<AppCtx>, sources: Vec<PathBuf>, dest_dir: PathBuf, is_move: bool) {
    if ctx.op_cancel.borrow().is_some() {
        set_toast(ctx, "Aguarde a operação atual terminar");
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *ctx.op_cancel.borrow_mut() = Some(Arc::clone(&cancel));
    ctx.progress_box.set_visible(true);
    ctx.progress_bar.set_fraction(0.0);
    ctx.progress_label.set_text(if is_move {
        "Movendo itens..."
    } else {
        "Copiando itens..."
    });

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let tx_p = tx.clone();
        if is_move {
            match move_entries(&sources, &dest_dir, ConflictPolicy::AutoRename, &cancel, |p| {
                let _ = tx_p.send(OpWorkerMsg::Progress(p));
            }) {
                Ok(pairs) => {
                    let n = pairs.len();
                    let _ = tx.send(OpWorkerMsg::Finished {
                        summary: format!("{n} item(ns) movido(s) — Ctrl+Z desfaz"),
                        undo: if pairs.is_empty() {
                            None
                        } else {
                            Some(UndoAction::Moves(pairs))
                        },
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = tx.send(OpWorkerMsg::Finished {
                        summary: e,
                        undo: None,
                        is_error: true,
                    });
                }
            }
        } else {
            match copy_entries(&sources, &dest_dir, ConflictPolicy::AutoRename, &cancel, |p| {
                let _ = tx_p.send(OpWorkerMsg::Progress(p));
            }) {
                Ok(created) => {
                    let _ = tx.send(OpWorkerMsg::Finished {
                        summary: format!("{} item(ns) copiado(s)", created.len()),
                        undo: None,
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = tx.send(OpWorkerMsg::Finished {
                        summary: e,
                        undo: None,
                        is_error: true,
                    });
                }
            }
        }
    });

    poll_worker(ctx, rx);
}

fn run_extract_op(ctx: &Rc<AppCtx>, archive: PathBuf, dest_dir: PathBuf) {
    if ctx.op_cancel.borrow().is_some() {
        set_toast(ctx, "Aguarde a operação atual terminar");
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *ctx.op_cancel.borrow_mut() = Some(cancel);
    ctx.progress_box.set_visible(true);
    ctx.progress_bar.pulse();
    ctx.progress_label.set_text(&format!(
        "Extraindo {}...",
        archive.file_name().unwrap_or_default().to_string_lossy()
    ));

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let msg = match extract_archive(&archive, &dest_dir) {
            Ok(out_dir) => OpWorkerMsg::Finished {
                summary: format!(
                    "Extraído em {}",
                    out_dir.file_name().unwrap_or_default().to_string_lossy()
                ),
                undo: None,
                is_error: false,
            },
            Err(e) => OpWorkerMsg::Finished {
                summary: e,
                undo: None,
                is_error: true,
            },
        };
        let _ = tx.send(msg);
    });
    poll_worker(ctx, rx);
}

fn run_compress_op(ctx: &Rc<AppCtx>, sources: Vec<PathBuf>, base_dir: PathBuf, name: String) {
    if ctx.op_cancel.borrow().is_some() {
        set_toast(ctx, "Aguarde a operação atual terminar");
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *ctx.op_cancel.borrow_mut() = Some(cancel);
    ctx.progress_box.set_visible(true);
    ctx.progress_bar.pulse();
    ctx.progress_label.set_text(&format!("Compactando {name}..."));

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let msg = match compress_paths(&sources, &base_dir, &name) {
            Ok(arc) => OpWorkerMsg::Finished {
                summary: format!(
                    "Criado {}",
                    arc.file_name().unwrap_or_default().to_string_lossy()
                ),
                undo: None,
                is_error: false,
            },
            Err(e) => OpWorkerMsg::Finished {
                summary: e,
                undo: None,
                is_error: true,
            },
        };
        let _ = tx.send(msg);
    });
    poll_worker(ctx, rx);
}

fn poll_worker(ctx: &Rc<AppCtx>, rx: mpsc::Receiver<OpWorkerMsg>) {
    let c = Rc::clone(ctx);
    glib::timeout_add_local(Duration::from_millis(32), move || {
        let mut latest_prog = None;
        let mut finished = None;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                OpWorkerMsg::Progress(p) => latest_prog = Some(p),
                OpWorkerMsg::Finished {
                    summary,
                    undo,
                    is_error,
                } => {
                    finished = Some((summary, undo, is_error));
                    break;
                }
            }
        }
        if let Some(p) = latest_prog {
            let frac = if p.total_bytes > 0 {
                (p.done_bytes as f64 / p.total_bytes as f64).clamp(0.0, 1.0)
            } else if p.total_items > 0 {
                (p.done_items as f64 / p.total_items as f64).clamp(0.0, 1.0)
            } else {
                0.5
            };
            c.progress_bar.set_fraction(frac);
            c.progress_label.set_text(&format!(
                "{} ({}/{}) • {}",
                p.current_item,
                p.done_items,
                p.total_items,
                human_size(p.done_bytes)
            ));
        }
        if let Some((summary, undo, _is_error)) = finished {
            c.progress_box.set_visible(false);
            *c.op_cancel.borrow_mut() = None;
            if let Some(u) = undo {
                c.undo_stack.borrow_mut().push(u);
            }
            set_toast(&c, &summary);
            reload_pane(&c, 0);
            if c.cfg.borrow().dual_pane {
                reload_pane(&c, 1);
            }
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn trash_selected(ctx: &Rc<AppCtx>, pane_id: usize) {
    let paths = ctx.panes[pane_id].borrow().selected_paths();
    if paths.is_empty() {
        return;
    }
    match trash_paths(&paths) {
        Ok(n) => {
            set_toast(ctx, &format!("{n} item(ns) enviado(s) para a Lixeira"));
            reload_pane(ctx, pane_id);
        }
        Err(e) => set_toast(ctx, &format!("Erro na Lixeira: {e}")),
    }
}

fn confirm_permanent_delete(ctx: &Rc<AppCtx>, pane_id: usize) {
    let paths = ctx.panes[pane_id].borrow().selected_paths();
    if paths.is_empty() {
        return;
    }
    let dlg = gtk4::Window::builder()
        .transient_for(&ctx.window)
        .modal(true)
        .title("Excluir Permanentemente")
        .default_width(420)
        .resizable(false)
        .build();
    dlg.add_css_class("sf-window");

    let box_v = GtkBox::new(Orientation::Vertical, 12);
    box_v.add_css_class("sf-card");
    box_v.set_margin_top(14);
    box_v.set_margin_bottom(14);
    box_v.set_margin_start(14);
    box_v.set_margin_end(14);

    let msg = if paths.len() == 1 {
        format!(
            "Excluir permanentemente '{}'? Esta ação não pode ser desfeita.",
            paths[0].file_name().unwrap_or_default().to_string_lossy()
        )
    } else {
        format!(
            "Excluir permanentemente {} itens? Esta ação não pode ser desfeita.",
            paths.len()
        )
    };
    let lbl = Label::new(Some(&msg));
    lbl.set_wrap(true);
    lbl.set_halign(Align::Start);

    let btns = GtkBox::new(Orientation::Horizontal, 8);
    btns.set_halign(Align::End);
    let cancel_b = Button::with_label("Cancelar");
    cancel_b.add_css_class("sf-tool-btn");
    let del_b = Button::with_label("Excluir de vez");
    del_b.add_css_class("sf-danger-btn");

    let d1 = dlg.clone();
    cancel_b.connect_clicked(move |_| d1.close());
    let d2 = dlg.clone();
    let c = Rc::clone(ctx);
    del_b.connect_clicked(move |_| {
        d2.close();
        match delete_permanent(&paths) {
            Ok(n) => {
                set_toast(&c, &format!("{n} item(ns) excluído(s) permanentemente"));
                reload_pane(&c, pane_id);
            }
            Err(e) => set_toast(&c, &e),
        }
    });

    btns.append(&cancel_b);
    btns.append(&del_b);
    box_v.append(&lbl);
    box_v.append(&btns);
    dlg.set_child(Some(&box_v));
    dlg.present();
}

fn perform_undo(ctx: &Rc<AppCtx>) {
    let Some(act) = ctx.undo_stack.borrow_mut().pop() else {
        set_toast(ctx, "Nada para desfazer");
        return;
    };
    match undo_action(&act) {
        Ok(n) => {
            set_toast(ctx, &format!("Desfeito ({n} item(ns) restaurado(s))"));
            reload_pane(ctx, 0);
            if ctx.cfg.borrow().dual_pane {
                reload_pane(ctx, 1);
            }
        }
        Err(e) => set_toast(ctx, &e),
    }
}

fn prompt_input_dialog(
    ctx: &Rc<AppCtx>,
    title: &str,
    placeholder: &str,
    initial: &str,
    confirm_label: &str,
    on_submit: impl Fn(String) + 'static,
) {
    let dlg = gtk4::Window::builder()
        .transient_for(&ctx.window)
        .modal(true)
        .title(title)
        .default_width(400)
        .resizable(false)
        .build();
    dlg.add_css_class("sf-window");

    let box_v = GtkBox::new(Orientation::Vertical, 12);
    box_v.add_css_class("sf-card");
    box_v.set_margin_top(14);
    box_v.set_margin_bottom(14);
    box_v.set_margin_start(14);
    box_v.set_margin_end(14);

    let entry = Entry::new();
    entry.add_css_class("sf-input");
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(initial);

    let btns = GtkBox::new(Orientation::Horizontal, 8);
    btns.set_halign(Align::End);
    let cancel_b = Button::with_label("Cancelar");
    cancel_b.add_css_class("sf-tool-btn");
    let ok_b = Button::with_label(confirm_label);
    ok_b.add_css_class("sf-primary-btn");

    let cb = Rc::new(on_submit);
    {
        let d = dlg.clone();
        cancel_b.connect_clicked(move |_| d.close());
    }
    {
        let d = dlg.clone();
        let e = entry.clone();
        let f = Rc::clone(&cb);
        ok_b.connect_clicked(move |_| {
            let txt = e.text().to_string();
            d.close();
            f(txt);
        });
    }
    {
        let d = dlg.clone();
        let f = Rc::clone(&cb);
        entry.connect_activate(move |e| {
            let txt = e.text().to_string();
            d.close();
            f(txt);
        });
    }

    let key = EventControllerKey::new();
    let d_esc = dlg.clone();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gdk::Key::Escape {
            d_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    dlg.add_controller(key);

    btns.append(&cancel_b);
    btns.append(&ok_b);
    box_v.append(&entry);
    box_v.append(&btns);
    dlg.set_child(Some(&box_v));
    dlg.present();
    entry.grab_focus();
    entry.select_region(0, -1);
}

fn prompt_new_folder(ctx: &Rc<AppCtx>, pane_id: usize) {
    let dir = ctx.panes[pane_id].borrow().current_dir();
    let c = Rc::clone(ctx);
    prompt_input_dialog(ctx, "Nova Pasta", "Nome da pasta...", "", "Criar", move |name| {
        match create_dir(&dir, &name) {
            Ok(p) => {
                c.panes[pane_id].borrow_mut().pending_select = Some(p);
                reload_pane(&c, pane_id);
            }
            Err(e) => set_toast(&c, &e),
        }
    });
}

fn prompt_new_file(ctx: &Rc<AppCtx>, pane_id: usize) {
    let dir = ctx.panes[pane_id].borrow().current_dir();
    let c = Rc::clone(ctx);
    prompt_input_dialog(ctx, "Novo Arquivo", "Nome do arquivo...", "", "Criar", move |name| {
        match create_empty_file(&dir, &name) {
            Ok(p) => {
                c.panes[pane_id].borrow_mut().pending_select = Some(p);
                reload_pane(&c, pane_id);
            }
            Err(e) => set_toast(&c, &e),
        }
    });
}

fn prompt_rename_selected(ctx: &Rc<AppCtx>, pane_id: usize) {
    let sel = ctx.panes[pane_id].borrow().selected_entries();
    let Some(first) = sel.first().cloned() else {
        return;
    };
    let c = Rc::clone(ctx);
    let src = first.path.clone();
    prompt_input_dialog(ctx, "Renomear", "Novo nome...", &first.name, "Renomear", move |name| {
        match rename_entry(&src, &name) {
            Ok(dst) => {
                if dst != src {
                    c.undo_stack
                        .borrow_mut()
                        .push(UndoAction::Moves(vec![(src.clone(), dst.clone())]));
                }
                c.panes[pane_id].borrow_mut().pending_select = Some(dst);
                reload_pane(&c, pane_id);
            }
            Err(e) => set_toast(&c, &e),
        }
    });
}

fn show_open_with_dialog(ctx: &Rc<AppCtx>, path: &Path, apps: Vec<gio::AppInfo>) {
    let dlg = gtk4::Window::builder()
        .transient_for(&ctx.window)
        .modal(true)
        .title("Abrir com...")
        .default_width(340)
        .resizable(false)
        .build();
    dlg.add_css_class("sf-window");

    let box_v = GtkBox::new(Orientation::Vertical, 6);
    box_v.add_css_class("sf-card");
    box_v.set_margin_top(12);
    box_v.set_margin_bottom(12);
    box_v.set_margin_start(12);
    box_v.set_margin_end(12);

    for app in apps {
        let btn = Button::with_label(&app.name());
        btn.add_css_class("sf-menu-item");
        let c = Rc::clone(ctx);
        let p = path.to_path_buf();
        let d = dlg.clone();
        btn.connect_clicked(move |_| {
            d.close();
            if let Err(e) = open_with_app(&p, &app) {
                set_toast(&c, &e);
            }
        });
        box_v.append(&btn);
    }

    dlg.set_child(Some(&box_v));
    dlg.present();
}

fn show_properties_dialog(ctx: &Rc<AppCtx>, entry: &FileEntry) {
    let dlg = gtk4::Window::builder()
        .transient_for(&ctx.window)
        .modal(true)
        .title(&format!("Propriedades — {}", entry.name))
        .default_width(440)
        .resizable(false)
        .build();
    dlg.add_css_class("sf-window");

    let box_v = GtkBox::new(Orientation::Vertical, 10);
    box_v.add_css_class("sf-card");
    box_v.set_margin_top(14);
    box_v.set_margin_bottom(14);
    box_v.set_margin_start(14);
    box_v.set_margin_end(14);

    let rows = [
        ("Nome", entry.name.clone()),
        ("Caminho", entry.path.display().to_string()),
        ("Tipo", entry.kind.label().to_string()),
        (
            "Tamanho",
            if entry.is_dir {
                "Diretório".to_string()
            } else {
                format!("{} ({} bytes)", human_size(entry.size), entry.size)
            },
        ),
        ("Modificado", format_mtime(entry.modified_secs)),
        ("Permissões", format_permissions(entry.mode)),
    ];
    for (k, v) in rows {
        let r = GtkBox::new(Orientation::Horizontal, 10);
        let kl = Label::new(Some(k));
        kl.add_css_class("sf-muted");
        kl.set_width_request(100);
        kl.set_halign(Align::Start);
        let vl = Label::new(Some(&v));
        vl.add_css_class("sf-mono");
        vl.set_selectable(true);
        vl.set_wrap(true);
        vl.set_halign(Align::Start);
        r.append(&kl);
        r.append(&vl);
        box_v.append(&r);
    }

    if !entry.is_dir && !entry.is_symlink {
        let chk_exec = CheckButton::with_label("Permitir execução como programa (chmod +x)");
        chk_exec.set_active((entry.mode & 0o111) != 0);
        let p = entry.path.clone();
        let c = Rc::clone(ctx);
        chk_exec.connect_toggled(move |b| match set_executable(&p, b.is_active()) {
            Ok(()) => {
                set_toast(&c, "Permissões atualizadas");
                reload_pane(&c, c.active_pane.get());
            }
            Err(e) => set_toast(&c, &e),
        });
        box_v.append(&chk_exec);
    }

    let close_b = Button::with_label("Fechar");
    close_b.add_css_class("sf-primary-btn");
    close_b.set_halign(Align::End);
    let d = dlg.clone();
    close_b.connect_clicked(move |_| d.close());
    box_v.append(&close_b);

    dlg.set_child(Some(&box_v));
    dlg.present();
}

fn build_style_popover(ctx: &Rc<AppCtx>, btn: &MenuButton) {
    let pop = Popover::new();
    let v = GtkBox::new(Orientation::Vertical, 10);
    v.set_width_request(336);
    v.set_margin_top(10);
    v.set_margin_bottom(10);
    v.set_margin_start(10);
    v.set_margin_end(10);

    // Header + 1-click reset to system theme
    let hdr_row = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Aparência"));
    title.add_css_class("sf-brand");
    title.set_halign(Align::Start);
    title.set_hexpand(true);
    let btn_sys = Button::with_label("Usar tema do sistema");
    btn_sys.add_css_class("sf-tool-btn");
    hdr_row.append(&title);
    hdr_row.append(&btn_sys);
    v.append(&hdr_row);

    v.append(&Separator::new(Orientation::Horizontal));

    // Clean wrapped layout chips (zero horizontal scrollbar!)
    let l_hdr = Label::new(Some("Layout"));
    l_hdr.add_css_class("sf-muted");
    l_hdr.set_halign(Align::Start);
    v.append(&l_hdr);

    let l_flow = gtk4::FlowBox::new();
    l_flow.set_selection_mode(gtk4::SelectionMode::None);
    l_flow.set_max_children_per_line(3);
    l_flow.set_min_children_per_line(3);
    l_flow.set_homogeneous(true);
    l_flow.set_column_spacing(6);
    l_flow.set_row_spacing(6);
    let l_btns: Rc<RefCell<Vec<(FilesLayout, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    // Clean 3x3 style/material grid (zero horizontal scrollbar!)
    let m_hdr = Label::new(Some("Estilo visual (cores do seu wallpaper)"));
    m_hdr.add_css_class("sf-muted");
    m_hdr.set_halign(Align::Start);
    v.append(&l_flow);
    v.append(&m_hdr);

    let m_flow = gtk4::FlowBox::new();
    m_flow.set_selection_mode(gtk4::SelectionMode::None);
    m_flow.set_max_children_per_line(3);
    m_flow.set_min_children_per_line(3);
    m_flow.set_homogeneous(true);
    m_flow.set_column_spacing(6);
    m_flow.set_row_spacing(6);
    let m_btns: Rc<RefCell<Vec<(FilesMaterial, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    v.append(&m_flow);

    // Opacity row with live % pill
    let op_row = GtkBox::new(Orientation::Horizontal, 8);
    let op_hdr = Label::new(Some("Opacidade da janela"));
    op_hdr.add_css_class("sf-muted");
    op_hdr.set_halign(Align::Start);
    op_hdr.set_hexpand(true);
    let op_val_lbl = Label::new(Some(&format!("{}%", ctx.cfg.borrow().surface_opacity)));
    op_val_lbl.add_css_class("sf-pill");
    op_row.append(&op_hdr);
    op_row.append(&op_val_lbl);
    let op_scale = Scale::with_range(Orientation::Horizontal, 65.0, 100.0, 1.0);
    op_scale.set_draw_value(false);
    op_scale.set_value(ctx.cfg.borrow().surface_opacity as f64);
    v.append(&op_row);
    v.append(&op_scale);

    // Sync active chip highlights helper
    let sync_chips: Rc<dyn Fn()> = {
        let c = Rc::clone(ctx);
        let lb = Rc::clone(&l_btns);
        let mb = Rc::clone(&m_btns);
        let op_lbl = op_val_lbl.clone();
        Rc::new(move || {
            let (cur_l, cur_m, cur_op) = {
                let cfg = c.cfg.borrow();
                (cfg.layout, cfg.material, cfg.surface_opacity)
            };
            for (l, b) in lb.borrow().iter() {
                if *l == cur_l {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
            for (m, b) in mb.borrow().iter() {
                if *m == cur_m {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
            op_lbl.set_text(&format!("{cur_op}%"));
        })
    };

    for layout in FilesLayout::ALL {
        let b = Button::with_label(layout.label());
        b.add_css_class("sf-tool-btn");
        let c = Rc::clone(ctx);
        let sc = Rc::clone(&sync_chips);
        b.connect_clicked(move |_| {
            {
                let mut cfg = c.cfg.borrow_mut();
                cfg.layout = layout;
                let _ = cfg.save();
                cfg.push_to_shared_override();
            }
            sc();
            reload_css(&c);
        });
        l_flow.insert(&b, -1);
        l_btns.borrow_mut().push((layout, b));
    }

    for mat in FilesMaterial::ALL {
        let b = Button::with_label(mat.label());
        b.add_css_class("sf-tool-btn");
        let c = Rc::clone(ctx);
        let sc = Rc::clone(&sync_chips);
        b.connect_clicked(move |_| {
            {
                let mut cfg = c.cfg.borrow_mut();
                cfg.material = mat;
                let _ = cfg.save();
                cfg.push_to_shared_override();
            }
            sc();
            reload_css(&c);
        });
        m_flow.insert(&b, -1);
        m_btns.borrow_mut().push((mat, b));
    }

    {
        let c = Rc::clone(ctx);
        let sc = Rc::clone(&sync_chips);
        op_scale.connect_value_changed(move |s| {
            let v = s.value().round() as u8;
            {
                let mut cfg = c.cfg.borrow_mut();
                cfg.surface_opacity = v;
                let _ = cfg.save();
                cfg.push_to_shared_override();
            }
            sc();
            reload_css(&c);
        });
    }

    {
        let c = Rc::clone(ctx);
        let sc = Rc::clone(&sync_chips);
        let scale_ref = op_scale.clone();
        btn_sys.connect_clicked(move |_| {
            {
                let mut cfg = c.cfg.borrow_mut();
                cfg.layout = FilesLayout::Auto;
                cfg.material = FilesMaterial::Auto;
                cfg.surface_opacity = 94;
                let _ = cfg.save();
            }
            let _ = soberano_theme_style::write_app_theme_override(
                "files",
                &soberano_theme_style::AppThemeOverride::default(),
            );
            scale_ref.set_value(94.0);
            sc();
            reload_css(&c);
        });
    }

    // Keep popover chips synced whenever it opens (e.g. after Studio edits!)
    {
        let c = Rc::clone(ctx);
        let sc = Rc::clone(&sync_chips);
        let scale_ref = op_scale.clone();
        pop.connect_show(move |_| {
            c.cfg.borrow_mut().sync_from_shared_override();
            let op = c.cfg.borrow().surface_opacity as f64;
            scale_ref.set_value(op);
            sc();
        });
    }
    sync_chips();

    v.append(&Separator::new(Orientation::Horizontal));

    // Dirs first checkbox
    let chk_dirs = CheckButton::with_label("Manter pastas sempre no topo");
    chk_dirs.set_active(ctx.cfg.borrow().dirs_first);
    {
        let c = Rc::clone(ctx);
        chk_dirs.connect_toggled(move |b| {
            c.cfg.borrow_mut().dirs_first = b.is_active();
            let _ = c.cfg.borrow().save();
            reload_pane(&c, 0);
            if c.cfg.borrow().dual_pane {
                reload_pane(&c, 1);
            }
        });
    }
    v.append(&chk_dirs);

    // Direct shortcut to Soberano Studio visual gallery
    let btn_studio = Button::with_label("Abrir galeria visual no Studio");
    btn_studio.add_css_class("sf-primary-btn");
    let pop_close = pop.clone();
    btn_studio.connect_clicked(move |_| {
        pop_close.popdown();
        let studio_bin = home_dir().join("dotfiles/scripts/soberano-theme-rs");
        let _ = std::process::Command::new("setsid")
            .arg("-f")
            .arg(studio_bin)
            .arg("ferramentas")
            .arg("--tool")
            .arg("files")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    });
    v.append(&btn_studio);

    pop.set_child(Some(&v));
    btn.set_popover(Some(&pop));
}

fn install_theme_monitors(ctx: &Rc<AppCtx>) {
    let paths = [
        config_dir().join("gtk-4.0/colors.css"),
        config_dir().join("gtk-4.0/settings.ini"),
        config_dir().join("gtk-4.0/gtk.css"),
        cache_dir().join(soberano_theme_style::ACTIVE_THEME_FILE),
        cache_dir().join(soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE),
        cache_dir().join(soberano_theme_style::MATUGEN_LIGHT_FILE),
        soberano_theme_style::app_themes_path(),
        config_path(),
    ];
    let pending = Rc::new(Cell::new(false));
    let mut mons = Vec::new();
    for p in paths {
        let gfile = gio::File::for_path(&p);
        if let Ok(mon) = gfile.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
            let c = Rc::clone(ctx);
            let pf = Rc::clone(&pending);
            mon.connect_changed(move |_, _, _, _| {
                if pf.replace(true) {
                    return;
                }
                let c2 = Rc::clone(&c);
                let pf2 = Rc::clone(&pf);
                glib::timeout_add_local_once(Duration::from_millis(80), move || {
                    pf2.set(false);
                    c2.cfg.borrow_mut().sync_from_shared_override();
                    reload_css(&c2);
                });
            });
            mons.push(mon);
        }
    }
    *ctx.theme_monitors.borrow_mut() = mons;
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}
