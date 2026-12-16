use crate::actions::detect_primary_monitor_resolution;
use crate::workshop::{
    browse_workshop_items_with_options, clear_query_disk_cache, clear_saved_steam_session,
    download_thumbs_batch_streaming, find_workshop_item_dir, is_steam_client_running,
    launch_steam_silent, load_local_subscribed_acf_ids, load_saved_steam_session,
    map_monitor_size_to_steam_tag, open_steam_uri, poll_qr_auth, prune_thumb_cache, start_qr_auth,
    workshop_set_subscribed, SteamQrPollOutcome, SteamQrSession, WorkshopBrowseQuery,
    WorkshopGenre, WorkshopMaturity, WorkshopOnlineItem, WorkshopPeriod, WorkshopResolution,
    WorkshopSort, WorkshopSourceMode, WorkshopTagFilter, MAX_WORKSHOP_THUMB_CACHE_FILES,
};
use crate::{scan_wallpapers_with_options, THUMB_H, THUMB_W};
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf::Pixbuf, glib, Box as GtkBox, Button, ContentFit, DrawingArea, FlowBox,
    FlowBoxChild, GestureClick, Label, Orientation, Picture, Revealer, RevealerTransitionType,
    ScrolledWindow, Switch,
};
use qrcode::{Color as QrColor, QrCode};
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

type SharedCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
type PageCacheRing = VecDeque<(WorkshopBrowseQuery, Vec<WorkshopOnlineItem>)>;

const MAX_PAGE_CACHE_ENTRIES: usize = 4;

struct WorkshopCardWidget {
    id: String,
    child: FlowBoxChild,
    container: GtkBox,
    pic: Picture,
    thumb_path: PathBuf,
    badge: Label,
    item: WorkshopOnlineItem,
}

enum AsyncMsg {
    BrowseDone {
        seq: u64,
        query: WorkshopBrowseQuery,
        res: Result<(Vec<WorkshopOnlineItem>, bool), String>,
    },
    ThumbReady {
        seq: u64,
        id: String,
    },
    ThumbBatchDone,
    QrStarted(Result<SteamQrSession, String>),
    QrPolled(Result<SteamQrPollOutcome, String>),
    SubscribeDone {
        id: String,
        subscribe: bool,
        res: Result<(), String>,
    },
}

pub struct HeroBindings {
    pub hero_picture: Picture,
    pub hero_title: Label,
    pub category_badge: Label,
    pub status_pill: Label,
    pub count_badge: Label,
    pub scene_props_btn: Button,
    pub compat_hint_btn: Button,
    pub apply_btn: Button,
    pub random_btn: Button,
    pub stop_btn: Button,
    pub wa_studio_btn: Button,
    pub ws_actions_box: GtkBox,
    pub ws_primary_btn: Button,
    pub ws_unsub_btn: Button,
    pub ws_open_steam_btn: Button,
}

#[derive(Clone)]
pub struct WorkshopController {
    pub root_view: GtkBox,
    ensure_loaded_fn: Rc<dyn Fn()>,
    search_fn: Rc<dyn Fn(String)>,
    clear_search_if_active_fn: Rc<dyn Fn()>,
    clear_selection_fn: Rc<dyn Fn()>,
    sync_count_fn: Rc<dyn Fn()>,
    release_textures_fn: Rc<dyn Fn()>,
}

impl WorkshopController {
    pub fn ensure_loaded(&self) {
        (self.ensure_loaded_fn)();
    }

    pub fn trigger_search(&self, query: &str) {
        (self.search_fn)(query.to_string());
    }

    pub fn clear_search_if_active(&self) {
        (self.clear_search_if_active_fn)();
    }

    pub fn clear_selection(&self) {
        (self.clear_selection_fn)();
    }

    pub fn sync_count_badge(&self) {
        (self.sync_count_fn)();
    }

    pub fn release_textures(&self) {
        (self.release_textures_fn)();
    }
}

