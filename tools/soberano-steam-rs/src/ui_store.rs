//! Phase 1: Full Native Zero-CEF Steam Store Explorer (144,000+ games, filters,
//! 430 localized PT-BR tags, Top Sellers BR, Live Concurrent Charts, Coming Soon,
//! Wishlist) and Full Rich Native Game Page (Screenshot Gallery + Fullscreen Lightbox,
//! Native Hardware Trailer Playback via mpv/GStreamer, Editions, DLCs, Requirements,
//! Live Reviews, ProtonDB, Achievements & News).

use crate::cm;
use crate::library::{LocalSteamEnvironment, SoberanoSteamConfig};
use crate::store_api::{
    self, AppNewsItem, ArtKind, ProtonDbSummary, StoreAppDetails, StoreBrowseQuery, StoreCard,
    StoreCatalogPage, StoreSection, StoreSort, StoreTag,
};
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, DropDown, Entry, FlowBox, Label, Orientation,
    Picture, PolicyType, ScrolledWindow, SelectionMode, Separator, Stack, StringList, Window,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::Duration;

pub struct StoreTabHandle {
    pub widget: GtkBox,
    pub ensure_loaded: Rc<dyn Fn()>,
    pub open_app_page: Rc<dyn Fn(u32, String)>,
    pub refresh_appearance: Rc<dyn Fn()>,
}

enum StoreMsg {
    PageLoaded {
        req_id: u64,
        append: bool,
        res: Result<StoreCatalogPage, String>,
    },
    TagsLoaded(Vec<StoreTag>),
    HeaderArtReady(u32, PathBuf),
    DetailsLoaded {
        app_id: u32,
        res: Result<StoreAppDetails, String>,
    },
    ProtonDbReady(u32, Option<ProtonDbSummary>),
    DlcBatchReady(u32, Vec<StoreCard>),
    NewsReady(u32, Vec<AppNewsItem>),
    ShotThumbReady {
        app_id: u32,
        idx: usize,
        path: PathBuf,
    },
    ShotFullReady {
        app_id: u32,
        idx: usize,
        path: PathBuf,
    },
}

fn load_texture_scaled(path: &Path, width: i32, height: i32) -> Option<gdk::Texture> {
    let pb = gdk_pixbuf::Pixbuf::from_file_at_scale(path, width, height, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pb))
}

fn launch_native_trailer(stream_url: &str, title: &str) -> Result<&'static str, String> {
    if stream_url.is_empty() {
        return Err("URL de vídeo indisponível.".to_string());
    }
    let candidates: &[(&str, Vec<String>)] = &[
        (
            "mpv",
            vec![
                "--hwdec=auto-safe".into(),
                "--force-window=yes".into(),
                "--keep-open=no".into(),
                format!("--title=Soberano Steam Trailer — {title}"),
                stream_url.to_string(),
            ],
        ),
        ("gst-play-1.0", vec![stream_url.to_string()]),
        ("ffplay", vec!["-autoexit".into(), stream_url.to_string()]),
        ("vlc", vec![stream_url.to_string()]),
    ];
    for (bin, args) in candidates {
        if let Ok(path) = which_in_path(bin) {
            if std::process::Command::new(path).args(args).spawn().is_ok() {
                return Ok(bin);
            }
        }
    }
    std::process::Command::new("xdg-open")
        .arg(stream_url)
        .spawn()
        .map_err(|e| format!("Falha ao reproduzir trailer: {e}"))?;
    Ok("xdg-open")
}

fn which_in_path(bin: &str) -> Result<PathBuf, ()> {
    let path_var = std::env::var_os("PATH").ok_or(())?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(())
}

fn open_fullscreen_lightbox(
    parent: &ApplicationWindow,
    title: &str,
    shots: Vec<(String, PathBuf)>,
    start_idx: usize,
    rt: Arc<tokio::runtime::Runtime>,
    http: Arc<reqwest::Client>,
    app_id: u32,
) {
    if shots.is_empty() {
        return;
    }
    let modal = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(&format!("{title} — Capturas em Alta Resolução"))
        .default_width(1160)
        .default_height(720)
        .build();
    modal.add_css_class("steam-window");

    let root = GtkBox::new(Orientation::Vertical, 10);
    root.add_css_class("steam-root");
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(14);
    root.set_margin_end(14);

    let top = GtkBox::new(Orientation::Horizontal, 8);
    let idx_lbl = Label::new(None);
    idx_lbl.add_css_class("steam-h2");
    idx_lbl.set_hexpand(true);
    idx_lbl.set_halign(Align::Start);
    let btn_prev = Button::with_label("← Anterior");
    btn_prev.add_css_class("steam-secondary-btn");
    let btn_next = Button::with_label("Próxima →");
    btn_next.add_css_class("steam-secondary-btn");
    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("steam-primary-btn");
    top.append(&idx_lbl);
    top.append(&btn_prev);
    top.append(&btn_next);
    top.append(&btn_close);
    root.append(&top);

    let pic = Picture::new();
    pic.set_hexpand(true);
    pic.set_vexpand(true);
    pic.set_can_shrink(true);
    pic.set_content_fit(gtk4::ContentFit::Contain);
    root.append(&pic);

    modal.set_child(Some(&root));

    let cur_idx = Rc::new(RefCell::new(start_idx.min(shots.len() - 1)));
    let shots_rc = Rc::new(shots);
    let (ltx, lrx) = std_mpsc::channel::<(usize, PathBuf)>();

    let show_cur = {
        let cur_r = Rc::clone(&cur_idx);
        let sh_r = Rc::clone(&shots_rc);
        let pic_c = pic.clone();
        let lbl_c = idx_lbl.clone();
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let title_s = title.to_string();
        Rc::new(move || {
            let idx = *cur_r.borrow();
            let total = sh_r.len();
            lbl_c.set_text(&format!("{title_s}  •  Captura {} de {total}", idx + 1));
            let (full_url, fallback_thumb) = &sh_r[idx];
            let full_cache =
                cm::ensure_cache_dir("shots").join(format!("{app_id}_full_{idx}.jpg"));
            if full_cache.is_file() {
                if let Some(tex) = load_texture_scaled(&full_cache, 1600, 900) {
                    pic_c.set_paintable(Some(&tex));
                    return;
                }
            }
            if fallback_thumb.is_file() {
                if let Some(tex) = load_texture_scaled(fallback_thumb, 1280, 720) {
                    pic_c.set_paintable(Some(&tex));
                }
            }
            let h2 = Arc::clone(&http_c);
            let url2 = full_url.clone();
            let tx2 = ltx.clone();
            rt_c.spawn(async move {
                if let Some(p) =
                    store_api::fetch_or_cached_url(&h2, "shots", &format!("{app_id}_full_{idx}"), &url2)
                        .await
                {
                    let _ = tx2.send((idx, p));
                }
            });
        })
    };

    show_cur();

    {
        let cur_r = Rc::clone(&cur_idx);
        let len = shots_rc.len();
        let sc = Rc::clone(&show_cur);
        btn_prev.connect_clicked(move |_| {
            let mut i = cur_r.borrow_mut();
            *i = if *i == 0 { len - 1 } else { *i - 1 };
            drop(i);
            sc();
        });
    }
    {
        let cur_r = Rc::clone(&cur_idx);
        let len = shots_rc.len();
        let sc = Rc::clone(&show_cur);
        btn_next.connect_clicked(move |_| {
            let mut i = cur_r.borrow_mut();
            *i = (*i + 1) % len;
            drop(i);
            sc();
        });
    }
    {
        let m = modal.clone();
        btn_close.connect_clicked(move |_| m.close());
    }

    let modal_weak = modal.downgrade();
    let cur_p = Rc::clone(&cur_idx);
    let pic_p = pic.clone();
    glib::timeout_add_local(Duration::from_millis(80), move || {
        if modal_weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        while let Ok((idx, path)) = lrx.try_recv() {
            if *cur_p.borrow() == idx {
                if let Some(tex) = load_texture_scaled(&path, 1600, 900) {
                    pic_p.set_paintable(Some(&tex));
                }
            }
        }
        glib::ControlFlow::Continue
    });

    modal.present();
}