fn format_size_short(bytes: u64) -> String {
    if bytes == 0 {
        return "Tam. N/D".to_string();
    }
    let mib = bytes as f64 / (1024.0 * 1024.0);
    if mib >= 1024.0 {
        format!("{:.1} GB", mib / 1024.0)
    } else if mib >= 1.0 {
        format!("{mib:.1} MB")
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

fn format_compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

fn kind_pt_label(kind: &str) -> &'static str {
    match kind {
        "Scene" => "CENA",
        "Video" => "VÍDEO",
        "Web" => "WEB",
        "App" => "APP",
        _ => "WALLPAPER",
    }
}

fn set_picture_from_file(pic: &Picture, path: &Path, max_dim: i32) {
    if !path.is_file() {
        pic.set_paintable(None::<&gdk::Paintable>);
        return;
    }
    // Decode at native resolution when <= max_dim (zero CPU/RAM upscale waste),
    // clamping only oversized 1080p/4K previews via longest edge (`ContentFit::Cover` friendly).
    let decoded = if let Some((_, w, h)) = Pixbuf::file_info(path) {
        if w > 0 && h > 0 && w.max(h) > max_dim {
            Pixbuf::from_file_at_scale(path, max_dim, max_dim, true)
        } else {
            Pixbuf::from_file(path)
        }
    } else {
        Pixbuf::from_file_at_scale(path, max_dim, max_dim, true)
    };
    if let Ok(pb) = decoded {
        #[allow(deprecated)]
        let tex = gdk::Texture::for_pixbuf(&pb);
        pic.set_paintable(Some(&tex));
    } else {
        pic.set_filename(Some(path));
    }
}

fn sync_visible_card_thumbs(scroll: &ScrolledWindow, cards: &[WorkshopCardWidget]) {
    if !scroll.is_mapped() {
        return;
    }
    let viewport = scroll.height() as f64;
    if viewport <= 1.0 {
        return;
    }
    let margin = viewport * 0.75;
    let low = -margin;
    let high = viewport + margin;

    for card in cards {
        let Some(pt) = card
            .child
            .compute_point(scroll, &gtk4::graphene::Point::new(0.0, 0.0))
        else {
            continue;
        };
        let y = pt.y() as f64;
        let h = if card.child.height() > 1 {
            card.child.height() as f64
        } else {
            (THUMB_H + 34) as f64
        };
        let near = card.child.is_visible() && (y + h) >= low && y <= high;
        let loaded = card.pic.paintable().is_some();

        if near && !loaded {
            if card.thumb_path.is_file() {
                set_picture_from_file(&card.pic, &card.thumb_path, THUMB_W * 2);
            }
        } else if !near && loaded {
            card.pic.set_paintable(None::<&gdk::Paintable>);
        }
    }
}

fn release_all_card_thumbs(cards: &[WorkshopCardWidget]) {
    for card in cards {
        if card.pic.paintable().is_some() {
            card.pic.set_paintable(None::<&gdk::Paintable>);
        }
    }
}

fn cache_store_page(
    cache: &RefCell<VecDeque<(WorkshopBrowseQuery, Vec<WorkshopOnlineItem>)>>,
    query: WorkshopBrowseQuery,
    items: Vec<WorkshopOnlineItem>,
) {
    let mut ring = cache.borrow_mut();
    ring.retain(|(q, _)| q != &query);
    if ring.len() >= MAX_PAGE_CACHE_ENTRIES {
        ring.pop_front();
    }
    ring.push_back((query, items));
}

fn cache_lookup_page(
    cache: &RefCell<VecDeque<(WorkshopBrowseQuery, Vec<WorkshopOnlineItem>)>>,
    query: &WorkshopBrowseQuery,
) -> Option<Vec<WorkshopOnlineItem>> {
    cache
        .borrow()
        .iter()
        .find(|(q, _)| q == query)
        .map(|(_, items)| items.clone())
}

fn build_chip_strip<T: Copy + PartialEq + 'static>(
    container: &GtkBox,
    defs: &[(&str, T)],
    initial: T,
    on_pick: Rc<dyn Fn(T)>,
) -> Rc<dyn Fn(T)> {
    let btns: Rc<RefCell<Vec<(T, Button)>>> = Rc::new(RefCell::new(Vec::with_capacity(defs.len())));
    for (label, val) in defs {
        let btn = Button::with_label(label);
        btn.add_css_class("category-chip");
        btn.add_css_class("compact-chip");
        if *val == initial {
            btn.add_css_class("active");
        }
        let v = *val;
        let pick_c = Rc::clone(&on_pick);
        let btns_c = Rc::clone(&btns);
        btn.connect_clicked(move |_| {
            for (b_val, b) in btns_c.borrow().iter() {
                if *b_val == v {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            pick_c(v);
        });
        btns.borrow_mut().push((v, btn.clone()));
        container.append(&btn);
    }
    Rc::new(move |selected: T| {
        for (b_val, b) in btns.borrow().iter() {
            if *b_val == selected {
                b.add_css_class("active");
            } else {
                b.remove_css_class("active");
            }
        }
    })
}

fn build_labeled_filter_row(label_text: &str) -> (GtkBox, GtkBox) {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(gtk4::Align::Center);
    let lbl = Label::new(Some(label_text));
    lbl.add_css_class("settings-row-desc");
    lbl.set_width_chars(10);
    lbl.set_xalign(0.0);
    let chips_holder = GtkBox::new(Orientation::Horizontal, 6);
    chips_holder.set_hexpand(true);
    row.append(&lbl);
    row.append(&chips_holder);
    (row, chips_holder)
}

pub fn build_workshop_section(
    hero: HeroBindings,
    window: &gtk4::ApplicationWindow,
    on_apply_downloaded_dir: Rc<dyn Fn(&Path)>,
    on_before_workshop_select: Rc<dyn Fn()>,
    has_live_support: bool,
    has_wa_support: bool,
) -> WorkshopController {
    let root_view = GtkBox::new(Orientation::Vertical, 10);
    root_view.set_vexpand(true);
    root_view.set_visible(false);

    let monitor_res = detect_primary_monitor_resolution();
    let monitor_steam_tag = monitor_res.and_then(|(w, h)| map_monitor_size_to_steam_tag(w, h));

    let (tx_async, rx_async) = mpsc::channel::<AsyncMsg>();
    let rx_rc = Rc::new(RefCell::new(rx_async));
    let browse_seq = Rc::new(Cell::new(0u64));
    let in_flight = Rc::new(Cell::new(0u32));
    let loaded_once = Rc::new(Cell::new(false));
    let query_state = Rc::new(RefCell::new(WorkshopBrowseQuery::default()));
    let page_cache: Rc<RefCell<PageCacheRing>> =
        Rc::new(RefCell::new(VecDeque::with_capacity(MAX_PAGE_CACHE_ENTRIES)));
    let items_list = Rc::new(RefCell::new(Vec::<WorkshopOnlineItem>::new()));
    let force_next_network = Rc::new(Cell::new(false));
    let card_widgets = Rc::new(RefCell::new(Vec::<WorkshopCardWidget>::new()));
    let selected_ws = Rc::new(RefCell::new(Option::<WorkshopOnlineItem>::None));
    let pending_download_ids = Rc::new(RefCell::new(HashSet::<String>::new()));
    let pending_subscribe_after_login = Rc::new(RefCell::new(Option::<String>::None));

    let auth_session = Rc::new(RefCell::new(load_saved_steam_session()));
    let active_qr = Rc::new(RefCell::new(Option::<SteamQrSession>::None));
    let qr_matrix_url = Rc::new(RefCell::new(Option::<String>::None));
    let qr_poll_active = Rc::new(Cell::new(false));
    let download_watch_active = Rc::new(Cell::new(false));

    // -------------------------------------------------------------------------
    // 1. Compact Header Card (Account + Source Mode + Quick Steam Actions)
    // -------------------------------------------------------------------------
    let acct_card = GtkBox::new(Orientation::Horizontal, 8);
    acct_card.add_css_class("settings-card");
    acct_card.set_margin_bottom(2);

    let acct_info_box = GtkBox::new(Orientation::Vertical, 2);
    acct_info_box.set_hexpand(true);

    let acct_title_lbl = Label::new(None);
    acct_title_lbl.add_css_class("settings-row-label");
    acct_title_lbl.set_halign(gtk4::Align::Start);
    acct_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let acct_desc_lbl = Label::new(None);
    acct_desc_lbl.add_css_class("settings-row-desc");
    acct_desc_lbl.set_halign(gtk4::Align::Start);
    acct_desc_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    acct_info_box.append(&acct_title_lbl);
    acct_info_box.append(&acct_desc_lbl);

    let src_explore_btn = Button::with_label("🌐 Explorar");
    src_explore_btn.add_css_class("category-chip");
    src_explore_btn.add_css_class("compact-chip");
    src_explore_btn.add_css_class("active");

    let src_subs_btn = Button::with_label("★ Inscritos");
    src_subs_btn.add_css_class("category-chip");
    src_subs_btn.add_css_class("compact-chip");
    src_subs_btn.set_tooltip_text(Some(
        "Lista itens assinados na sua conta Steam e na pasta local 431960",
    ));

    let steam_start_btn = Button::with_label("▶ Steam");
    steam_start_btn.add_css_class("category-chip");
    steam_start_btn.add_css_class("compact-chip");
    steam_start_btn.set_tooltip_text(Some("Iniciar cliente Steam silenciosamente em 2º plano"));

    let connect_qr_btn = Button::with_label("󰐲 QR Code");
    connect_qr_btn.add_css_class("category-chip");
    connect_qr_btn.add_css_class("compact-chip");
    connect_qr_btn.add_css_class("active");
    connect_qr_btn.set_tooltip_text(Some("Conectar conta Steam usando o app Steam Mobile"));

    let refresh_ws_btn = Button::with_label("󰚰");
    refresh_ws_btn.add_css_class("category-chip");
    refresh_ws_btn.add_css_class("compact-chip");
    refresh_ws_btn.set_tooltip_text(Some("Atualizar catálogo e downloads da Steam"));

    let logout_btn = Button::with_label("Sair");
    logout_btn.add_css_class("category-chip");
    logout_btn.add_css_class("compact-chip");
    logout_btn.set_tooltip_text(Some("Desconectar conta Steam e limpar cookies locais"));

    acct_card.append(&acct_info_box);
    acct_card.append(&src_explore_btn);
    acct_card.append(&src_subs_btn);
    acct_card.append(&steam_start_btn);
    acct_card.append(&connect_qr_btn);
    acct_card.append(&refresh_ws_btn);
    acct_card.append(&logout_btn);

    let sync_account_ui = {
        let auth_ref = Rc::clone(&auth_session);
        let t_lbl = acct_title_lbl.clone();
        let d_lbl = acct_desc_lbl.clone();
        let conn_btn = connect_qr_btn.clone();
        let out_btn = logout_btn.clone();
        let st_btn = steam_start_btn.clone();
        Rc::new(move || {
            let running = is_steam_client_running();
            st_btn.set_visible(!running);
            if let Some(sess) = auth_ref.borrow().as_ref() {
                t_lbl.set_text(&format!("✓ Steam conectado: @{}", sess.account_name));
                if running {
                    d_lbl.set_text(
                        "Pronto para inscrever em 1 clique — cliente Steam baixa automático em 431960.",
                    );
                } else {
                    d_lbl.set_text(
                        "Conta conectada! Clique em '▶ Steam' para baixar itens assinados ao disco.",
                    );
                }
                conn_btn.set_visible(false);
                out_btn.set_visible(true);
            } else {
                t_lbl.set_text("Oficina Steam (AppID 431960)");
                d_lbl.set_text(
                    "Conecte via QR Code com o Steam Mobile para inscrever e puxar seus favoritos.",
                );
                conn_btn.set_visible(true);
                out_btn.set_visible(false);
            }
        })
    };
    sync_account_ui();

    // -------------------------------------------------------------------------
    // 2. Inline Collapsible Steam QR Code Login Card
    // -------------------------------------------------------------------------
    let qr_card = GtkBox::new(Orientation::Horizontal, 18);
    qr_card.add_css_class("settings-card");
    qr_card.set_visible(false);

    let qr_canvas = DrawingArea::new();
    qr_canvas.set_content_width(196);
    qr_canvas.set_content_height(196);
    {
        let qr_url_ref = Rc::clone(&qr_matrix_url);
        qr_canvas.set_draw_func(move |_area, cr, w, h| {
            let wf = w as f64;
            let hf = h as f64;
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.rectangle(0.0, 0.0, wf, hf);
            let _ = cr.fill();

            let Some(url) = qr_url_ref.borrow().clone() else {
                return;
            };
            let Ok(code) = QrCode::new(url.as_bytes()) else {
                return;
            };
            let side = code.width();
            if side == 0 {
                return;
            }
            let colors = code.to_colors();
            let quiet = 3.0;
            let total_mods = side as f64 + quiet * 2.0;
            let cell = (wf.min(hf) / total_mods).floor().max(1.0);
            let offset_x = ((wf - side as f64 * cell) / 2.0).floor();
            let offset_y = ((hf - side as f64 * cell) / 2.0).floor();

            cr.set_source_rgb(0.06, 0.07, 0.10);
            for (idx, color) in colors.iter().enumerate() {
                if *color == QrColor::Dark {
                    let row = idx / side;
                    let col = idx % side;
                    cr.rectangle(
                        offset_x + col as f64 * cell,
                        offset_y + row as f64 * cell,
                        cell,
                        cell,
                    );
                }
            }
            let _ = cr.fill();
        });
    }

    let qr_right = GtkBox::new(Orientation::Vertical, 8);
    qr_right.set_hexpand(true);
    qr_right.set_valign(gtk4::Align::Center);

    let qr_title = Label::new(Some("Conectar conta Steam por QR Code"));
    qr_title.add_css_class("settings-card-title");
    qr_title.set_halign(gtk4::Align::Start);

    let qr_status_lbl = Label::new(Some(
        "1. Abra o aplicativo Steam no celular  •  2. Toque no ícone de QR Code  •  3. Confirme o login.",
    ));
    qr_status_lbl.add_css_class("settings-row-desc");
    qr_status_lbl.set_halign(gtk4::Align::Start);
    qr_status_lbl.set_wrap(true);

    let qr_btn_row = GtkBox::new(Orientation::Horizontal, 8);
    let qr_regen_btn = Button::with_label("󰚰  Gerar Novo QR");
    qr_regen_btn.add_css_class("category-chip");
    let qr_cancel_btn = Button::with_label("Cancelar");
    qr_cancel_btn.add_css_class("category-chip");
    qr_btn_row.append(&qr_regen_btn);
    qr_btn_row.append(&qr_cancel_btn);

    qr_right.append(&qr_title);
    qr_right.append(&qr_status_lbl);
    qr_right.append(&qr_btn_row);

    qr_card.append(&qr_canvas);
    qr_card.append(&qr_right);

    // -------------------------------------------------------------------------
    // 3. Clean Primary Strip (Sort + Type + Quick Faixa + Drawer Toggle + Pager)
    // -------------------------------------------------------------------------
    let chips_bar = GtkBox::new(Orientation::Horizontal, 6);

    let sort_box = GtkBox::new(Orientation::Horizontal, 6);
    let type_box = GtkBox::new(Orientation::Horizontal, 6);

    let maturity_quick_btn = Button::with_label(WorkshopMaturity::Safe.short_label());
    maturity_quick_btn.add_css_class("category-chip");
    maturity_quick_btn.add_css_class("compact-chip");
    maturity_quick_btn.set_tooltip_text(Some(
        "Alternar classificação: SFW (seguro) → Tudo (+18 incl.) → Só 18+ → Sugestivo",
    ));

    let filters_toggle_btn = Button::with_label("🎛 Filtros");
    filters_toggle_btn.add_css_class("category-chip");
    filters_toggle_btn.add_css_class("compact-chip");
    filters_toggle_btn.set_tooltip_text(Some(
        "Abrir/fechar filtros de período, resolução, gênero e compatibilidade Linux",
    ));

    let pagination_box = GtkBox::new(Orientation::Horizontal, 4);
    pagination_box.set_hexpand(true);
    pagination_box.set_halign(gtk4::Align::End);

    let prev_page_btn = Button::with_label("◀");
    prev_page_btn.add_css_class("category-chip");
    prev_page_btn.add_css_class("compact-chip");
    let page_lbl = Label::new(Some("Pág. 1"));
    page_lbl.add_css_class("settings-row-desc");
    let next_page_btn = Button::with_label("▶");
    next_page_btn.add_css_class("category-chip");
    next_page_btn.add_css_class("compact-chip");

    pagination_box.append(&prev_page_btn);
    pagination_box.append(&page_lbl);
    pagination_box.append(&next_page_btn);

    // -------------------------------------------------------------------------
    // 3B. Collapsible Inline Filter Drawer (0 px height when closed)
    // -------------------------------------------------------------------------
    let filter_revealer = Revealer::new();
    filter_revealer.set_transition_type(RevealerTransitionType::SlideDown);
    filter_revealer.set_transition_duration(180);
    filter_revealer.set_reveal_child(false);

    let drawer_card = GtkBox::new(Orientation::Vertical, 8);
    drawer_card.add_css_class("settings-card");
    drawer_card.set_margin_bottom(2);

    let (maturity_row, maturity_chips_box) = build_labeled_filter_row("Faixa");
    let (period_row, period_chips_box) = build_labeled_filter_row("Período");
    let (res_row, res_chips_box) = build_labeled_filter_row("Resolução");

    let genre_row = GtkBox::new(Orientation::Horizontal, 10);
    genre_row.set_valign(gtk4::Align::Start);
    let genre_lbl = Label::new(Some("Gênero"));
    genre_lbl.add_css_class("settings-row-desc");
    genre_lbl.set_width_chars(10);
    genre_lbl.set_xalign(0.0);
    genre_lbl.set_margin_top(6);

    let genre_flow = FlowBox::new();
    genre_flow.set_selection_mode(gtk4::SelectionMode::None);
    genre_flow.set_max_children_per_line(8);
    genre_flow.set_row_spacing(6);
    genre_flow.set_column_spacing(6);
    genre_flow.set_hexpand(true);
    genre_row.append(&genre_lbl);
    genre_row.append(&genre_flow);

    let drawer_footer = GtkBox::new(Orientation::Horizontal, 10);
    drawer_footer.set_margin_top(2);

    let hide_exe_switch = Switch::new();
    hide_exe_switch.set_active(true);
    hide_exe_switch.set_valign(gtk4::Align::Center);
    let hide_exe_lbl = Label::new(Some(
        "Ocultar apps Windows (.exe incompatíveis com Linux)",
    ));
    hide_exe_lbl.add_css_class("settings-row-desc");
    hide_exe_lbl.set_hexpand(true);
    hide_exe_lbl.set_halign(gtk4::Align::Start);

    let reset_filters_btn = Button::with_label("↺ Limpar filtros");
    reset_filters_btn.add_css_class("category-chip");

    drawer_footer.append(&hide_exe_switch);
    drawer_footer.append(&hide_exe_lbl);
    drawer_footer.append(&reset_filters_btn);

    drawer_card.append(&maturity_row);
    drawer_card.append(&period_row);
    drawer_card.append(&res_row);
    drawer_card.append(&genre_row);
    drawer_card.append(&drawer_footer);
    filter_revealer.set_child(Some(&drawer_card));

    let status_lbl = Label::new(Some(
        "Pesquise por nome ou cole URL / ID da Oficina Steam acima e pressione Enter.",
    ));
    status_lbl.add_css_class("settings-row-desc");
    status_lbl.set_halign(gtk4::Align::Start);
    status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    // -------------------------------------------------------------------------
    // 4. Workshop Cards Grid (Viewport Lazy Texture Hydration)
    // -------------------------------------------------------------------------
    let flowbox = FlowBox::new();
    flowbox.set_valign(gtk4::Align::Start);
    flowbox.set_max_children_per_line(3);
    flowbox.set_min_children_per_line(3);
    flowbox.set_selection_mode(gtk4::SelectionMode::None);
    flowbox.set_homogeneous(true);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&flowbox)
        .vexpand(true)
        .build();

    {
        let sc_v = scroll.clone();
        let cards_v = Rc::clone(&card_widgets);
        scroll.vadjustment().connect_value_changed(move |_| {
            sync_visible_card_thumbs(&sc_v, &cards_v.borrow());
        });
    }
    {
        let sc_m = scroll.clone();
        let cards_m = Rc::clone(&card_widgets);
        scroll.connect_map(move |_| {
            sync_visible_card_thumbs(&sc_m, &cards_m.borrow());
        });
    }

    // -------------------------------------------------------------------------
    // Hero Panel Updater (Local <-> Workshop Seamless Switch)
    // -------------------------------------------------------------------------
    let hero_rc = Rc::new(hero);

    let show_local_actions = {
        let h = Rc::clone(&hero_rc);
        Rc::new(move || {
            h.ws_actions_box.set_visible(false);
            h.apply_btn.set_visible(true);
            h.random_btn.set_visible(true);
            h.stop_btn.set_visible(has_live_support);
            if has_wa_support {
                h.wa_studio_btn.set_visible(true);
            }
        })
    };

    let sync_hero_for_workshop = {
        let h = Rc::clone(&hero_rc);
        let pending_ids = Rc::clone(&pending_download_ids);
        let win_w = has_live_support;
        Rc::new(move |item: &WorkshopOnlineItem| {
            on_before_workshop_select();
            set_picture_from_file(&h.hero_picture, &item.thumb_cache_path, 880);
            h.hero_title.set_text(&item.title);

            let mut meta_parts = vec![
                "󰓓 WORKSHOP".to_string(),
                kind_pt_label(&item.kind_badge).to_string(),
                format_size_short(item.file_size_bytes),
            ];
            if let Some(res_lbl) = item.short_resolution_label() {
                meta_parts.push(res_lbl.to_string());
            }
            if item.is_mature() {
                meta_parts.push("18+".to_string());
            } else if item.is_questionable() {
                meta_parts.push("Sugestivo".to_string());
            }
            meta_parts.push(format!("♥ {}", format_compact_count(item.subscriptions)));
            meta_parts.push(format!("★ {}", format_compact_count(item.favorited)));
            h.category_badge.set_text(&meta_parts.join(" • "));

            let live_dir =
                find_workshop_item_dir(&item.published_file_id).or_else(|| item.local_dir.clone());
            let is_pending =
                pending_ids.borrow().contains(&item.published_file_id) || item.subscribed_in_acf;

            if live_dir.is_some() {
                if item.is_application() {
                    h.status_pill.set_text("⚠ APP WINDOWS (.EXE) — PODE NÃO RODAR NO LINUX");
                } else {
                    h.status_pill.set_text("✓ BAIXADO NA MÁQUINA");
                }
                h.status_pill.remove_css_class("idle");
                h.status_pill.add_css_class("active");
                if win_w && !item.is_application() {
                    h.ws_primary_btn.set_label("󰐌  Aplicar Wallpaper Agora");
                } else {
                    h.ws_primary_btn.set_label("󰏌  Abrir Pasta Baixada");
                }
                h.ws_unsub_btn.set_visible(true);
            } else if is_pending {
                h.status_pill.set_text("⏳ BAIXANDO NA STEAM...");
                h.status_pill.remove_css_class("active");
                h.status_pill.add_css_class("idle");
                h.ws_primary_btn.set_label("󰏌  Abrir Downloads da Steam");
                h.ws_unsub_btn.set_visible(true);
            } else if item.is_application() {
                h.status_pill
                    .set_text("⚠ APP WINDOWS (.EXE) — INCOMPATÍVEL COM LINUX ENGINE");
                h.status_pill.remove_css_class("active");
                h.status_pill.add_css_class("idle");
                h.ws_primary_btn.set_label("󰓓  Inscrever-se Mesmo Assim");
                h.ws_unsub_btn.set_visible(false);
            } else {
                h.status_pill.set_text("DISPONÍVEL NA OFICINA");
                h.status_pill.remove_css_class("active");
                h.status_pill.add_css_class("idle");
                h.ws_primary_btn.set_label("󰓓  Inscrever-se e Baixar");
                h.ws_unsub_btn.set_visible(false);
            }

            h.scene_props_btn.set_visible(false);
            h.compat_hint_btn.set_visible(false);
            h.apply_btn.set_visible(false);
            h.random_btn.set_visible(false);
            h.stop_btn.set_visible(false);
            h.wa_studio_btn.set_visible(false);
            h.ws_actions_box.set_visible(true);
        })
    };

    let refresh_card_badges = {
        let cards_ref = Rc::clone(&card_widgets);
        let pending_ref = Rc::clone(&pending_download_ids);
        let sel_ref = Rc::clone(&selected_ws);
        let sync_hero = Rc::clone(&sync_hero_for_workshop);
        Rc::new(move || {
            let acf_ids = load_local_subscribed_acf_ids();
            let mut any_still_pending = false;
            for entry in cards_ref.borrow_mut().iter_mut() {
                let local_now = find_workshop_item_dir(&entry.id);
                entry.item.local_dir = local_now.clone();
                if local_now.is_some() {
                    pending_ref.borrow_mut().remove(&entry.id);
                    entry.badge.set_text("✓ BAIXADO");
                    entry.badge.remove_css_class("card-badge-scene");
                    entry.badge.add_css_class("card-badge-active");
                } else if pending_ref.borrow().contains(&entry.id) || acf_ids.contains(&entry.id) {
                    entry.item.subscribed_in_acf = true;
                    any_still_pending = true;
                    entry.badge.set_text("⏳ STEAM");
                    entry.badge.remove_css_class("card-badge-active");
                    entry.badge.add_css_class("card-badge-scene");
                } else {
                    entry.item.subscribed_in_acf = false;
                    entry
                        .badge
                        .set_text(&format!("♥ {}", format_compact_count(entry.item.subscriptions)));
                    entry.badge.remove_css_class("card-badge-active");
                    entry.badge.add_css_class("card-badge-scene");
                }
            }
            if !any_still_pending {
                pending_ref.borrow_mut().clear();
            }
            if let Some(cur) = sel_ref.borrow().as_ref() {
                sync_hero(cur);
            }
            any_still_pending
        })
    };

    let start_download_watcher = {
        let active_flag = Rc::clone(&download_watch_active);
        let refresh_cards = Rc::clone(&refresh_card_badges);
        let st_lbl = status_lbl.clone();
        Rc::new(move || {
            if active_flag.get() {
                return;
            }
            active_flag.set(true);
            let active_flag_t = Rc::clone(&active_flag);
            let refresh_t = Rc::clone(&refresh_cards);
            let st_t = st_lbl.clone();
            glib::timeout_add_local(Duration::from_secs(2), move || {
                let still_pending = refresh_t();
                if !still_pending {
                    active_flag_t.set(false);
                    std::thread::spawn(|| {
                        let _ = scan_wallpapers_with_options(true);
                    });
                    st_t.set_text("✓ Download da Steam concluído — wallpaper pronto para aplicar.");
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        })
    };

    let poll_active = Rc::new(Cell::new(false));
    let ensure_async_pump: SharedCallback = Rc::new(RefCell::new(None));

    let rebuild_grid = {
        let fb = flowbox.clone();
        let sc = scroll.clone();
        let cards_ref = Rc::clone(&card_widgets);
        let sel_ref = Rc::clone(&selected_ws);
        let pending_ref = Rc::clone(&pending_download_ids);
        let sync_hero = Rc::clone(&sync_hero_for_workshop);
        let apply_dir = Rc::clone(&on_apply_downloaded_dir);
        let win_c = window.clone();
        let tx_thumb_base = tx_async.clone();
        let seq_ref = Rc::clone(&browse_seq);
        let count_b = hero_rc.count_badge.clone();
        let in_flight_t = Rc::clone(&in_flight);
        let pump_h = Rc::clone(&ensure_async_pump);
        Rc::new(move |items: Vec<WorkshopOnlineItem>| {
            release_all_card_thumbs(&cards_ref.borrow());
            while let Some(ch) = fb.first_child() {
                fb.remove(&ch);
            }
            cards_ref.borrow_mut().clear();

            count_b.set_text(&format!("{} Oficina", items.len()));
            let cur_seq = seq_ref.get();
            let mut thumb_jobs: Vec<(String, String, PathBuf)> = Vec::new();

            for item in items {
                let card_item = GtkBox::new(Orientation::Vertical, 4);
                card_item.add_css_class("vault-card");
                card_item.set_size_request(THUMB_W + 12, THUMB_H + 34);

                let pic = Picture::new();
                pic.set_content_fit(ContentFit::Cover);
                pic.set_can_shrink(true);
                pic.set_size_request(THUMB_W, THUMB_H);
                pic.add_css_class("card-thumb-image");
                if !item.thumb_cache_path.is_file() && !item.preview_url.is_empty() {
                    thumb_jobs.push((
                        item.published_file_id.clone(),
                        item.preview_url.clone(),
                        item.thumb_cache_path.clone(),
                    ));
                }
                card_item.append(&pic);

                let label_row = GtkBox::new(Orientation::Horizontal, 5);
                let name_label = Label::new(Some(&item.title));
                name_label.add_css_class("card-caption");
                name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                name_label.set_hexpand(true);
                name_label.set_halign(gtk4::Align::Start);
                label_row.append(&name_label);

                if item.is_mature() {
                    let m_lbl = Label::new(Some("18+"));
                    m_lbl.add_css_class("card-badge-xray");
                    label_row.append(&m_lbl);
                } else if item.is_questionable() {
                    let q_lbl = Label::new(Some("SUG"));
                    q_lbl.add_css_class("card-badge-xray");
                    label_row.append(&q_lbl);
                }

                let type_lbl = Label::new(Some(kind_pt_label(&item.kind_badge)));
                match item.kind_badge.as_str() {
                    "Video" | "App" => type_lbl.add_css_class("card-badge-video"),
                    "Web" => type_lbl.add_css_class("card-badge-web"),
                    _ => type_lbl.add_css_class("card-badge-scene"),
                }
                label_row.append(&type_lbl);

                let status_badge = if item.local_dir.is_some() {
                    let b = Label::new(Some("✓ BAIXADO"));
                    b.add_css_class("card-badge-active");
                    b
                } else if pending_ref.borrow().contains(&item.published_file_id)
                    || item.subscribed_in_acf
                {
                    let b = Label::new(Some("⏳ STEAM"));
                    b.add_css_class("card-badge-scene");
                    b
                } else {
                    let b = Label::new(Some(&format!("♥ {}", format_compact_count(item.subscriptions))));
                    b.add_css_class("card-badge-scene");
                    b
                };
                label_row.append(&status_badge);
                card_item.append(&label_row);

                let click = GestureClick::new();
                let item_c = item.clone();
                let sel_c = Rc::clone(&sel_ref);
                let cards_c = Rc::clone(&cards_ref);
                let sync_h = Rc::clone(&sync_hero);
                let apply_d = Rc::clone(&apply_dir);
                let win_q = win_c.clone();
                click.connect_released(move |_, n_press, _, _| {
                    *sel_c.borrow_mut() = Some(item_c.clone());
                    for entry in cards_c.borrow().iter() {
                        if entry.id == item_c.published_file_id {
                            entry.container.add_css_class("selected");
                        } else {
                            entry.container.remove_css_class("selected");
                        }
                    }
                    sync_h(&item_c);
                    if n_press >= 2 {
                        if let Some(dir) = find_workshop_item_dir(&item_c.published_file_id)
                            .or_else(|| item_c.local_dir.clone())
                        {
                            apply_d(&dir);
                            win_q.close();
                            std::thread::sleep(Duration::from_millis(60));
                            std::process::exit(0);
                        }
                    }
                });
                card_item.add_controller(click);

                let child = FlowBoxChild::new();
                child.set_child(Some(&card_item));
                fb.append(&child);

                cards_ref.borrow_mut().push(WorkshopCardWidget {
                    id: item.published_file_id.clone(),
                    child,
                    container: card_item,
                    pic,
                    thumb_path: item.thumb_cache_path.clone(),
                    badge: status_badge,
                    item,
                });
            }

            sync_visible_card_thumbs(&sc, &cards_ref.borrow());
            {
                let sc_idle = sc.clone();
                let cards_idle = Rc::clone(&cards_ref);
                glib::idle_add_local_once(move || {
                    sync_visible_card_thumbs(&sc_idle, &cards_idle.borrow());
                });
            }

            if !thumb_jobs.is_empty() {
                in_flight_t.set(in_flight_t.get().saturating_add(1));
                let tx_t = tx_thumb_base.clone();
                std::thread::spawn(move || {
                    // Prioritize first 9 cards (visible 3x3 viewport) in one HTTP/2 burst,
                    // then stream remaining offscreen rows without delaying what is on screen.
                    let first_wave_len = thumb_jobs.len().min(9);
                    let (visible_wave, rest_wave) = thumb_jobs.split_at(first_wave_len);
                    download_thumbs_batch_streaming(visible_wave, |id| {
                        let _ = tx_t.send(AsyncMsg::ThumbReady { seq: cur_seq, id });
                    });
                    for chunk in rest_wave.chunks(12) {
                        download_thumbs_batch_streaming(chunk, |id| {
                            let _ = tx_t.send(AsyncMsg::ThumbReady { seq: cur_seq, id });
                        });
                    }
                    prune_thumb_cache(MAX_WORKSHOP_THUMB_CACHE_FILES);
                    let _ = tx_t.send(AsyncMsg::ThumbBatchDone);
                });
                if let Some(p) = pump_h.borrow().as_ref() {
                    p();
                }
            }
        })
    };

    let dispatch_subscribe = {
        let tx_s = tx_async.clone();
        let st_lbl = status_lbl.clone();
        let in_fl = Rc::clone(&in_flight);
        let pump_holder = Rc::clone(&ensure_async_pump);
        Rc::new(move |id: String, subscribe: bool| {
            st_lbl.set_text(if subscribe {
                ":: Enviando inscrição para sua conta Steam..."
            } else {
                ":: Cancelando inscrição na sua conta Steam..."
            });
            in_fl.set(in_fl.get().saturating_add(1));
            let tx_c = tx_s.clone();
            std::thread::spawn(move || {
                let res = workshop_set_subscribed(&id, subscribe);
                let _ = tx_c.send(AsyncMsg::SubscribeDone { id, subscribe, res });
            });
            if let Some(p) = pump_holder.borrow().as_ref() {
                p();
            }
        })
    };

    let start_qr_flow = {
        let qr_c = qr_card.clone();
        let qr_st = qr_status_lbl.clone();
        let qr_url_ref = Rc::clone(&qr_matrix_url);
        let qr_canv = qr_canvas.clone();
        let tx_q = tx_async.clone();
        let in_fl = Rc::clone(&in_flight);
        let pump_holder = Rc::clone(&ensure_async_pump);
        Rc::new(move || {
            *qr_url_ref.borrow_mut() = None;
            qr_canv.queue_draw();
            qr_st.set_text(":: Solicitando QR Code oficial da Steam...");
            qr_c.set_visible(true);
            in_fl.set(in_fl.get().saturating_add(1));
            let tx_c = tx_q.clone();
            std::thread::spawn(move || {
                let _ = tx_c.send(AsyncMsg::QrStarted(start_qr_auth()));
            });
            if let Some(p) = pump_holder.borrow().as_ref() {
                p();
            }
        })
    };

    // Event-driven async pump: exits cleanly (ControlFlow::Break) when idle.
    {
        let poll_act = Rc::clone(&poll_active);
        let in_fl_p = Rc::clone(&in_flight);
        let rx_c = Rc::clone(&rx_rc);
        let seq_c = Rc::clone(&browse_seq);
        let cache_c = Rc::clone(&page_cache);
        let items_c = Rc::clone(&items_list);
        let cards_c = Rc::clone(&card_widgets);
        let sc_p = scroll.clone();
        let sel_c = Rc::clone(&selected_ws);
        let st_lbl = status_lbl.clone();
        let reb_grid = Rc::clone(&rebuild_grid);
        let sync_h = Rc::clone(&sync_hero_for_workshop);
        let qr_c = qr_card.clone();
        let qr_st = qr_status_lbl.clone();
        let qr_sess = Rc::clone(&active_qr);
        let qr_url = Rc::clone(&qr_matrix_url);
        let qr_canv = qr_canvas.clone();
        let qr_poll_on = Rc::clone(&qr_poll_active);
        let auth_c = Rc::clone(&auth_session);
        let sync_acct = Rc::clone(&sync_account_ui);
        let pend_dl = Rc::clone(&pending_download_ids);
        let pend_sub = Rc::clone(&pending_subscribe_after_login);
        let ref_badges = Rc::clone(&refresh_card_badges);
        let watch_dl = Rc::clone(&start_download_watcher);
        let disp_sub = Rc::clone(&dispatch_subscribe);
        let start_qr_retry = Rc::clone(&start_qr_flow);
        let tx_pump = tx_async.clone();

        *ensure_async_pump.borrow_mut() = Some(Rc::new(move || {
            if poll_act.get() {
                return;
            }
            poll_act.set(true);
            let poll_act_t = Rc::clone(&poll_act);
            let in_fl_t = Rc::clone(&in_fl_p);
            let rx_t = Rc::clone(&rx_c);
            let seq_t = Rc::clone(&seq_c);
            let cache_t = Rc::clone(&cache_c);
            let items_t = Rc::clone(&items_c);
            let cards_t = Rc::clone(&cards_c);
            let sc_t = sc_p.clone();
            let sel_t = Rc::clone(&sel_c);
            let st_t = st_lbl.clone();
            let reb_t = Rc::clone(&reb_grid);
            let sync_h_t = Rc::clone(&sync_h);
            let qr_c_t = qr_c.clone();
            let qr_st_t = qr_st.clone();
            let qr_sess_t = Rc::clone(&qr_sess);
            let qr_url_t = Rc::clone(&qr_url);
            let qr_canv_t = qr_canv.clone();
            let qr_poll_t = Rc::clone(&qr_poll_on);
            let auth_t = Rc::clone(&auth_c);
            let sync_acct_t = Rc::clone(&sync_acct);
            let pend_dl_t = Rc::clone(&pend_dl);
            let pend_sub_t = Rc::clone(&pend_sub);
            let ref_badges_t = Rc::clone(&ref_badges);
            let watch_dl_t = Rc::clone(&watch_dl);
            let disp_sub_t = Rc::clone(&disp_sub);
            let start_qr_t = Rc::clone(&start_qr_retry);
            let tx_t = tx_pump.clone();

            glib::timeout_add_local(Duration::from_millis(80), move || {
                let mut loaded_any_thumb = false;
                loop {
                    let msg = match rx_t.borrow().try_recv() {
                        Ok(m) => m,
                        Err(_) => break,
                    };
                    match msg {
                        AsyncMsg::BrowseDone { seq, query, res } => {
                            in_fl_t.set(in_fl_t.get().saturating_sub(1));
                            if seq != seq_t.get() {
                                continue;
                            }
                            match res {
                                Ok((list, from_cache)) => {
                                    cache_store_page(&cache_t, query, list.clone());
                                    if list.is_empty() {
                                        st_t.set_text(
                                            "Nenhum item encontrado para essa combinação de filtros.",
                                        );
                                    } else if from_cache {
                                        st_t.set_text(&format!(
                                            "{} itens (cache rápido • ↻ atualiza) — clique para pré-visualizar.",
                                            list.len()
                                        ));
                                    } else {
                                        st_t.set_text(&format!(
                                            "{} itens carregados — clique para pré-visualizar e inscrever.",
                                            list.len()
                                        ));
                                    }
                                    *items_t.borrow_mut() = list.clone();
                                    reb_t(list);
                                }
                                Err(err) => {
                                    st_t.set_text(&format!("✗ {err}"));
                                }
                            }
                        }
                        AsyncMsg::ThumbReady { seq, id } => {
                            if seq != seq_t.get() {
                                continue;
                            }
                            loaded_any_thumb = true;
                            if let Some(sel) = sel_t.borrow().as_ref() {
                                if sel.published_file_id == id {
                                    sync_h_t(sel);
                                }
                            }
                        }
                        AsyncMsg::ThumbBatchDone => {
                            in_fl_t.set(in_fl_t.get().saturating_sub(1));
                            loaded_any_thumb = true;
                        }
                        AsyncMsg::QrStarted(res) => {
                            in_fl_t.set(in_fl_t.get().saturating_sub(1));
                            match res {
                                Ok(sess) => {
                                    *qr_url_t.borrow_mut() = Some(sess.challenge_url.clone());
                                    qr_canv_t.queue_draw();
                                    let interval = sess.interval_secs;
                                    *qr_sess_t.borrow_mut() = Some(sess);
                                    qr_st_t.set_text(
                                        "1. Abra o app Steam Mobile  •  2. Escaneie o QR Code  •  3. Aprove no celular.",
                                    );
                                    if !qr_poll_t.get() {
                                        qr_poll_t.set(true);
                                        let qr_poll_flag = Rc::clone(&qr_poll_t);
                                        let qr_card_vis = qr_c_t.clone();
                                        let qr_sess_loop = Rc::clone(&qr_sess_t);
                                        let in_fl_loop = Rc::clone(&in_fl_t);
                                        let tx_poll = tx_t.clone();
                                        glib::timeout_add_local(
                                            Duration::from_secs(interval),
                                            move || {
                                                if !qr_poll_flag.get() || !qr_card_vis.is_visible()
                                                {
                                                    qr_poll_flag.set(false);
                                                    return glib::ControlFlow::Break;
                                                }
                                                let Some(cur_q) = qr_sess_loop.borrow().clone()
                                                else {
                                                    qr_poll_flag.set(false);
                                                    return glib::ControlFlow::Break;
                                                };
                                                in_fl_loop.set(in_fl_loop.get().saturating_add(1));
                                                let tx_inner = tx_poll.clone();
                                                std::thread::spawn(move || {
                                                    let _ = tx_inner.send(AsyncMsg::QrPolled(
                                                        poll_qr_auth(&cur_q),
                                                    ));
                                                });
                                                glib::ControlFlow::Continue
                                            },
                                        );
                                    }
                                }
                                Err(e) => {
                                    qr_st_t.set_text(&format!("✗ {e}"));
                                }
                            }
                        }
                        AsyncMsg::QrPolled(res) => {
                            in_fl_t.set(in_fl_t.get().saturating_sub(1));
                            if !qr_c_t.is_visible() {
                                continue;
                            }
                            match res {
                                Ok(SteamQrPollOutcome::Waiting {
                                    rotated_qr,
                                    phone_tapped,
                                }) => {
                                    if let Some((nc, nu)) = rotated_qr {
                                        if let Some(s) = qr_sess_t.borrow_mut().as_mut() {
                                            s.client_id = nc;
                                            s.challenge_url = nu.clone();
                                        }
                                        *qr_url_t.borrow_mut() = Some(nu);
                                        qr_canv_t.queue_draw();
                                    }
                                    if phone_tapped {
                                        qr_st_t.set_text(
                                            "📱 QR Code lido! Confirme o login no celular...",
                                        );
                                    }
                                }
                                Ok(SteamQrPollOutcome::Expired) => {
                                    qr_poll_t.set(false);
                                    qr_st_t.set_text(
                                        "⌛ QR Code expirou. Clique em Gerar Novo QR.",
                                    );
                                }
                                Ok(SteamQrPollOutcome::Authenticated(auth)) => {
                                    qr_poll_t.set(false);
                                    cache_t.borrow_mut().clear();
                                    clear_query_disk_cache();
                                    *auth_t.borrow_mut() = Some(auth.clone());
                                    qr_c_t.set_visible(false);
                                    sync_acct_t();
                                    st_t.set_text(&format!(
                                        "✓ Conectado à Steam como @{}!",
                                        auth.account_name
                                    ));
                                    if let Some(sub_id) = pend_sub_t.borrow_mut().take() {
                                        disp_sub_t(sub_id, true);
                                    }
                                }
                                Err(e) => {
                                    qr_poll_t.set(false);
                                    qr_st_t.set_text(&format!("✗ {e}"));
                                }
                            }
                        }
                        AsyncMsg::SubscribeDone { id, subscribe, res } => {
                            in_fl_t.set(in_fl_t.get().saturating_sub(1));
                            cache_t.borrow_mut().clear();
                            clear_query_disk_cache();
                            match res {
                                Ok(()) => {
                                    if subscribe {
                                        pend_dl_t.borrow_mut().insert(id.clone());
                                        if is_steam_client_running() {
                                            st_t.set_text(&format!(
                                                "✓ Inscrito no item {id}! Aguardando o cliente Steam concluir o download..."
                                            ));
                                        } else {
                                            st_t.set_text(&format!(
                                                "✓ Inscrito na nuvem Steam ({id})! Clique em '▶ Steam' acima para baixar."
                                            ));
                                        }
                                        ref_badges_t();
                                        watch_dl_t();
                                    } else {
                                        pend_dl_t.borrow_mut().remove(&id);
                                        st_t.set_text(&format!(
                                            "✓ Inscrição removida do item {id}."
                                        ));
                                        ref_badges_t();
                                    }
                                }
                                Err(e) if e == "CONECTE_STEAM" => {
                                    pend_dl_t.borrow_mut().remove(&id);
                                    *pend_sub_t.borrow_mut() = Some(id);
                                    st_t.set_text(
                                        "Conecte sua conta Steam pelo QR Code acima para inscrever.",
                                    );
                                    start_qr_t();
                                }
                                Err(e) => {
                                    pend_dl_t.borrow_mut().remove(&id);
                                    st_t.set_text(&format!("✗ {e}"));
                                    if e.contains("expirada") || e.contains("QR") {
                                        *auth_t.borrow_mut() = None;
                                        sync_acct_t();
                                        *pend_sub_t.borrow_mut() = Some(id);
                                        start_qr_t();
                                    }
                                    ref_badges_t();
                                }
                            }
                        }
                    }
                }
                if loaded_any_thumb {
                    sync_visible_card_thumbs(&sc_t, &cards_t.borrow());
                }
                if in_fl_t.get() == 0 && !qr_poll_t.get() {
                    poll_act_t.set(false);
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }));
    }

    let sync_filter_chrome: SharedCallback = Rc::new(RefCell::new(None));

    let fetch_workshop = {
        let seq_c = Rc::clone(&browse_seq);
        let q_c = Rc::clone(&query_state);
        let cache_c = Rc::clone(&page_cache);
        let force_net = Rc::clone(&force_next_network);
        let items_c = Rc::clone(&items_list);
        let reb_c = Rc::clone(&rebuild_grid);
        let st_lbl = status_lbl.clone();
        let pg_lbl = page_lbl.clone();
        let prev_b = prev_page_btn.clone();
        let tx_f = tx_async.clone();
        let in_fl = Rc::clone(&in_flight);
        let pump_h = Rc::clone(&ensure_async_pump);
        let chrome_h = Rc::clone(&sync_filter_chrome);
        Rc::new(move || {
            let bypass_cache = force_net.replace(false);
            let mut q = q_c.borrow().clone();
            q.page = q.page.max(1);
            pg_lbl.set_text(&format!("Pág. {}", q.page));
            prev_b.set_sensitive(q.page > 1);
            if let Some(sync_f) = chrome_h.borrow().as_ref() {
                sync_f();
            }

            if !bypass_cache {
                if let Some(cached) = cache_lookup_page(&cache_c, &q) {
                    let next_seq = seq_c.get().wrapping_add(1);
                    seq_c.set(next_seq);
                    st_lbl.set_text(&format!(
                        "{} itens (cache rápido) — clique para pré-visualizar e inscrever.",
                        cached.len()
                    ));
                    *items_c.borrow_mut() = cached.clone();
                    reb_c(cached);
                    return;
                }
            }

            let next_seq = seq_c.get().wrapping_add(1);
            seq_c.set(next_seq);
            st_lbl.set_text(if q.source == WorkshopSourceMode::MySubscribed {
                ":: Carregando seus inscritos da Oficina (431960)..."
            } else {
                ":: Consultando Oficina Steam (431960)..."
            });
            in_fl.set(in_fl.get().saturating_add(1));
            let tx_w = tx_f.clone();
            let q_send = q.clone();
            let use_disk = !bypass_cache;
            std::thread::spawn(move || {
                let res = browse_workshop_items_with_options(&q_send, use_disk);
                let _ = tx_w.send(AsyncMsg::BrowseDone {
                    seq: next_seq,
                    query: q_send,
                    res,
                });
            });
            if let Some(pump) = pump_h.borrow().as_ref() {
                pump();
            }
        })
    };

    // Wire Primary Strip (Sort, Type, Quick Faixa Pill, Drawer Toggle)
    let sort_defs = [
        ("🔥 Alta", WorkshopSort::Trend),
        ("★ Melhores", WorkshopSort::TopRated),
        ("🕒 Recentes", WorkshopSort::MostRecent),
    ];
    let sync_sort_ui = {
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        build_chip_strip(
            &sort_box,
            &sort_defs,
            WorkshopSort::Trend,
            Rc::new(move |val| {
                {
                    let mut q = q_ref.borrow_mut();
                    q.sort = val;
                    q.page = 1;
                }
                f_ref();
            }),
        )
    };

    let tag_defs = [
        ("Todos", WorkshopTagFilter::All),
        ("󰐌 Cena", WorkshopTagFilter::Scene),
        ("🎬 Vídeo", WorkshopTagFilter::Video),
        ("󰖟 Web", WorkshopTagFilter::Web),
    ];
    let sync_type_ui = {
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        build_chip_strip(
            &type_box,
            &tag_defs,
            WorkshopTagFilter::All,
            Rc::new(move |val| {
                {
                    let mut q = q_ref.borrow_mut();
                    q.tag = val;
                    q.page = 1;
                }
                f_ref();
            }),
        )
    };

    // Wire Filter Drawer Strips
    let maturity_defs = [
        ("🛡 Segura (SFW)", WorkshopMaturity::Safe),
        ("🌐 Tudo (+18 incl.)", WorkshopMaturity::All),
        ("⚠ Sugestivo", WorkshopMaturity::Questionable),
        ("🔞 18+ (Mature)", WorkshopMaturity::Mature),
    ];
    let sync_maturity_ui = {
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        build_chip_strip(
            &maturity_chips_box,
            &maturity_defs,
            WorkshopMaturity::Safe,
            Rc::new(move |val| {
                {
                    let mut q = q_ref.borrow_mut();
                    q.maturity = val;
                    q.page = 1;
                }
                f_ref();
            }),
        )
    };

    let period_defs = [
        ("Padrão", WorkshopPeriod::Default),
        ("Hoje", WorkshopPeriod::Today),
        ("7 dias", WorkshopPeriod::Week),
        ("30 dias", WorkshopPeriod::Month),
        ("1 ano", WorkshopPeriod::Year),
        ("Sempre", WorkshopPeriod::AllTime),
    ];
    let sync_period_ui = {
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        build_chip_strip(
            &period_chips_box,
            &period_defs,
            WorkshopPeriod::Default,
            Rc::new(move |val| {
                {
                    let mut q = q_ref.borrow_mut();
                    q.period = val;
                    q.page = 1;
                }
                f_ref();
            }),
        )
    };

    let mut res_defs: Vec<(String, WorkshopResolution)> = vec![
        ("Qualquer".to_string(), WorkshopResolution::Any),
    ];
    if let (Some((mw, mh)), Some(_)) = (monitor_res, monitor_steam_tag) {
        res_defs.push((
            format!("Monitor ({mw}×{mh})"),
            WorkshopResolution::PrimaryMonitor,
        ));
    }
    res_defs.extend([
        ("1080p".to_string(), WorkshopResolution::Fhd1080),
        ("1440p".to_string(), WorkshopResolution::Qhd1440),
        ("4K".to_string(), WorkshopResolution::Uhd4K),
        ("Ultrawide".to_string(), WorkshopResolution::Ultrawide3440),
        ("Retrato".to_string(), WorkshopResolution::Portrait1080),
    ]);
    let res_refs: Vec<(&str, WorkshopResolution)> = res_defs
        .iter()
        .map(|(lbl, val)| (lbl.as_str(), *val))
        .collect();
    let sync_res_ui = {
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        build_chip_strip(
            &res_chips_box,
            &res_refs,
            WorkshopResolution::Any,
            Rc::new(move |val| {
                {
                    let mut q = q_ref.borrow_mut();
                    q.resolution = val;
                    q.page = 1;
                }
                f_ref();
            }),
        )
    };

    let genre_defs = [
        ("Todos", WorkshopGenre::Any),
        ("Anime", WorkshopGenre::Anime),
        ("Cyberpunk", WorkshopGenre::Cyberpunk),
        ("Abstract", WorkshopGenre::Abstract),
        ("Sci-Fi", WorkshopGenre::SciFi),
        ("Natureza", WorkshopGenre::Nature),
        ("Pixel art", WorkshopGenre::PixelArt),
        ("Áudio Reativo", WorkshopGenre::AudioResponsive),
        ("Interativo", WorkshopGenre::Interactive),
        ("Relaxing", WorkshopGenre::Relaxing),
        ("Retro", WorkshopGenre::Retro),
        ("Espaço", WorkshopGenre::Space),
    ];
    let genre_btns: Rc<RefCell<Vec<(WorkshopGenre, Button)>>> =
        Rc::new(RefCell::new(Vec::with_capacity(genre_defs.len())));
    for (idx, (label, val)) in genre_defs.iter().enumerate() {
        let btn = Button::with_label(label);
        btn.add_css_class("category-chip");
        btn.add_css_class("compact-chip");
        if idx == 0 {
            btn.add_css_class("active");
        }
        let g_val = *val;
        let q_ref = Rc::clone(&query_state);
        let f_ref = Rc::clone(&fetch_workshop);
        let g_btns = Rc::clone(&genre_btns);
        btn.connect_clicked(move |_| {
            {
                let mut q = q_ref.borrow_mut();
                q.genre = g_val;
                q.page = 1;
            }
            for (bv, b) in g_btns.borrow().iter() {
                if *bv == g_val {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            f_ref();
        });
        genre_btns.borrow_mut().push((g_val, btn.clone()));
        genre_flow.insert(&btn, -1);
    }

    // Wire Bidirectional Filter Chrome Sync
    {
        let q_c = Rc::clone(&query_state);
        let mat_btn = maturity_quick_btn.clone();
        let flt_btn = filters_toggle_btn.clone();
        let rev_c = filter_revealer.clone();
        let s_box = sort_box.clone();
        let p_row = period_row.clone();
        let src_exp = src_explore_btn.clone();
        let src_sub = src_subs_btn.clone();
        let exe_sw = hide_exe_switch.clone();
        let sync_mat = Rc::clone(&sync_maturity_ui);
        let sync_per = Rc::clone(&sync_period_ui);
        let sync_res = Rc::clone(&sync_res_ui);
        let sync_sort = Rc::clone(&sync_sort_ui);
        let sync_type = Rc::clone(&sync_type_ui);
        let g_btns = Rc::clone(&genre_btns);

        *sync_filter_chrome.borrow_mut() = Some(Rc::new(move || {
            let q = q_c.borrow().clone();
            let is_explore = q.source == WorkshopSourceMode::Explore;
            if is_explore {
                src_exp.add_css_class("active");
                src_sub.remove_css_class("active");
            } else {
                src_sub.add_css_class("active");
                src_exp.remove_css_class("active");
            }
            s_box.set_visible(is_explore);
            p_row.set_visible(is_explore && q.sort != WorkshopSort::MostRecent);

            mat_btn.set_label(q.maturity.short_label());
            mat_btn.remove_css_class("card-badge-xray");
            mat_btn.remove_css_class("active");
            match q.maturity {
                WorkshopMaturity::Safe => {}
                WorkshopMaturity::All => mat_btn.add_css_class("active"),
                WorkshopMaturity::Mature | WorkshopMaturity::Questionable => {
                    mat_btn.add_css_class("card-badge-xray");
                }
            }

            let adv_n = q.active_advanced_count();
            if adv_n > 0 {
                flt_btn.set_label(&format!("🎛 Filtros ({adv_n})"));
            } else {
                flt_btn.set_label("🎛 Filtros");
            }
            if adv_n > 0 || rev_c.reveals_child() {
                flt_btn.add_css_class("active");
            } else {
                flt_btn.remove_css_class("active");
            }

            if exe_sw.is_active() != q.exclude_apps {
                exe_sw.set_active(q.exclude_apps);
            }
            sync_sort(q.sort);
            sync_type(q.tag);
            sync_mat(q.maturity);
            sync_per(q.period);
            sync_res(q.resolution);
            for (bv, b) in g_btns.borrow().iter() {
                if *bv == q.genre {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
        }));
    }

    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        maturity_quick_btn.connect_clicked(move |_| {
            {
                let mut q = q_c.borrow_mut();
                q.maturity = q.maturity.next_cycle();
                q.page = 1;
            }
            f_c();
        });
    }
    {
        let rev_c = filter_revealer.clone();
        let ch_h = Rc::clone(&sync_filter_chrome);
        filters_toggle_btn.connect_clicked(move |_| {
            rev_c.set_reveal_child(!rev_c.reveals_child());
            if let Some(sync_f) = ch_h.borrow().as_ref() {
                sync_f();
            }
        });
    }
    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        hide_exe_switch.connect_active_notify(move |sw| {
            let desired = sw.is_active();
            if q_c.borrow().exclude_apps == desired {
                return;
            }
            {
                let mut q = q_c.borrow_mut();
                q.exclude_apps = desired;
                q.page = 1;
            }
            f_c();
        });
    }
    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        reset_filters_btn.connect_clicked(move |_| {
            {
                let mut q = q_c.borrow_mut();
                let source = q.source;
                let search = q.search.clone();
                *q = WorkshopBrowseQuery {
                    source,
                    search,
                    ..WorkshopBrowseQuery::default()
                };
            }
            f_c();
        });
    }

    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        src_explore_btn.connect_clicked(move |_| {
            {
                let mut q = q_c.borrow_mut();
                if q.source == WorkshopSourceMode::Explore {
                    return;
                }
                q.source = WorkshopSourceMode::Explore;
                q.page = 1;
            }
            f_c();
        });
    }
    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        src_subs_btn.connect_clicked(move |_| {
            {
                let mut q = q_c.borrow_mut();
                if q.source == WorkshopSourceMode::MySubscribed {
                    return;
                }
                q.source = WorkshopSourceMode::MySubscribed;
                q.page = 1;
            }
            f_c();
        });
    }

    chips_bar.append(&sort_box);
    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_size_request(4, 1);
    chips_bar.append(&spacer);
    chips_bar.append(&type_box);
    chips_bar.append(&maturity_quick_btn);
    chips_bar.append(&filters_toggle_btn);
    chips_bar.append(&pagination_box);

    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        prev_page_btn.connect_clicked(move |_| {
            let changed = {
                let mut q = q_c.borrow_mut();
                if q.page > 1 {
                    q.page -= 1;
                    true
                } else {
                    false
                }
            };
            if changed {
                f_c();
            }
        });
    }
    {
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        next_page_btn.connect_clicked(move |_| {
            {
                let mut q = q_c.borrow_mut();
                q.page = q.page.saturating_add(1);
            }
            f_c();
        });
    }

    {
        let st_btn = steam_start_btn.clone();
        let st_lbl = status_lbl.clone();
        steam_start_btn.connect_clicked(move |_| {
            launch_steam_silent();
            st_btn.set_visible(false);
            st_lbl.set_text(":: Iniciando cliente Steam em 2º plano para baixar itens...");
        });
    }
    {
        let sq = Rc::clone(&start_qr_flow);
        connect_qr_btn.connect_clicked(move |_| sq());
    }
    {
        let sq = Rc::clone(&start_qr_flow);
        qr_regen_btn.connect_clicked(move |_| sq());
    }
    {
        let qr_c = qr_card.clone();
        let qr_poll_f = Rc::clone(&qr_poll_active);
        let pend_sub = Rc::clone(&pending_subscribe_after_login);
        qr_cancel_btn.connect_clicked(move |_| {
            qr_poll_f.set(false);
            qr_c.set_visible(false);
            *pend_sub.borrow_mut() = None;
        });
    }
    {
        let auth_c = Rc::clone(&auth_session);
        let cache_c = Rc::clone(&page_cache);
        let sync_acct = Rc::clone(&sync_account_ui);
        let qr_c = qr_card.clone();
        let qr_poll_f = Rc::clone(&qr_poll_active);
        let st_lbl = status_lbl.clone();
        let q_c = Rc::clone(&query_state);
        let f_c = Rc::clone(&fetch_workshop);
        logout_btn.connect_clicked(move |_| {
            clear_saved_steam_session();
            clear_query_disk_cache();
            cache_c.borrow_mut().clear();
            *auth_c.borrow_mut() = None;
            qr_poll_f.set(false);
            qr_c.set_visible(false);
            sync_acct();
            st_lbl.set_text("Sessão Steam desconectada e cookies locais removidos.");
            if q_c.borrow().source == WorkshopSourceMode::MySubscribed {
                f_c();
            }
        });
    }
    {
        let cache_c = Rc::clone(&page_cache);
        let force_net = Rc::clone(&force_next_network);
        let ref_b = Rc::clone(&refresh_card_badges);
        let fetch_c = Rc::clone(&fetch_workshop);
        let sync_acct = Rc::clone(&sync_account_ui);
        refresh_ws_btn.connect_clicked(move |_| {
            cache_c.borrow_mut().clear();
            clear_query_disk_cache();
            force_net.set(true);
            sync_acct();
            ref_b();
            std::thread::spawn(|| {
                let _ = scan_wallpapers_with_options(true);
            });
            fetch_c();
        });
    }

    {
        let sel_c = Rc::clone(&selected_ws);
        let disp_sub = Rc::clone(&dispatch_subscribe);
        let apply_d = Rc::clone(&on_apply_downloaded_dir);
        let win_c = window.clone();
        let pend_dl = Rc::clone(&pending_download_ids);
        let auth_c = Rc::clone(&auth_session);
        let pend_sub = Rc::clone(&pending_subscribe_after_login);
        let sq = Rc::clone(&start_qr_flow);
        let sync_h = Rc::clone(&sync_hero_for_workshop);
        let watch_d = Rc::clone(&start_download_watcher);
        let st_lbl = status_lbl.clone();
        let sync_acct = Rc::clone(&sync_account_ui);

        hero_rc.ws_primary_btn.connect_clicked(move |_| {
            let Some(item) = sel_c.borrow().clone() else {
                return;
            };
            if let Some(dir) =
                find_workshop_item_dir(&item.published_file_id).or_else(|| item.local_dir.clone())
            {
                if has_live_support && !item.is_application() {
                    apply_d(&dir);
                    win_c.close();
                    std::thread::sleep(Duration::from_millis(60));
                    std::process::exit(0);
                } else {
                    let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                }
                return;
            }
            if pend_dl.borrow().contains(&item.published_file_id) || item.subscribed_in_acf {
                if !is_steam_client_running() {
                    launch_steam_silent();
                    sync_acct();
                    st_lbl.set_text(":: Iniciando Steam em 2º plano para baixar o item...");
                } else {
                    open_steam_uri("steam://open/downloads");
                }
                watch_d();
                return;
            }
            if auth_c.borrow().is_none() {
                *pend_sub.borrow_mut() = Some(item.published_file_id.clone());
                st_lbl.set_text("Conecte sua conta Steam pelo QR Code abaixo para inscrever.");
                sq();
                return;
            }
            let id = item.published_file_id.clone();
            pend_dl.borrow_mut().insert(id.clone());
            sync_h(&item);
            disp_sub(id, true);
        });
    }
    {
        let sel_c = Rc::clone(&selected_ws);
        let disp_sub = Rc::clone(&dispatch_subscribe);
        hero_rc.ws_unsub_btn.connect_clicked(move |_| {
            let Some(item) = sel_c.borrow().clone() else {
                return;
            };
            disp_sub(item.published_file_id, false);
        });
    }
    {
        let sel_c = Rc::clone(&selected_ws);
        hero_rc.ws_open_steam_btn.connect_clicked(move |_| {
            let Some(item) = sel_c.borrow().clone() else {
                return;
            };
            open_steam_uri(&format!(
                "steam://url/CommunityFilePage/{}",
                item.published_file_id
            ));
        });
    }

    root_view.append(&acct_card);
    root_view.append(&qr_card);
    root_view.append(&chips_bar);
    root_view.append(&filter_revealer);
    root_view.append(&status_lbl);
    root_view.append(&scroll);

    let ensure_loaded_fn = {
        let loaded = Rc::clone(&loaded_once);
        let fetch_c = Rc::clone(&fetch_workshop);
        let sync_acct = Rc::clone(&sync_account_ui);
        let sc_e = scroll.clone();
        let cards_e = Rc::clone(&card_widgets);
        Rc::new(move || {
            sync_acct();
            if !loaded.get() {
                loaded.set(true);
                fetch_c();
            } else {
                sync_visible_card_thumbs(&sc_e, &cards_e.borrow());
            }
        })
    };

    let search_fn = {
        let q_c = Rc::clone(&query_state);
        let fetch_c = Rc::clone(&fetch_workshop);
        Rc::new(move |query: String| {
            {
                let mut q = q_c.borrow_mut();
                q.search = query;
                q.page = 1;
            }
            fetch_c();
        })
    };

    let clear_search_if_active_fn = {
        let q_c = Rc::clone(&query_state);
        let fetch_c = Rc::clone(&fetch_workshop);
        Rc::new(move || {
            let changed = {
                let mut q = q_c.borrow_mut();
                if q.search.is_empty() {
                    false
                } else {
                    q.search.clear();
                    q.page = 1;
                    true
                }
            };
            if changed {
                fetch_c();
            }
        })
    };

    let clear_selection_fn = {
        let sel_c = Rc::clone(&selected_ws);
        let show_loc = Rc::clone(&show_local_actions);
        let cards_c = Rc::clone(&card_widgets);
        Rc::new(move || {
            *sel_c.borrow_mut() = None;
            for entry in cards_c.borrow().iter() {
                entry.container.remove_css_class("selected");
            }
            show_loc();
        })
    };

    let sync_count_fn = {
        let items_c = Rc::clone(&items_list);
        let count_b = hero_rc.count_badge.clone();
        Rc::new(move || {
            count_b.set_text(&format!("{} Oficina", items_c.borrow().len()));
        })
    };

    let release_textures_fn = {
        let cards_c = Rc::clone(&card_widgets);
        Rc::new(move || {
            release_all_card_thumbs(&cards_c.borrow());
        })
    };

    WorkshopController {
        root_view,
        ensure_loaded_fn,
        search_fn,
        clear_search_if_active_fn,
        clear_selection_fn,
        sync_count_fn,
        release_textures_fn,
    }
}