pub fn build_store_tab(
    win: &ApplicationWindow,
    rt: Arc<tokio::runtime::Runtime>,
    http: Arc<reqwest::Client>,
    cfg_state: Rc<RefCell<SoberanoSteamConfig>>,
    env_state: Rc<RefCell<LocalSteamEnvironment>>,
    on_jump_to_library: Rc<dyn Fn(u32, bool)>,
    on_toast: Rc<dyn Fn(String)>,
) -> StoreTabHandle {
    let (tx, rx) = std_mpsc::channel::<StoreMsg>();
    let outer = GtkBox::new(Orientation::Vertical, 0);
    outer.set_hexpand(true);
    outer.set_vexpand(true);

    let sub_stack = Stack::new();
    sub_stack.set_hexpand(true);
    sub_stack.set_vexpand(true);
    outer.append(&sub_stack);

    // =========================================================================
    // SUBVIEW A: FULL CATALOG EXPLORER (144,000+ GAMES, FILTERS, TAGS, CHARTS)
    // =========================================================================
    let browse_box = GtkBox::new(Orientation::Vertical, 10);
    browse_box.set_margin_top(12);
    browse_box.set_margin_bottom(12);
    browse_box.set_margin_start(16);
    browse_box.set_margin_end(16);

    // Row 1: Search bar + Sort dropdown
    let r1 = GtkBox::new(Orientation::Horizontal, 8);
    let search_entry = Entry::new();
    search_entry.add_css_class("steam-input");
    search_entry.set_hexpand(true);
    search_entry.set_placeholder_text(Some(
        "Pesquisar em toda a Loja Steam (144.000+ jogos, preços em BRL, zero navegador)...",
    ));
    let btn_search = Button::with_label("󰍉  Buscar");
    btn_search.add_css_class("steam-primary-btn");
    let btn_clear = Button::with_label("Limpar");
    btn_clear.add_css_class("steam-secondary-btn");
    let sort_dd = DropDown::new(
        Some(StringList::new(&[
            "Ordenar: Popularidade",
            "Mais Bem Avaliados",
            "Lançamentos Recentes",
            "Menor Preço (BRL)",
            "Maior Preço (BRL)",
        ])),
        gtk4::Expression::NONE,
    );
    r1.append(&search_entry);
    r1.append(&btn_search);
    r1.append(&btn_clear);
    r1.append(&sort_dd);
    browse_box.append(&r1);

    // Row 2: Store Section Tabs
    let sec_row = GtkBox::new(Orientation::Horizontal, 6);
    let btn_sec_explore = Button::with_label("󰖟  Explorar Tudo");
    let btn_sec_specials = Button::with_label("󰓛  Promoções");
    let btn_sec_top = Button::with_label("󰈸  Mais Vendidos BR");
    let btn_sec_live = Button::with_label("󰀎  Mais Jogados Agora");
    let btn_sec_soon = Button::with_label("󰃰  Em Breve");
    let btn_sec_free = Button::with_label("󰗡  Gratuitos");
    let btn_sec_wish = Button::with_label(&format!(
        "♥  Lista de Desejos ({})",
        cfg_state.borrow().wishlist.len()
    ));
    for b in [
        &btn_sec_explore,
        &btn_sec_specials,
        &btn_sec_top,
        &btn_sec_live,
        &btn_sec_soon,
        &btn_sec_free,
        &btn_sec_wish,
    ] {
        b.add_css_class("steam-chip");
        sec_row.append(b);
    }
    btn_sec_explore.add_css_class("active");
    browse_box.append(&sec_row);

    // Row 3: Quick Filters + 430 Localized Steam Tags
    let flt_row = GtkBox::new(Orientation::Horizontal, 6);
    let btn_flt_linux = Button::with_label("󰌽  Linux / SteamOS");
    let btn_flt_disc = Button::with_label("Só Promoções");
    let btn_flt_p30 = Button::with_label("Até R$ 30");
    let btn_flt_p80 = Button::with_label("Até R$ 80");
    for b in [&btn_flt_linux, &btn_flt_disc, &btn_flt_p30, &btn_flt_p80] {
        b.add_css_class("steam-chip");
        flt_row.append(b);
    }

    let tag_dd_list = StringList::new(&["Todas as Tags (430+)"]);
    let tag_dd = DropDown::new(Some(tag_dd_list.clone()), gtk4::Expression::NONE);
    flt_row.append(&tag_dd);
    browse_box.append(&flt_row);

    // Row 4: Horizontal quick genre chips
    let quick_tags_box = GtkBox::new(Orientation::Horizontal, 5);
    let quick_tags_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Automatic)
        .vscrollbar_policy(PolicyType::Never)
        .child(&quick_tags_box)
        .build();
    quick_tags_scroll.set_min_content_height(34);
    browse_box.append(&quick_tags_scroll);

    // Status strip
    let status_row = GtkBox::new(Orientation::Horizontal, 8);
    let status_lbl = Label::new(Some("Carregando catálogo completo da Loja Steam..."));
    status_lbl.add_css_class("steam-muted");
    status_lbl.set_halign(Align::Start);
    status_lbl.set_hexpand(true);
    status_row.append(&status_lbl);
    browse_box.append(&status_row);

    // Main Scrollable Grid + Pagination Footer
    let browse_scroll_inner = GtkBox::new(Orientation::Vertical, 12);
    let cards_flow = FlowBox::new();
    cards_flow.set_valign(Align::Start);
    cards_flow.set_selection_mode(SelectionMode::None);
    cards_flow.set_min_children_per_line(2);
    cards_flow.set_max_children_per_line(5);
    cards_flow.set_column_spacing(10);
    cards_flow.set_row_spacing(10);
    cards_flow.set_homogeneous(true);
    browse_scroll_inner.append(&cards_flow);

    let pager_row = GtkBox::new(Orientation::Horizontal, 10);
    pager_row.set_halign(Align::Center);
    pager_row.set_margin_top(6);
    pager_row.set_margin_bottom(12);
    let btn_load_more = Button::with_label("⬇  Carregar mais (+24 jogos)");
    btn_load_more.add_css_class("steam-primary-btn");
    btn_load_more.set_visible(false);
    let pager_lbl = Label::new(Some(""));
    pager_lbl.add_css_class("steam-muted");
    pager_row.append(&btn_load_more);
    pager_row.append(&pager_lbl);
    browse_scroll_inner.append(&pager_row);

    let browse_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&browse_scroll_inner)
        .build();
    browse_box.append(&browse_scroll);
    sub_stack.add_named(&browse_box, Some("browse"));

    // =========================================================================
    // SUBVIEW B: FULL NATIVE GAME STORE PAGE (ZERO BROWSER!)
    // =========================================================================
    let page_outer = GtkBox::new(Orientation::Vertical, 8);
    page_outer.set_margin_top(10);
    page_outer.set_margin_bottom(12);
    page_outer.set_margin_start(16);
    page_outer.set_margin_end(16);

    let page_topbar = GtkBox::new(Orientation::Horizontal, 10);
    let btn_back = Button::with_label("←  Voltar à Loja");
    btn_back.add_css_class("steam-secondary-btn");
    let page_crumb = Label::new(Some("Página do Jogo"));
    page_crumb.add_css_class("steam-h2");
    page_crumb.set_hexpand(true);
    page_crumb.set_xalign(0.0);
    page_crumb.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let page_appid_pill = Label::new(Some("AppID --"));
    page_appid_pill.add_css_class("steam-badge-neutral");
    let btn_open_web = Button::with_label("Checkout / Web Steam ↗");
    btn_open_web.add_css_class("steam-secondary-btn");
    page_topbar.append(&btn_back);
    page_topbar.append(&page_crumb);
    page_topbar.append(&page_appid_pill);
    page_topbar.append(&btn_open_web);
    page_outer.append(&page_topbar);

    let page_content = GtkBox::new(Orientation::Vertical, 14);
    let page_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&page_content)
        .build();
    page_outer.append(&page_scroll);
    sub_stack.add_named(&page_outer, Some("game_page"));

    // =========================================================================
    // INTERNAL STATE
    // =========================================================================
    let query_state = Rc::new(RefCell::new(StoreBrowseQuery::default()));
    let loaded_once = Rc::new(RefCell::new(false));
    let req_seq = Rc::new(RefCell::new(0u64));
    let displayed_cards: Rc<RefCell<Vec<StoreCard>>> = Rc::new(RefCell::new(Vec::new()));
    let total_matching = Rc::new(RefCell::new(0u64));
    let header_pictures: Rc<RefCell<HashMap<u32, Vec<Picture>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let all_tags_state: Rc<RefCell<Vec<StoreTag>>> = Rc::new(RefCell::new(Vec::new()));
    let tag_dd_updating = Rc::new(RefCell::new(false));

    // Active Game Page state
    let nav_history: Rc<RefCell<Vec<(u32, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let active_page_appid: Rc<RefCell<Option<u32>>> = Rc::new(RefCell::new(None));
    let active_details: Rc<RefCell<Option<StoreAppDetails>>> = Rc::new(RefCell::new(None));
    let active_shot_idx = Rc::new(RefCell::new(0usize));
    let shot_thumb_paths: Rc<RefCell<HashMap<usize, PathBuf>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let shot_thumb_pics: Rc<RefCell<HashMap<usize, Picture>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let shot_thumb_btns: Rc<RefCell<Vec<Button>>> = Rc::new(RefCell::new(Vec::new()));
    let active_preview_pic: Rc<RefCell<Option<Picture>>> = Rc::new(RefCell::new(None));
    let active_pdb_lbl: Rc<RefCell<Option<Label>>> = Rc::new(RefCell::new(None));
    let active_dlc_box: Rc<RefCell<Option<GtkBox>>> = Rc::new(RefCell::new(None));
    let active_news_box: Rc<RefCell<Option<GtkBox>>> = Rc::new(RefCell::new(None));
    let pdb_store_cache: Rc<RefCell<HashMap<u32, Option<ProtonDbSummary>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let news_store_cache: Rc<RefCell<HashMap<u32, Vec<AppNewsItem>>>> =
        Rc::new(RefCell::new(HashMap::new()));

    let refresh_wishlist_tab_label = {
        let btn_w = btn_sec_wish.clone();
        let cfg_r = Rc::clone(&cfg_state);
        Rc::new(move || {
            btn_w.set_label(&format!(
                "♥  Lista de Desejos ({})",
                cfg_r.borrow().wishlist.len()
            ));
        })
    };

    // Helper: Open Full Native Game Page inside Store Tab
    let open_game_page_internal: Rc<dyn Fn(u32, String, bool)> = {
        let sub_st = sub_stack.clone();
        let p_crumb = page_crumb.clone();
        let p_aid = page_appid_pill.clone();
        let p_cont = page_content.clone();
        let act_id = Rc::clone(&active_page_appid);
        let act_det = Rc::clone(&active_details);
        let hist_r = Rc::clone(&nav_history);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = tx.clone();
        Rc::new(move |app_id: u32, title: String, push_history: bool| {
            if push_history {
                if let Some(prev_id) = *act_id.borrow() {
                    if prev_id != app_id {
                        let prev_name = act_det
                            .borrow()
                            .as_ref()
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| format!("App {prev_id}"));
                        hist_r.borrow_mut().push((prev_id, prev_name));
                    }
                }
            }
            *act_id.borrow_mut() = Some(app_id);
            *act_det.borrow_mut() = None;
            p_crumb.set_text(&title);
            p_aid.set_text(&format!("AppID {app_id}"));
            sub_st.set_visible_child_name("game_page");

            while let Some(c) = p_cont.first_child() {
                p_cont.remove(&c);
            }
            let loading_card = GtkBox::new(Orientation::Vertical, 8);
            loading_card.add_css_class("steam-hero-card");
            let l1 = Label::new(Some(&format!("Carregando página completa de {title}...")));
            l1.add_css_class("steam-title");
            l1.set_halign(Align::Start);
            let l2 = Label::new(Some(
                "Buscando capturas em alta resolução, trailers HD, edições BRL, DLCs, requisitos de sistema, ProtonDB e notícias...",
            ));
            l2.add_css_class("steam-muted");
            l2.set_halign(Align::Start);
            l2.set_wrap(true);
            loading_card.append(&l1);
            loading_card.append(&l2);
            p_cont.append(&loading_card);

            let h1 = Arc::clone(&http_c);
            let t1 = tx_c.clone();
            rt_c.spawn(async move {
                let res = store_api::fetch_app_details(&h1, app_id).await;
                let _ = t1.send(StoreMsg::DetailsLoaded { app_id, res });
            });
            let h2 = Arc::clone(&http_c);
            let t2 = tx_c.clone();
            rt_c.spawn(async move {
                let pdb = store_api::fetch_protondb_tier(&h2, app_id).await;
                let _ = t2.send(StoreMsg::ProtonDbReady(app_id, pdb));
            });
            let h3 = Arc::clone(&http_c);
            let t3 = tx_c.clone();
            rt_c.spawn(async move {
                if let Ok(news) = store_api::fetch_app_news(&h3, app_id, 3).await {
                    let _ = t3.send(StoreMsg::NewsReady(app_id, news));
                }
            });
        })
    };

    // Helper: Trigger Store Catalog Query
    let trigger_query: Rc<dyn Fn(bool)> = {
        let q_r = Rc::clone(&query_state);
        let cfg_r = Rc::clone(&cfg_state);
        let seq_r = Rc::clone(&req_seq);
        let st_lbl = status_lbl.clone();
        let btn_more = btn_load_more.clone();
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = tx.clone();
        Rc::new(move |append: bool| {
            let mut q = q_r.borrow_mut();
            if !append {
                q.start = 0;
            }
            q.wishlist_ids = cfg_r.borrow().wishlist.clone();
            let q_clone = q.clone();
            drop(q);

            let rid = {
                let mut s = seq_r.borrow_mut();
                *s = s.wrapping_add(1);
                *s
            };
            if append {
                btn_more.set_label("Carregando mais jogos...");
                btn_more.set_sensitive(false);
            } else {
                st_lbl.set_text("Consultando catálogo nativo da Loja Steam (BRL)...");
                btn_more.set_visible(false);
            }
            let h2 = Arc::clone(&http_c);
            let t2 = tx_c.clone();
            rt_c.spawn(async move {
                let res = store_api::browse_store_catalog(&h2, &q_clone).await;
                let _ = t2.send(StoreMsg::PageLoaded {
                    req_id: rid,
                    append,
                    res,
                });
            });
        })
    };

    // Helper: Append Store Cards into FlowBox
    let append_cards_to_grid: Rc<dyn Fn(&[StoreCard], bool)> = {
        let flow = cards_flow.clone();
        let cfg_r = Rc::clone(&cfg_state);
        let env_r = Rc::clone(&env_state);
        let hdr_pics = Rc::clone(&header_pictures);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = tx.clone();
        let open_pg = Rc::clone(&open_game_page_internal);

        Rc::new(move |cards: &[StoreCard], reset: bool| {
            if reset {
                while let Some(c) = flow.first_child() {
                    flow.remove(&c);
                }
                hdr_pics.borrow_mut().clear();
            }
            let scale = cfg_r.borrow().appearance.card_scale.clamp(85, 140) as i32;
            let img_w = (230 * scale) / 100;
            let img_h = (108 * scale) / 100;
            let cfg = cfg_r.borrow();
            let env = env_r.borrow();

            for card in cards {
                let btn = Button::new();
                btn.add_css_class("steam-poster-btn");
                let col = GtkBox::new(Orientation::Vertical, 6);

                let pic_wrap = GtkBox::new(Orientation::Vertical, 0);
                pic_wrap.set_overflow(gtk4::Overflow::Hidden);
                pic_wrap.add_css_class("steam-hero-banner-wrap");
                let pic = Picture::new();
                pic.set_size_request(img_w, img_h);
                pic.set_can_shrink(true);
                pic.set_content_fit(gtk4::ContentFit::Cover);

                let art_path = cm::ensure_cache_dir("art").join(format!("{}_header.jpg", card.app_id));
                if art_path.is_file() {
                    if let Some(tex) = load_texture_scaled(&art_path, 360, 170) {
                        pic.set_paintable(Some(&tex));
                    }
                } else {
                    hdr_pics
                        .borrow_mut()
                        .entry(card.app_id)
                        .or_default()
                        .push(pic.clone());
                    let h2 = Arc::clone(&http_c);
                    let t2 = tx_c.clone();
                    let aid = card.app_id;
                    let url_c = card.image_url.clone();
                    rt_c.spawn(async move {
                        let res = if !url_c.is_empty() {
                            store_api::fetch_or_cached_url(
                                &h2,
                                "art",
                                &format!("{aid}_header"),
                                &url_c,
                            )
                            .await
                            .or(store_api::fetch_or_cached_art(&h2, aid, ArtKind::Header).await)
                        } else {
                            store_api::fetch_or_cached_art(&h2, aid, ArtKind::Header).await
                        };
                        if let Some(p) = res {
                            let _ = t2.send(StoreMsg::HeaderArtReady(aid, p));
                        }
                    });
                }
                pic_wrap.append(&pic);
                col.append(&pic_wrap);

                let title = Label::new(Some(&card.name));
                title.add_css_class("steam-card-title");
                title.set_halign(Align::Start);
                title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                col.append(&title);

                // Review / Live players / Owned badges row
                let meta_row = GtkBox::new(Orientation::Horizontal, 5);
                if let Some(live) = card.concurrent_players {
                    let lv = Label::new(Some(&format!(
                        "󰀎 {} jogando",
                        store_api::format_count_pt(live as u64)
                    )));
                    lv.add_css_class("steam-live-pill");
                    meta_row.append(&lv);
                } else if !card.review_label.is_empty() {
                    let txt = if let Some(pct) = card.review_percent {
                        format!("{pct}% {}", card.review_label)
                    } else {
                        card.review_label.clone()
                    };
                    let rl = Label::new(Some(&txt));
                    rl.add_css_class("steam-muted");
                    rl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    rl.set_hexpand(true);
                    rl.set_halign(Align::Start);
                    meta_row.append(&rl);
                }
                if card.linux {
                    let lnx = Label::new(Some("Linux"));
                    lnx.add_css_class("steam-badge");
                    meta_row.append(&lnx);
                }
                if env.games.iter().any(|g| g.app_id == card.app_id) {
                    let ow = Label::new(Some("Na Biblioteca"));
                    ow.add_css_class("steam-badge");
                    meta_row.append(&ow);
                } else if cfg.is_wishlisted(card.app_id) {
                    let wl = Label::new(Some("♥"));
                    wl.add_css_class("steam-badge");
                    meta_row.append(&wl);
                }
                col.append(&meta_row);

                // Price strip
                let pr_row = GtkBox::new(Orientation::Horizontal, 6);
                if card.discount_percent > 0 {
                    let disc = Label::new(Some(&format!("-{}%", card.discount_percent)));
                    disc.add_css_class("steam-discount-pill");
                    pr_row.append(&disc);
                    if !card.original_price_text.is_empty() {
                        let orig = Label::new(Some(&card.original_price_text));
                        orig.add_css_class("steam-price-strike");
                        pr_row.append(&orig);
                    }
                }
                let pr = Label::new(Some(&card.price_text));
                pr.add_css_class("steam-badge-neutral");
                pr_row.append(&pr);
                col.append(&pr_row);

                btn.set_child(Some(&col));
                let aid = card.app_id;
                let cname = card.name.clone();
                let open_c = Rc::clone(&open_pg);
                btn.connect_clicked(move |_| open_c(aid, cname.clone(), true));
                flow.insert(&btn, -1);
            }
        })
    };

    // Helper: Render Full Rich Native Game Page once StoreAppDetails arrives
    let render_full_game_page: Rc<dyn Fn(StoreAppDetails)> = {
        let p_cont = page_content.clone();
        let p_crumb = page_crumb.clone();
        let win_c = win.clone();
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = tx.clone();
        let cfg_r = Rc::clone(&cfg_state);
        let env_r = Rc::clone(&env_state);
        let act_det = Rc::clone(&active_details);
        let act_idx = Rc::clone(&active_shot_idx);
        let th_paths = Rc::clone(&shot_thumb_paths);
        let th_pics = Rc::clone(&shot_thumb_pics);
        let th_btns = Rc::clone(&shot_thumb_btns);
        let prev_pic_r = Rc::clone(&active_preview_pic);
        let pdb_lbl_r = Rc::clone(&active_pdb_lbl);
        let dlc_box_r = Rc::clone(&active_dlc_box);
        let news_box_r = Rc::clone(&active_news_box);
        let pdb_cache_r = Rc::clone(&pdb_store_cache);
        let news_cache_r = Rc::clone(&news_store_cache);
        let jump_lib = Rc::clone(&on_jump_to_library);
        let toast_cb = Rc::clone(&on_toast);
        let ref_wl = Rc::clone(&refresh_wishlist_tab_label);

        Rc::new(move |det: StoreAppDetails| {
            let app_id = det.app_id;
            p_crumb.set_text(&det.name);
            *act_det.borrow_mut() = Some(det.clone());
            *act_idx.borrow_mut() = 0;
            th_paths.borrow_mut().clear();
            th_pics.borrow_mut().clear();
            th_btns.borrow_mut().clear();

            while let Some(c) = p_cont.first_child() {
                p_cont.remove(&c);
            }

            // -------- TOP HERO SPLIT: MEDIA THEATER (LEFT) + INFO/BUY BOX (RIGHT)
            let top_split = GtkBox::new(Orientation::Horizontal, 14);

            // LEFT: Media theater
            let media_col = GtkBox::new(Orientation::Vertical, 10);
            media_col.add_css_class("steam-hero-card");
            media_col.set_hexpand(true);

            let preview_wrap = GtkBox::new(Orientation::Vertical, 0);
            preview_wrap.add_css_class("steam-hero-banner-wrap");
            preview_wrap.set_overflow(gtk4::Overflow::Hidden);
            preview_wrap.set_size_request(-1, 340);
            let preview_pic = Picture::new();
            preview_pic.set_size_request(-1, 340);
            preview_pic.set_can_shrink(true);
            preview_pic.set_content_fit(gtk4::ContentFit::Cover);
            let hdr_cache = cm::ensure_cache_dir("art").join(format!("{app_id}_header.jpg"));
            if hdr_cache.is_file() {
                if let Some(tex) = load_texture_scaled(&hdr_cache, 960, 540) {
                    preview_pic.set_paintable(Some(&tex));
                }
            }
            preview_wrap.append(&preview_pic);
            media_col.append(&preview_wrap);
            *prev_pic_r.borrow_mut() = Some(preview_pic.clone());

            // Media controls strip (Fullscreen Lightbox + Native HD Trailers)
            let media_bar = GtkBox::new(Orientation::Horizontal, 8);
            if !det.screenshots.is_empty() {
                let btn_zoom = Button::with_label(&format!(
                    "󰍉  Tela Cheia ({} capturas)",
                    det.screenshots.len()
                ));
                btn_zoom.add_css_class("steam-secondary-btn");
                let w_c = win_c.clone();
                let d_name = det.name.clone();
                let d_shots = det.screenshots.clone();
                let idx_r = Rc::clone(&act_idx);
                let tp_r = Rc::clone(&th_paths);
                let rt2 = Arc::clone(&rt_c);
                let h2 = Arc::clone(&http_c);
                btn_zoom.connect_clicked(move |_| {
                    let cur = *idx_r.borrow();
                    let list: Vec<(String, PathBuf)> = d_shots
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let fb = tp_r.borrow().get(&i).cloned().unwrap_or_default();
                            (s.full_url.clone(), fb)
                        })
                        .collect();
                    open_fullscreen_lightbox(
                        &w_c,
                        &d_name,
                        list,
                        cur,
                        Arc::clone(&rt2),
                        Arc::clone(&h2),
                        app_id,
                    );
                });
                media_bar.append(&btn_zoom);
            }

            for (ti, tr) in det.trailers.iter().take(2).enumerate() {
                let lbl = if ti == 0 {
                    "▶  Assistir Trailer HD".to_string()
                } else {
                    format!("▶  Trailer {}", ti + 1)
                };
                let btn_tr = Button::with_label(&lbl);
                btn_tr.add_css_class("steam-primary-btn");
                let url = tr.stream_url.clone();
                let tname = tr.name.clone();
                let toast_c = Rc::clone(&toast_cb);
                btn_tr.connect_clicked(move |_| match launch_native_trailer(&url, &tname) {
                    Ok(player) => toast_c(format!("▶ Reproduzindo trailer em {player} (0% CEF): {tname}")),
                    Err(e) => toast_c(e),
                });
                media_bar.append(&btn_tr);
            }
            media_col.append(&media_bar);

            // Interactive Screenshot Strip
            if !det.screenshots.is_empty() {
                let strip = GtkBox::new(Orientation::Horizontal, 6);
                let strip_scroll = ScrolledWindow::builder()
                    .hscrollbar_policy(PolicyType::Automatic)
                    .vscrollbar_policy(PolicyType::Never)
                    .child(&strip)
                    .build();
                strip_scroll.set_min_content_height(92);

                for (idx, shot) in det.screenshots.iter().enumerate() {
                    let sbtn = Button::new();
                    sbtn.add_css_class("steam-shot-btn");
                    if idx == 0 {
                        sbtn.add_css_class("active");
                    }
                    let spic = Picture::new();
                    spic.set_size_request(146, 82);
                    spic.set_can_shrink(true);
                    spic.set_content_fit(gtk4::ContentFit::Cover);
                    sbtn.set_child(Some(&spic));
                    strip.append(&sbtn);

                    th_pics.borrow_mut().insert(idx, spic);
                    th_btns.borrow_mut().push(sbtn.clone());

                    // Fetch thumb off-thread (and full-res for index 0)
                    let h2 = Arc::clone(&http_c);
                    let t2 = tx_c.clone();
                    let turl = shot.thumb_url.clone();
                    let furl = shot.full_url.clone();
                    rt_c.spawn(async move {
                        if let Some(p) = store_api::fetch_or_cached_url(
                            &h2,
                            "shots",
                            &format!("{app_id}_th_{idx}"),
                            &turl,
                        )
                        .await
                        {
                            let _ = t2.send(StoreMsg::ShotThumbReady { app_id, idx, path: p });
                        }
                        if idx == 0 {
                            if let Some(fp) = store_api::fetch_or_cached_url(
                                &h2,
                                "shots",
                                &format!("{app_id}_full_0"),
                                &furl,
                            )
                            .await
                            {
                                let _ = t2.send(StoreMsg::ShotFullReady {
                                    app_id,
                                    idx: 0,
                                    path: fp,
                                });
                            }
                        }
                    });

                    let idx_r = Rc::clone(&act_idx);
                    let btns_r = Rc::clone(&th_btns);
                    let tp_r = Rc::clone(&th_paths);
                    let pv_r = Rc::clone(&prev_pic_r);
                    let rt2 = Arc::clone(&rt_c);
                    let h3 = Arc::clone(&http_c);
                    let t3 = tx_c.clone();
                    let furl2 = shot.full_url.clone();
                    sbtn.connect_clicked(move |_| {
                        *idx_r.borrow_mut() = idx;
                        for (i, b) in btns_r.borrow().iter().enumerate() {
                            if i == idx {
                                b.add_css_class("active");
                            } else {
                                b.remove_css_class("active");
                            }
                        }
                        let full_cache =
                            cm::ensure_cache_dir("shots").join(format!("{app_id}_full_{idx}.jpg"));
                        if full_cache.is_file() {
                            if let (Some(pv), Some(tex)) = (
                                pv_r.borrow().as_ref(),
                                load_texture_scaled(&full_cache, 1100, 620),
                            ) {
                                pv.set_paintable(Some(&tex));
                                return;
                            }
                        }
                        if let Some(tp) = tp_r.borrow().get(&idx) {
                            if let (Some(pv), Some(tex)) = (
                                pv_r.borrow().as_ref(),
                                load_texture_scaled(tp, 960, 540),
                            ) {
                                pv.set_paintable(Some(&tex));
                            }
                        }
                        let hc = Arc::clone(&h3);
                        let tc = t3.clone();
                        let u = furl2.clone();
                        rt2.spawn(async move {
                            if let Some(fp) = store_api::fetch_or_cached_url(
                                &hc,
                                "shots",
                                &format!("{app_id}_full_{idx}"),
                                &u,
                            )
                            .await
                            {
                                let _ = tc.send(StoreMsg::ShotFullReady {
                                    app_id,
                                    idx,
                                    path: fp,
                                });
                            }
                        });
                    });
                }
                media_col.append(&strip_scroll);
            }
            top_split.append(&media_col);

            // RIGHT: Info, Reviews, Smart Actions & BRL Editions
            let info_col = GtkBox::new(Orientation::Vertical, 10);
            info_col.add_css_class("steam-card");
            info_col.set_width_request(390);

            let title_lbl = Label::new(Some(&det.name));
            title_lbl.add_css_class("steam-title");
            title_lbl.set_halign(Align::Start);
            title_lbl.set_wrap(true);
            info_col.append(&title_lbl);

            let short_lbl = Label::new(Some(&det.short_description));
            short_lbl.add_css_class("steam-body");
            short_lbl.set_halign(Align::Start);
            short_lbl.set_wrap(true);
            info_col.append(&short_lbl);

            // Badges wrap (FlowBox)
            let bflow = FlowBox::new();
            bflow.set_selection_mode(SelectionMode::None);
            bflow.set_column_spacing(6);
            bflow.set_row_spacing(6);
            bflow.set_max_children_per_line(4);

            if !det.review_label.is_empty() {
                let pct_s = det
                    .review_percent
                    .map(|p| format!(" ({p}%)"))
                    .unwrap_or_default();
                let rev_b = Label::new(Some(&format!("{}{pct_s}", det.review_label)));
                rev_b.add_css_class("steam-badge");
                bflow.insert(&rev_b, -1);
            } else if let Some(recs) = det.recommendations_total {
                let rev_b = Label::new(Some(&format!(
                    "{} análises",
                    store_api::format_count_pt(recs)
                )));
                rev_b.add_css_class("steam-badge");
                bflow.insert(&rev_b, -1);
            }

            let pdb_text = match pdb_cache_r.borrow().get(&app_id) {
                Some(Some(s)) => s.display_label(),
                Some(None) => "ProtonDB: Sem dados".to_string(),
                None => "ProtonDB: consultando...".to_string(),
            };
            let pdb_badge = Label::new(Some(&pdb_text));
            pdb_badge.add_css_class("steam-badge");
            bflow.insert(&pdb_badge, -1);
            *pdb_lbl_r.borrow_mut() = Some(pdb_badge);

            if let Some(pl) = det.current_players {
                let pl_b = Label::new(Some(&format!(
                    "󰀎 {} jogando agora",
                    store_api::format_count_pt(pl as u64)
                )));
                pl_b.add_css_class("steam-live-pill");
                bflow.insert(&pl_b, -1);
            }
            if let Some(mc) = det.metacritic {
                let mc_b = Label::new(Some(&format!("Metacritic {mc}")));
                mc_b.add_css_class("steam-badge-neutral");
                bflow.insert(&mc_b, -1);
            }
            let plat_b = Label::new(Some(if det.linux {
                "Linux Nativo + Windows"
            } else {
                "Windows (Proton)"
            }));
            plat_b.add_css_class("steam-badge-neutral");
            bflow.insert(&plat_b, -1);
            info_col.append(&bflow);

            // Metadata lines
            let mut meta_lines = Vec::new();
            if !det.release_date.is_empty() {
                meta_lines.push(format!("Lançamento: {}", det.release_date));
            }
            if !det.developers.is_empty() {
                meta_lines.push(format!("Estúdio: {}", det.developers.join(", ")));
            }
            if !det.publishers.is_empty() {
                meta_lines.push(format!("Publicadora: {}", det.publishers.join(", ")));
            }
            if !det.genres.is_empty() {
                meta_lines.push(format!("Gêneros: {}", det.genres.join(" · ")));
            }
            if !det.categories.is_empty() {
                meta_lines.push(format!("Recursos: {}", det.categories.join(" · ")));
            }
            let meta_lbl = Label::new(Some(&meta_lines.join("\n")));
            meta_lbl.add_css_class("steam-muted");
            meta_lbl.set_halign(Align::Start);
            meta_lbl.set_wrap(true);
            info_col.append(&meta_lbl);

            info_col.append(&Separator::new(Orientation::Horizontal));

            // Smart Library / Wishlist Action Bar
            let act_row = GtkBox::new(Orientation::Horizontal, 8);
            let owned_entry = env_r.borrow().games.iter().find(|g| g.app_id == app_id).cloned();
            if let Some(g) = owned_entry {
                let lbl = if g.installed {
                    "▶  Abrir na Biblioteca / Jogar"
                } else {
                    "⬇  Instalar via CDN (Na sua Conta)"
                };
                let btn_lib = Button::with_label(lbl);
                btn_lib.add_css_class("steam-primary-btn");
                btn_lib.set_hexpand(true);
                let jl = Rc::clone(&jump_lib);
                let inst = g.installed;
                btn_lib.connect_clicked(move |_| jl(app_id, inst));
                act_row.append(&btn_lib);
            } else if det.is_free {
                let btn_free = Button::with_label("⬇  Adicionar / Jogar Gratuito");
                btn_free.add_css_class("steam-primary-btn");
                btn_free.set_hexpand(true);
                let tc = Rc::clone(&toast_cb);
                btn_free.connect_clicked(move |_| {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(format!("steam://run/{app_id}"))
                        .spawn();
                    tc(format!("Abrindo licença gratuita do AppID {app_id} via ponte Steam."));
                });
                act_row.append(&btn_free);
            }

            let is_wl = cfg_r.borrow().is_wishlisted(app_id);
            let btn_wl = Button::with_label(if is_wl {
                "♥  Na Lista de Desejos"
            } else {
                "♡  Lista de Desejos"
            });
            btn_wl.add_css_class("steam-secondary-btn");
            {
                let cfg_c = Rc::clone(&cfg_r);
                let bw = btn_wl.clone();
                let rwl = Rc::clone(&ref_wl);
                let tc = Rc::clone(&toast_cb);
                btn_wl.connect_clicked(move |_| {
                    let added = {
                        let mut cfg = cfg_c.borrow_mut();
                        let a = cfg.toggle_wishlist(app_id);
                        let _ = cfg.save();
                        a
                    };
                    bw.set_label(if added {
                        "♥  Na Lista de Desejos"
                    } else {
                        "♡  Lista de Desejos"
                    });
                    rwl();
                    tc(if added {
                        "♥ Adicionado à Lista de Desejos Soberano.".to_string()
                    } else {
                        "Removido da Lista de Desejos.".to_string()
                    });
                });
            }
            act_row.append(&btn_wl);
            info_col.append(&act_row);

            // Editions / BRL Purchase Cards
            let ed_hdr = Label::new(Some("EDIÇÕES & PREÇOS (BRL)"));
            ed_hdr.add_css_class("steam-h2");
            ed_hdr.set_halign(Align::Start);
            info_col.append(&ed_hdr);

            if det.editions.is_empty() {
                let erow = GtkBox::new(Orientation::Horizontal, 8);
                erow.add_css_class("steam-edition-row");
                let pl = Label::new(Some(&det.price_text));
                pl.add_css_class("steam-h2");
                pl.set_hexpand(true);
                pl.set_halign(Align::Start);
                let bbuy = Button::with_label("Checkout Steam ↗");
                bbuy.add_css_class("steam-primary-btn");
                bbuy.connect_clicked(move |_| {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(format!("https://store.steampowered.com/app/{app_id}/"))
                        .spawn();
                });
                erow.append(&pl);
                erow.append(&bbuy);
                info_col.append(&erow);
            } else {
                for ed in det.editions.iter().take(4) {
                    let erow = GtkBox::new(Orientation::Horizontal, 8);
                    erow.add_css_class("steam-edition-row");
                    let ecol = GtkBox::new(Orientation::Vertical, 2);
                    ecol.set_hexpand(true);
                    let elbl = Label::new(Some(&ed.label));
                    elbl.set_halign(Align::Start);
                    elbl.set_wrap(true);
                    let epr_row = GtkBox::new(Orientation::Horizontal, 6);
                    if !ed.discount_text.is_empty() {
                        let dp = Label::new(Some(&ed.discount_text));
                        dp.add_css_class("steam-discount-pill");
                        epr_row.append(&dp);
                    }
                    let ep = Label::new(Some(&ed.price_text));
                    ep.add_css_class("steam-badge-neutral");
                    epr_row.append(&ep);
                    ecol.append(&elbl);
                    ecol.append(&epr_row);
                    let bbuy = Button::with_label(if ed.is_free {
                        "Obter ↗"
                    } else {
                        "Comprar ↗"
                    });
                    bbuy.add_css_class("steam-primary-btn");
                    bbuy.set_valign(Align::Center);
                    bbuy.connect_clicked(move |_| {
                        let _ = std::process::Command::new("xdg-open")
                            .arg(format!("https://store.steampowered.com/app/{app_id}/"))
                            .spawn();
                    });
                    erow.append(&ecol);
                    erow.append(&bbuy);
                    info_col.append(&erow);
                }
            }

            top_split.append(&info_col);
            p_cont.append(&top_split);

            // -------- ABOUT THIS GAME
            if !det.about_text.is_empty() {
                let about_card = GtkBox::new(Orientation::Vertical, 8);
                about_card.add_css_class("steam-card");
                let ah = Label::new(Some("SOBRE ESTE JOGO"));
                ah.add_css_class("steam-h2");
                ah.set_halign(Align::Start);
                about_card.append(&ah);
                let snippet = if det.about_text.chars().count() > 1800 {
                    let s: String = det.about_text.chars().take(1800).collect();
                    format!("{s}…")
                } else {
                    det.about_text.clone()
                };
                let al = Label::new(Some(&snippet));
                al.add_css_class("steam-body");
                al.set_halign(Align::Start);
                al.set_wrap(true);
                al.set_selectable(true);
                about_card.append(&al);
                p_cont.append(&about_card);
            }

            // -------- DLCs CONTAINER (Hydrated async via IStoreBrowseService)
            let dlc_wrap = GtkBox::new(Orientation::Vertical, 8);
            *dlc_box_r.borrow_mut() = Some(dlc_wrap.clone());
            p_cont.append(&dlc_wrap);
            if !det.dlc_ids.is_empty() {
                let h2 = Arc::clone(&http_c);
                let t2 = tx_c.clone();
                let ids = det.dlc_ids.clone();
                rt_c.spawn(async move {
                    if let Ok(cards) = store_api::fetch_store_items_batch(&h2, &ids).await {
                        let _ = t2.send(StoreMsg::DlcBatchReady(app_id, cards));
                    }
                });
            }

            // -------- SYSTEM REQUIREMENTS (SIDE BY SIDE)
            let has_linux_req = det.linux_min_req.trim().len() > 20;
            if !det.pc_min_req.is_empty() || !det.pc_rec_req.is_empty() || has_linux_req {
                let req_card = GtkBox::new(Orientation::Vertical, 10);
                req_card.add_css_class("steam-card");
                let rh = Label::new(Some("REQUISITOS DE SISTEMA (PC & LINUX)"));
                rh.add_css_class("steam-h2");
                rh.set_halign(Align::Start);
                req_card.append(&rh);

                let req_cols = GtkBox::new(Orientation::Horizontal, 14);
                req_cols.set_homogeneous(true);
                if !det.pc_min_req.is_empty() {
                    let b = GtkBox::new(Orientation::Vertical, 4);
                    b.add_css_class("steam-news-card");
                    let l = Label::new(Some(&det.pc_min_req));
                    l.add_css_class("steam-muted");
                    l.set_halign(Align::Start);
                    l.set_wrap(true);
                    b.append(&l);
                    req_cols.append(&b);
                }
                if !det.pc_rec_req.is_empty() {
                    let b = GtkBox::new(Orientation::Vertical, 4);
                    b.add_css_class("steam-news-card");
                    let l = Label::new(Some(&det.pc_rec_req));
                    l.add_css_class("steam-muted");
                    l.set_halign(Align::Start);
                    l.set_wrap(true);
                    b.append(&l);
                    req_cols.append(&b);
                }
                if has_linux_req {
                    let b = GtkBox::new(Orientation::Vertical, 4);
                    b.add_css_class("steam-news-card");
                    let l = Label::new(Some(&format!("Linux / SteamOS:\n{}", det.linux_min_req)));
                    l.add_css_class("steam-muted");
                    l.set_halign(Align::Start);
                    l.set_wrap(true);
                    b.append(&l);
                    req_cols.append(&b);
                }
                req_card.append(&req_cols);
                p_cont.append(&req_card);
            }

            // -------- HIGHLIGHTED ACHIEVEMENTS
            if det.achievements_total > 0 {
                let ach_card = GtkBox::new(Orientation::Vertical, 8);
                ach_card.add_css_class("steam-card");
                let ah = Label::new(Some(&format!(
                    "󰔸  CONQUISTAS STEAM ({} no total)",
                    det.achievements_total
                )));
                ah.add_css_class("steam-h2");
                ah.set_halign(Align::Start);
                ach_card.append(&ah);
                let aflow = FlowBox::new();
                aflow.set_selection_mode(SelectionMode::None);
                aflow.set_column_spacing(6);
                aflow.set_row_spacing(6);
                aflow.set_max_children_per_line(5);
                for a in &det.highlighted_achievements {
                    let chip = Label::new(Some(&format!("★ {}", a.name)));
                    chip.add_css_class("steam-badge-neutral");
                    aflow.insert(&chip, -1);
                }
                ach_card.append(&aflow);
                p_cont.append(&ach_card);
            }

            // -------- RECENT NEWS CONTAINER (Hydrated async or cached if NewsReady arrived early!)
            let nwrap = GtkBox::new(Orientation::Vertical, 8);
            if let Some(cached_news) = news_cache_r.borrow().get(&app_id) {
                if !cached_news.is_empty() {
                    let card_box = GtkBox::new(Orientation::Vertical, 8);
                    card_box.add_css_class("steam-card");
                    let nh = Label::new(Some("󰎕  ÚLTIMAS NOTÍCIAS & ATUALIZAÇÕES"));
                    nh.add_css_class("steam-h2");
                    nh.set_halign(Align::Start);
                    card_box.append(&nh);
                    for item in cached_news.iter().take(3) {
                        let nc = GtkBox::new(Orientation::Vertical, 4);
                        nc.add_css_class("steam-news-card");
                        let nt = Label::new(Some(&format!(
                            "{}  •  {}",
                            item.title,
                            store_api::format_unix_date(item.date_unix)
                        )));
                        nt.add_css_class("steam-card-title");
                        nt.set_halign(Align::Start);
                        nt.set_wrap(true);
                        let ne = Label::new(Some(&item.excerpt));
                        ne.add_css_class("steam-muted");
                        ne.set_halign(Align::Start);
                        ne.set_wrap(true);
                        nc.append(&nt);
                        nc.append(&ne);
                        card_box.append(&nc);
                    }
                    nwrap.append(&card_box);
                }
            }
            *news_box_r.borrow_mut() = Some(nwrap.clone());
            p_cont.append(&nwrap);
        })
    };

    // =========================================================================
    // WIRE BROWSE CONTROLS & FILTERS
    // =========================================================================
    // Quick genre chips
    {
        let mut chip_btns: Vec<(Option<u32>, Button)> = Vec::new();
        let all_b = Button::with_label("Todos os Gêneros");
        all_b.add_css_class("steam-chip");
        all_b.add_css_class("active");
        quick_tags_box.append(&all_b);
        chip_btns.push((None, all_b));
        for &(tid, tname) in store_api::quick_store_tags() {
            let b = Button::with_label(tname);
            b.add_css_class("steam-chip");
            quick_tags_box.append(&b);
            chip_btns.push((Some(tid), b));
        }
        let all_chips_rc = Rc::new(chip_btns);
        for (tid_opt, btn) in all_chips_rc.iter() {
            let tid_c = *tid_opt;
            let all_c = Rc::clone(&all_chips_rc);
            let q_r = Rc::clone(&query_state);
            let trig = Rc::clone(&trigger_query);
            let tdd = tag_dd.clone();
            let tupd = Rc::clone(&tag_dd_updating);
            btn.connect_clicked(move |_| {
                for (id2, b2) in all_c.iter() {
                    if *id2 == tid_c {
                        b2.add_css_class("active");
                    } else {
                        b2.remove_css_class("active");
                    }
                }
                if tid_c.is_none() {
                    *tupd.borrow_mut() = true;
                    tdd.set_selected(0);
                    *tupd.borrow_mut() = false;
                }
                q_r.borrow_mut().tag_id = tid_c;
                trig(false);
            });
        }
    }

    // All 430 tags dropdown
    {
        let tags_r = Rc::clone(&all_tags_state);
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let upd = Rc::clone(&tag_dd_updating);
        tag_dd.connect_selected_notify(move |dd| {
            if *upd.borrow() {
                return;
            }
            let sel = dd.selected();
            let tid = if sel == 0 {
                None
            } else {
                tags_r.borrow().get((sel - 1) as usize).map(|t| t.tag_id)
            };
            q_r.borrow_mut().tag_id = tid;
            trig(false);
        });
    }

    // Section tabs
    {
        let sec_btns = vec![
            (btn_sec_explore.clone(), StoreSection::Explore),
            (btn_sec_specials.clone(), StoreSection::Specials),
            (btn_sec_top.clone(), StoreSection::TopSellers),
            (btn_sec_live.clone(), StoreSection::MostPlayed),
            (btn_sec_soon.clone(), StoreSection::ComingSoon),
            (btn_sec_free.clone(), StoreSection::FreeToPlay),
            (btn_sec_wish.clone(), StoreSection::Wishlist),
        ];
        let sec_rc = Rc::new(sec_btns);
        for (btn, sec) in sec_rc.iter() {
            let all_s = Rc::clone(&sec_rc);
            let my_sec = *sec;
            let q_r = Rc::clone(&query_state);
            let trig = Rc::clone(&trigger_query);
            btn.connect_clicked(move |_| {
                for (b2, s2) in all_s.iter() {
                    if *s2 == my_sec {
                        b2.add_css_class("active");
                    } else {
                        b2.remove_css_class("active");
                    }
                }
                q_r.borrow_mut().section = my_sec;
                trig(false);
            });
        }
    }

    // Toggle filter chips (Linux, Specials, Max R$ 30, Max R$ 80)
    {
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let b = btn_flt_linux.clone();
        btn_flt_linux.connect_clicked(move |_| {
            let mut q = q_r.borrow_mut();
            q.linux_only = !q.linux_only;
            if q.linux_only {
                b.add_css_class("active");
            } else {
                b.remove_css_class("active");
            }
            drop(q);
            trig(false);
        });
    }
    {
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let b = btn_flt_disc.clone();
        btn_flt_disc.connect_clicked(move |_| {
            let mut q = q_r.borrow_mut();
            q.specials_only = !q.specials_only;
            if q.specials_only {
                b.add_css_class("active");
            } else {
                b.remove_css_class("active");
            }
            drop(q);
            trig(false);
        });
    }
    {
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let b30 = btn_flt_p30.clone();
        let b80 = btn_flt_p80.clone();
        btn_flt_p30.connect_clicked(move |_| {
            let mut q = q_r.borrow_mut();
            if q.max_price_brl == Some(30) {
                q.max_price_brl = None;
                b30.remove_css_class("active");
            } else {
                q.max_price_brl = Some(30);
                b30.add_css_class("active");
                b80.remove_css_class("active");
            }
            drop(q);
            trig(false);
        });
    }
    {
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let b30 = btn_flt_p30.clone();
        let b80 = btn_flt_p80.clone();
        btn_flt_p80.connect_clicked(move |_| {
            let mut q = q_r.borrow_mut();
            if q.max_price_brl == Some(80) {
                q.max_price_brl = None;
                b80.remove_css_class("active");
            } else {
                q.max_price_brl = Some(80);
                b80.add_css_class("active");
                b30.remove_css_class("active");
            }
            drop(q);
            trig(false);
        });
    }

    // Sort dropdown
    {
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        sort_dd.connect_selected_notify(move |dd| {
            q_r.borrow_mut().sort = match dd.selected() {
                1 => StoreSort::Reviews,
                2 => StoreSort::Newest,
                3 => StoreSort::PriceAsc,
                4 => StoreSort::PriceDesc,
                _ => StoreSort::Relevance,
            };
            trig(false);
        });
    }

    // Search & Clear & Load More
    {
        let run_search = {
            let se = search_entry.clone();
            let q_r = Rc::clone(&query_state);
            let trig = Rc::clone(&trigger_query);
            Rc::new(move || {
                q_r.borrow_mut().term = se.text().trim().to_string();
                trig(false);
            })
        };
        let rs1 = Rc::clone(&run_search);
        btn_search.connect_clicked(move |_| rs1());
        let rs2 = Rc::clone(&run_search);
        search_entry.connect_activate(move |_| rs2());

        let se_c = search_entry.clone();
        let q_r = Rc::clone(&query_state);
        let trig = Rc::clone(&trigger_query);
        let bl = btn_flt_linux.clone();
        let bd = btn_flt_disc.clone();
        let b30 = btn_flt_p30.clone();
        let b80 = btn_flt_p80.clone();
        let sdd = sort_dd.clone();
        let tdd = tag_dd.clone();
        let tupd = Rc::clone(&tag_dd_updating);
        btn_clear.connect_clicked(move |_| {
            se_c.set_text("");
            bl.remove_css_class("active");
            bd.remove_css_class("active");
            b30.remove_css_class("active");
            b80.remove_css_class("active");
            sdd.set_selected(0);
            *tupd.borrow_mut() = true;
            tdd.set_selected(0);
            *tupd.borrow_mut() = false;
            let sec = q_r.borrow().section;
            *q_r.borrow_mut() = StoreBrowseQuery {
                section: sec,
                ..Default::default()
            };
            trig(false);
        });

        let q_m = Rc::clone(&query_state);
        let disp_m = Rc::clone(&displayed_cards);
        let trig_m = Rc::clone(&trigger_query);
        btn_load_more.connect_clicked(move |_| {
            q_m.borrow_mut().start = disp_m.borrow().len() as u32;
            trig_m(true);
        });
    }

    // Game Page Back & Checkout Web buttons
    {
        let hist_r = Rc::clone(&nav_history);
        let sub_st = sub_stack.clone();
        let open_pg = Rc::clone(&open_game_page_internal);
        let act_id = Rc::clone(&active_page_appid);
        btn_back.connect_clicked(move |_| {
            if let Some((prev_id, prev_name)) = hist_r.borrow_mut().pop() {
                open_pg(prev_id, prev_name, false);
            } else {
                *act_id.borrow_mut() = None;
                sub_st.set_visible_child_name("browse");
            }
        });

        let act_id2 = Rc::clone(&active_page_appid);
        btn_open_web.connect_clicked(move |_| {
            if let Some(aid) = *act_id2.borrow() {
                let _ = std::process::Command::new("xdg-open")
                    .arg(format!("https://store.steampowered.com/app/{aid}/"))
                    .spawn();
            }
        });
    }

    // =========================================================================
    // MESSAGE PUMP (80ms)
    // =========================================================================
    {
        let seq_r = Rc::clone(&req_seq);
        let disp_r = Rc::clone(&displayed_cards);
        let tot_r = Rc::clone(&total_matching);
        let hdr_pics = Rc::clone(&header_pictures);
        let app_grid = Rc::clone(&append_cards_to_grid);
        let ren_page = Rc::clone(&render_full_game_page);
        let act_id = Rc::clone(&active_page_appid);
        let act_idx = Rc::clone(&active_shot_idx);
        let th_paths = Rc::clone(&shot_thumb_paths);
        let th_pics = Rc::clone(&shot_thumb_pics);
        let prev_pic_r = Rc::clone(&active_preview_pic);
        let pdb_lbl_r = Rc::clone(&active_pdb_lbl);
        let dlc_box_r = Rc::clone(&active_dlc_box);
        let news_box_r = Rc::clone(&active_news_box);
        let pdb_cache_p = Rc::clone(&pdb_store_cache);
        let news_cache_p = Rc::clone(&news_store_cache);
        let open_pg = Rc::clone(&open_game_page_internal);
        let tags_r = Rc::clone(&all_tags_state);
        let tdd_list = tag_dd_list.clone();
        let st_lbl = status_lbl.clone();
        let btn_more = btn_load_more.clone();
        let p_lbl = pager_lbl.clone();
        let p_cont = page_content.clone();
        let outer_weak = outer.downgrade();

        glib::timeout_add_local(Duration::from_millis(80), move || {
            if outer_weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    StoreMsg::PageLoaded {
                        req_id,
                        append,
                        res,
                    } => {
                        if req_id != *seq_r.borrow() {
                            continue;
                        }
                        match res {
                            Ok(page) => {
                                *tot_r.borrow_mut() = page.total_count;
                                if append {
                                    disp_r.borrow_mut().extend(page.cards.clone());
                                    app_grid(&page.cards, false);
                                } else {
                                    *disp_r.borrow_mut() = page.cards.clone();
                                    app_grid(&page.cards, true);
                                }
                                let shown = disp_r.borrow().len();
                                let tot = *tot_r.borrow();
                                if shown == 0 {
                                    st_lbl.set_text(&format!(
                                        "{} · Nenhum jogo encontrado com esses filtros.",
                                        page.label
                                    ));
                                } else {
                                    st_lbl.set_text(&format!(
                                        "{} · Exibindo {} de {} jogos (BRL · 0% CEF)",
                                        page.label,
                                        store_api::format_count_pt(shown as u64),
                                        store_api::format_count_pt(tot)
                                    ));
                                }
                                btn_more.set_label("⬇  Carregar mais (+24 jogos)");
                                btn_more.set_sensitive(true);
                                btn_more.set_visible(page.has_more);
                                p_lbl.set_text(&format!(
                                    "{} / {} carregados",
                                    store_api::format_count_pt(shown as u64),
                                    store_api::format_count_pt(tot)
                                ));
                            }
                            Err(e) => {
                                st_lbl.set_text(&format!("Erro carregando Loja: {e}"));
                                btn_more.set_sensitive(true);
                            }
                        }
                    }
                    StoreMsg::TagsLoaded(tags) => {
                        for t in &tags {
                            tdd_list.append(&t.name);
                        }
                        *tags_r.borrow_mut() = tags;
                    }
                    StoreMsg::HeaderArtReady(aid, path) => {
                        if let Some(pics) = hdr_pics.borrow_mut().remove(&aid) {
                            if let Some(tex) = load_texture_scaled(&path, 360, 170) {
                                for p in pics {
                                    p.set_paintable(Some(&tex));
                                }
                            }
                        }
                    }
                    StoreMsg::DetailsLoaded { app_id, res } => {
                        if *act_id.borrow() != Some(app_id) {
                            continue;
                        }
                        match res {
                            Ok(det) => ren_page(det),
                            Err(e) => {
                                while let Some(c) = p_cont.first_child() {
                                    p_cont.remove(&c);
                                }
                                let err_l = Label::new(Some(&format!(
                                    "Não foi possível carregar detalhes do AppID {app_id}: {e}"
                                )));
                                err_l.add_css_class("steam-h2");
                                p_cont.append(&err_l);
                            }
                        }
                    }
                    StoreMsg::ProtonDbReady(app_id, summary) => {
                        pdb_cache_p.borrow_mut().insert(app_id, summary.clone());
                        if *act_id.borrow() != Some(app_id) {
                            continue;
                        }
                        if let Some(lbl) = pdb_lbl_r.borrow().as_ref() {
                            if let Some(s) = summary {
                                lbl.set_text(&s.display_label());
                            } else {
                                lbl.set_text("ProtonDB: Sem dados");
                            }
                        }
                    }
                    StoreMsg::ShotThumbReady { app_id, idx, path } => {
                        if *act_id.borrow() != Some(app_id) {
                            continue;
                        }
                        th_paths.borrow_mut().insert(idx, path.clone());
                        if let Some(sp) = th_pics.borrow().get(&idx) {
                            if let Some(tex) = load_texture_scaled(&path, 220, 124) {
                                sp.set_paintable(Some(&tex));
                            }
                        }
                        if idx == *act_idx.borrow() {
                            let full_p = cm::ensure_cache_dir("shots")
                                .join(format!("{app_id}_full_{idx}.jpg"));
                            if !full_p.is_file() {
                                if let (Some(pv), Some(tex)) = (
                                    prev_pic_r.borrow().as_ref(),
                                    load_texture_scaled(&path, 960, 540),
                                ) {
                                    pv.set_paintable(Some(&tex));
                                }
                            }
                        }
                    }
                    StoreMsg::ShotFullReady { app_id, idx, path } => {
                        if *act_id.borrow() != Some(app_id) || *act_idx.borrow() != idx {
                            continue;
                        }
                        if let (Some(pv), Some(tex)) = (
                            prev_pic_r.borrow().as_ref(),
                            load_texture_scaled(&path, 1100, 620),
                        ) {
                            pv.set_paintable(Some(&tex));
                        }
                    }
                    StoreMsg::DlcBatchReady(app_id, cards) => {
                        if *act_id.borrow() != Some(app_id) || cards.is_empty() {
                            continue;
                        }
                        if let Some(dbox) = dlc_box_r.borrow().as_ref() {
                            let card_box = GtkBox::new(Orientation::Vertical, 8);
                            card_box.add_css_class("steam-card");
                            let dh = Label::new(Some(&format!(
                                "CONTEÚDO ADICIONAL & DLCs ({})",
                                cards.len()
                            )));
                            dh.add_css_class("steam-h2");
                            dh.set_halign(Align::Start);
                            card_box.append(&dh);
                            let dflow = FlowBox::new();
                            dflow.set_selection_mode(SelectionMode::None);
                            dflow.set_column_spacing(8);
                            dflow.set_row_spacing(8);
                            dflow.set_min_children_per_line(2);
                            dflow.set_max_children_per_line(4);
                            dflow.set_homogeneous(true);
                            for dlc in cards {
                                let db = Button::new();
                                db.add_css_class("steam-poster-btn");
                                let dc = GtkBox::new(Orientation::Vertical, 4);
                                let dn = Label::new(Some(&dlc.name));
                                dn.add_css_class("steam-card-title");
                                dn.set_halign(Align::Start);
                                dn.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                let dp_r = GtkBox::new(Orientation::Horizontal, 6);
                                if dlc.discount_percent > 0 {
                                    let ddisc = Label::new(Some(&format!("-{}%", dlc.discount_percent)));
                                    ddisc.add_css_class("steam-discount-pill");
                                    dp_r.append(&ddisc);
                                }
                                let dpr = Label::new(Some(&dlc.price_text));
                                dpr.add_css_class("steam-badge-neutral");
                                dp_r.append(&dpr);
                                dc.append(&dn);
                                dc.append(&dp_r);
                                db.set_child(Some(&dc));
                                let daid = dlc.app_id;
                                let dname = dlc.name.clone();
                                let opg = Rc::clone(&open_pg);
                                db.connect_clicked(move |_| opg(daid, dname.clone(), true));
                                dflow.insert(&db, -1);
                            }
                            card_box.append(&dflow);
                            dbox.append(&card_box);
                        }
                    }
                    StoreMsg::NewsReady(app_id, news) => {
                        news_cache_p.borrow_mut().insert(app_id, news.clone());
                        if *act_id.borrow() != Some(app_id) || news.is_empty() {
                            continue;
                        }
                        if let Some(nbox) = news_box_r.borrow().as_ref() {
                            while let Some(c) = nbox.first_child() {
                                nbox.remove(&c);
                            }
                            let card_box = GtkBox::new(Orientation::Vertical, 8);
                            card_box.add_css_class("steam-card");
                            let nh = Label::new(Some("󰎕  ÚLTIMAS NOTÍCIAS & ATUALIZAÇÕES"));
                            nh.add_css_class("steam-h2");
                            nh.set_halign(Align::Start);
                            card_box.append(&nh);
                            for item in news.iter().take(3) {
                                let nc = GtkBox::new(Orientation::Vertical, 4);
                                nc.add_css_class("steam-news-card");
                                let nt = Label::new(Some(&format!(
                                    "{}  •  {}",
                                    item.title,
                                    store_api::format_unix_date(item.date_unix)
                                )));
                                nt.add_css_class("steam-card-title");
                                nt.set_halign(Align::Start);
                                nt.set_wrap(true);
                                let ne = Label::new(Some(&item.excerpt));
                                ne.add_css_class("steam-muted");
                                ne.set_halign(Align::Start);
                                ne.set_wrap(true);
                                nc.append(&nt);
                                nc.append(&ne);
                                card_box.append(&nc);
                            }
                            nbox.append(&card_box);
                        }
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Public handles for main shell
    let ensure_loaded = {
        let lo = Rc::clone(&loaded_once);
        let trig = Rc::clone(&trigger_query);
        let rt_c = Arc::clone(&rt);
        let http_c = Arc::clone(&http);
        let tx_c = tx.clone();
        Rc::new(move || {
            if !*lo.borrow() {
                *lo.borrow_mut() = true;
                trig(false);
                let h2 = Arc::clone(&http_c);
                let t2 = tx_c.clone();
                rt_c.spawn(async move {
                    if let Ok(tags) = store_api::fetch_popular_tags(&h2).await {
                        let _ = t2.send(StoreMsg::TagsLoaded(tags));
                    }
                });
            }
        })
    };

    let open_app_page = {
        let lo = Rc::clone(&loaded_once);
        let opg = Rc::clone(&open_game_page_internal);
        let hist_r = Rc::clone(&nav_history);
        let trig = Rc::clone(&trigger_query);
        Rc::new(move |app_id: u32, name: String| {
            if !*lo.borrow() {
                *lo.borrow_mut() = true;
                trig(false);
            }
            hist_r.borrow_mut().clear();
            opg(app_id, name, false);
        })
    };

    let refresh_appearance = {
        let disp_r = Rc::clone(&displayed_cards);
        let app_grid = Rc::clone(&append_cards_to_grid);
        let rwl = Rc::clone(&refresh_wishlist_tab_label);
        Rc::new(move || {
            rwl();
            let cur = disp_r.borrow().clone();
            if !cur.is_empty() {
                app_grid(&cur, true);
            }
        })
    };

    StoreTabHandle {
        widget: outer,
        ensure_loaded,
        open_app_page,
        refresh_appearance,
    }
}
