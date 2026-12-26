//! Phase 3: Soberano Steam Customization Tab — 4 Live Structural Layouts,
//! Card Scale, Glass Surface Opacity, Accent Glow, Panel Visibility Toggles,
//! Custom Collection Manager, and Live Matugen / Soberano Themes Sync.

use crate::library::{SoberanoSteamConfig, SteamLayoutMode};
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, Label, Orientation, PolicyType,
    ScrolledWindow, Separator,
};
use soberano_theme_style::ThemeUiStyle;
use std::cell::RefCell;
use std::rc::Rc;

pub struct CustomizeTabHandle {
    pub widget: GtkBox,
    pub refresh_collections_ui: Rc<dyn Fn()>,
    pub sync_controls_ui: Rc<dyn Fn()>,
}

pub fn build_customize_tab(
    cfg_state: Rc<RefCell<SoberanoSteamConfig>>,
    on_apply_appearance: Rc<dyn Fn()>,
    on_collections_changed: Rc<dyn Fn()>,
    on_toast: Rc<dyn Fn(String)>,
) -> CustomizeTabHandle {
    let outer = GtkBox::new(Orientation::Vertical, 0);
    outer.set_hexpand(true);
    outer.set_vexpand(true);

    let scroll_inner = GtkBox::new(Orientation::Vertical, 14);
    scroll_inner.set_margin_top(16);
    scroll_inner.set_margin_bottom(16);
    scroll_inner.set_margin_start(18);
    scroll_inner.set_margin_end(18);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .child(&scroll_inner)
        .build();
    outer.append(&scroll);

    // =========================================================================
    // SECTION 1: LIVE SOBERANO LAYOUT PRESETS (4 STRUCTURAL MODES)
    // =========================================================================
    let layout_card = GtkBox::new(Orientation::Vertical, 10);
    layout_card.add_css_class("steam-hero-card");

    let lh = Label::new(Some("󰕰  LAYOUTS DO SOBERANO STEAM (TROCA AO VIVO SEM REINICIAR)"));
    lh.add_css_class("steam-h2");
    lh.set_halign(Align::Start);
    layout_card.append(&lh);

    let lsub = Label::new(Some(
        "Escolha como a Biblioteca se organiza. Todas as cores, bordas e texturas continuam 100% adaptadas ao seu tema Matugen ativo.",
    ));
    lsub.add_css_class("steam-muted");
    lsub.set_halign(Align::Start);
    lsub.set_wrap(true);
    layout_card.append(&lsub);

    let layout_flow = GtkBox::new(Orientation::Horizontal, 10);
    layout_flow.set_homogeneous(true);

    let modes = [
        (SteamLayoutMode::Classic, "󰍺"),
        (SteamLayoutMode::Showcase, "󰊴"),
        (SteamLayoutMode::Compact, "󰘳"),
        (SteamLayoutMode::Shelf, "󰉋"),
    ];
    let cur_layout = cfg_state.borrow().appearance.layout;
    let mut layout_btns: Vec<(SteamLayoutMode, Button)> = Vec::new();
    for (mode, icon) in modes {
        let btn = Button::new();
        btn.add_css_class("steam-layout-card");
        if mode == cur_layout {
            btn.add_css_class("active");
        }
        let col = GtkBox::new(Orientation::Vertical, 6);
        let t = Label::new(Some(&format!("{icon}  {}", mode.title())));
        t.add_css_class("steam-h2");
        t.set_halign(Align::Start);
        let d = Label::new(Some(mode.description()));
        d.add_css_class("steam-muted");
        d.set_halign(Align::Start);
        d.set_wrap(true);
        col.append(&t);
        col.append(&d);
        btn.set_child(Some(&col));
        layout_flow.append(&btn);
        layout_btns.push((mode, btn));
    }
    let layout_btns_rc = Rc::new(layout_btns);
    for (mode, btn) in layout_btns_rc.iter() {
        let m = *mode;
        let all_b = Rc::clone(&layout_btns_rc);
        let cfg_r = Rc::clone(&cfg_state);
        let apply_c = Rc::clone(&on_apply_appearance);
        let toast_c = Rc::clone(&on_toast);
        btn.connect_clicked(move |_| {
            for (m2, b2) in all_b.iter() {
                if *m2 == m {
                    b2.add_css_class("active");
                } else {
                    b2.remove_css_class("active");
                }
            }
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.appearance.layout = m;
                let _ = cfg.save();
            }
            apply_c();
            toast_c(format!("✓ Layout '{}' aplicado ao vivo.", m.title()));
        });
    }
    layout_card.append(&layout_flow);
    scroll_inner.append(&layout_card);

    // =========================================================================
    // SECTION 1B: 8 MATUGEN-ADAPTIVE STEAM MATERIALS (ZERO HARDCODED HEX)
    // =========================================================================
    let mat_card = GtkBox::new(Orientation::Vertical, 10);
    mat_card.add_css_class("steam-card");
    let mh = Label::new(Some(
        "󰏘  MATERIAIS DE SUPERFÍCIE DO SOBERANO STEAM (8 ESTILOS · 100% MATUGEN)",
    ));
    mh.add_css_class("steam-h2");
    mh.set_halign(Align::Start);
    mat_card.append(&mh);

    let msub = Label::new(Some(
        "Altera superfícies, bordas, texturas e tipografia mantendo 100% das cores do seu wallpaper. Sincronizado ao vivo com a aba Steam do Soberano Themes.",
    ));
    msub.add_css_class("steam-muted");
    msub.set_halign(Align::Start);
    msub.set_wrap(true);
    mat_card.append(&msub);

    let mat_row1 = GtkBox::new(Orientation::Horizontal, 10);
    mat_row1.set_homogeneous(true);
    let mat_row2 = GtkBox::new(Orientation::Horizontal, 10);
    mat_row2.set_homogeneous(true);
    let cur_mat = cfg_state.borrow().appearance.material.clone();
    let mut mat_btns: Vec<(String, Button)> = Vec::new();
    for (idx, m) in soberano_theme_style::STEAM_MATERIALS.iter().enumerate() {
        let btn = Button::new();
        btn.add_css_class("steam-layout-card");
        if m.slug == cur_mat {
            btn.add_css_class("active");
        }
        let col = GtkBox::new(Orientation::Vertical, 4);
        let t = Label::new(Some(m.title));
        t.add_css_class("steam-h2");
        t.set_halign(Align::Start);
        let d = Label::new(Some(m.summary));
        d.add_css_class("steam-muted");
        d.set_halign(Align::Start);
        d.set_wrap(true);
        col.append(&t);
        col.append(&d);
        btn.set_child(Some(&col));
        if idx < 4 {
            mat_row1.append(&btn);
        } else {
            mat_row2.append(&btn);
        }
        mat_btns.push((m.slug.to_string(), btn));
    }
    let mat_btns_rc = Rc::new(mat_btns);
    for (slug, btn) in mat_btns_rc.iter() {
        let sl = slug.clone();
        let all_m = Rc::clone(&mat_btns_rc);
        let cfg_r = Rc::clone(&cfg_state);
        let apply_c = Rc::clone(&on_apply_appearance);
        let toast_c = Rc::clone(&on_toast);
        btn.connect_clicked(move |_| {
            for (s2, b2) in all_m.iter() {
                if *s2 == sl {
                    b2.add_css_class("active");
                } else {
                    b2.remove_css_class("active");
                }
            }
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.appearance.material = sl.clone();
                let _ = cfg.save();
            }
            apply_c();
            let title = soberano_theme_style::STEAM_MATERIALS
                .iter()
                .find(|m| m.slug == sl)
                .map(|m| m.title)
                .unwrap_or(&sl);
            toast_c(format!("✓ Material '{title}' aplicado ao vivo (100% Matugen)."));
        });
    }
    mat_card.append(&mat_row1);
    mat_card.append(&mat_row2);
    scroll_inner.append(&mat_card);

    // =========================================================================
    // SECTION 2: VISUAL DENSITY, OPACITY, GLOW & PANEL VISIBILITY
    // =========================================================================
    let split = GtkBox::new(Orientation::Horizontal, 14);
    split.set_homogeneous(true);

    let vis_card = GtkBox::new(Orientation::Vertical, 10);
    vis_card.add_css_class("steam-card");
    let vh = Label::new(Some("󰏘  ESCALA, VIDRO & ELEMENTOS VISÍVEIS"));
    vh.add_css_class("steam-h2");
    vh.set_halign(Align::Start);
    vis_card.append(&vh);

    // Card scale presets
    let sc_lbl = Label::new(Some("Tamanho das Capas na Biblioteca e Loja:"));
    sc_lbl.add_css_class("steam-muted");
    sc_lbl.set_halign(Align::Start);
    vis_card.append(&sc_lbl);

    let sc_row = GtkBox::new(Orientation::Horizontal, 6);
    let cur_scale = cfg_state.borrow().appearance.card_scale;
    let scale_opts = [(85u32, "85% Compacto"), (100, "100% Padrão"), (115, "115% Grande"), (130, "130% Vitrine")];
    let mut scale_btns = Vec::new();
    for (val, lbl) in scale_opts {
        let b = Button::with_label(lbl);
        b.add_css_class("steam-chip");
        if cur_scale == val {
            b.add_css_class("active");
        }
        sc_row.append(&b);
        scale_btns.push((val, b));
    }
    let scale_btns_rc = Rc::new(scale_btns);
    for (val, b) in scale_btns_rc.iter() {
        let v = *val;
        let all = Rc::clone(&scale_btns_rc);
        let cfg_r = Rc::clone(&cfg_state);
        let apply_c = Rc::clone(&on_apply_appearance);
        b.connect_clicked(move |_| {
            for (v2, b2) in all.iter() {
                if *v2 == v {
                    b2.add_css_class("active");
                } else {
                    b2.remove_css_class("active");
                }
            }
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.appearance.card_scale = v;
                let _ = cfg.save();
            }
            apply_c();
        });
    }
    vis_card.append(&sc_row);

    // Surface opacity presets
    let op_lbl = Label::new(Some("Opacidade dos Painéis / Superfícies:"));
    op_lbl.add_css_class("steam-muted");
    op_lbl.set_halign(Align::Start);
    vis_card.append(&op_lbl);

    let op_row = GtkBox::new(Orientation::Horizontal, 6);
    let cur_op = cfg_state.borrow().appearance.surface_opacity;
    let op_opts = [(70u32, "70% Vidro"), (86, "86% Equilibrado"), (94, "94% Fosco"), (100, "100% Sólido")];
    let mut op_btns = Vec::new();
    for (val, lbl) in op_opts {
        let b = Button::with_label(lbl);
        b.add_css_class("steam-chip");
        if cur_op == val {
            b.add_css_class("active");
        }
        op_row.append(&b);
        op_btns.push((val, b));
    }
    let op_btns_rc = Rc::new(op_btns);
    for (val, b) in op_btns_rc.iter() {
        let v = *val;
        let all = Rc::clone(&op_btns_rc);
        let cfg_r = Rc::clone(&cfg_state);
        let apply_c = Rc::clone(&on_apply_appearance);
        b.connect_clicked(move |_| {
            for (v2, b2) in all.iter() {
                if *v2 == v {
                    b2.add_css_class("active");
                } else {
                    b2.remove_css_class("active");
                }
            }
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.appearance.surface_opacity = v;
                let _ = cfg.save();
            }
            apply_c();
        });
    }
    vis_card.append(&op_row);

    vis_card.append(&Separator::new(Orientation::Horizontal));

    let app_snap = cfg_state.borrow().appearance.clone();
    let chk_glow = CheckButton::with_label("Destaque de borda Accent nos cards e Hero");
    chk_glow.set_active(app_snap.accent_glow);
    let chk_pdb = CheckButton::with_label("Exibir selo ProtonDB ao vivo na Biblioteca");
    chk_pdb.set_active(app_snap.show_protondb);
    let chk_live = CheckButton::with_label("Exibir contador de jogadores online agora");
    chk_live.set_active(app_snap.show_live_players);
    let chk_news = CheckButton::with_label("Exibir painel de Novidades & Patch Notes na Biblioteca");
    chk_news.set_active(app_snap.show_news_panel);
    let chk_ach = CheckButton::with_label("Exibir painel de Conquistas Globais na Biblioteca");
    chk_ach.set_active(app_snap.show_achievements_panel);
    let chk_auto_sd = CheckButton::with_label(
        "Encerrar Steam silenciosa automaticamente ao fechar o jogo (0 MB em repouso)",
    );
    chk_auto_sd.set_active(cfg_state.borrow().auto_shutdown_steam_bridge);

    for (chk, idx) in [
        (&chk_glow, 0u8),
        (&chk_pdb, 1),
        (&chk_live, 2),
        (&chk_news, 3),
        (&chk_ach, 4),
    ] {
        vis_card.append(chk);
        let cfg_r = Rc::clone(&cfg_state);
        let apply_c = Rc::clone(&on_apply_appearance);
        chk.connect_toggled(move |c| {
            let on = c.is_active();
            {
                let mut cfg = cfg_r.borrow_mut();
                match idx {
                    0 => cfg.appearance.accent_glow = on,
                    1 => cfg.appearance.show_protondb = on,
                    2 => cfg.appearance.show_live_players = on,
                    3 => cfg.appearance.show_news_panel = on,
                    _ => cfg.appearance.show_achievements_panel = on,
                }
                let _ = cfg.save();
            }
            apply_c();
        });
    }
    vis_card.append(&chk_auto_sd);
    {
        let cfg_r = Rc::clone(&cfg_state);
        let toast_c = Rc::clone(&on_toast);
        chk_auto_sd.connect_toggled(move |c| {
            let on = c.is_active();
            {
                let mut cfg = cfg_r.borrow_mut();
                cfg.auto_shutdown_steam_bridge = on;
                let _ = cfg.save();
            }
            toast_c(if on {
                "✓ Auto-shutdown da Steam silenciosa ativado (0 MB após fechar jogos).".to_string()
            } else {
                "Auto-shutdown desativado: a ponte Steam permanecerá aberta após fechar jogos."
                    .to_string()
            });
        });
    }

    vis_card.append(&Separator::new(Orientation::Horizontal));

    // Soberano Theme Integration strip
    let st_now = ThemeUiStyle::active();
    let theme_info_lbl = Label::new(Some(&format!(
        "Tema Soberano ativo: Matugen 100% dinâmico · Raio {}px / {}px · Fonte {}",
        st_now.shell_radius, st_now.card_radius, st_now.font_family
    )));
    theme_info_lbl.add_css_class("steam-muted");
    theme_info_lbl.set_halign(Align::Start);
    theme_info_lbl.set_wrap(true);
    vis_card.append(&theme_info_lbl);

    let th_row = GtkBox::new(Orientation::Horizontal, 8);
    let btn_reload_matugen = Button::with_label("󰑐  Recarregar Tema Matugen Agora");
    btn_reload_matugen.add_css_class("steam-primary-btn");
    {
        let apply_c = Rc::clone(&on_apply_appearance);
        let toast_c = Rc::clone(&on_toast);
        let lbl_c = theme_info_lbl.clone();
        btn_reload_matugen.connect_clicked(move |_| {
            apply_c();
            let st = ThemeUiStyle::active();
            lbl_c.set_text(&format!(
                "Tema Soberano sincronizado: Matugen 100% dinâmico · Raio {}px / {}px · Fonte {}",
                st.shell_radius, st.card_radius, st.font_family
            ));
            toast_c("✓ CSS e paleta Matugen recarregados ao vivo.".to_string());
        });
    }
    let btn_open_themes = Button::with_label("󰏘  Abrir Soberano Themes");
    btn_open_themes.add_css_class("steam-secondary-btn");
    {
        let toast_c = Rc::clone(&on_toast);
        btn_open_themes.connect_clicked(move |_| {
            let home = std::env::var("HOME").unwrap_or_default();
            let cand = format!("{home}/dotfiles/scripts/soberano-theme-rs");
            let launched = std::process::Command::new(&cand)
                .spawn()
                .or_else(|_| std::process::Command::new("soberano-theme-rs").spawn());
            match launched {
                Ok(_) => toast_c("Abrindo Soberano Themes...".to_string()),
                Err(e) => toast_c(format!("Soberano Themes indisponível: {e}")),
            }
        });
    }
    th_row.append(&btn_reload_matugen);
    th_row.append(&btn_open_themes);
    vis_card.append(&th_row);
    split.append(&vis_card);

    // =========================================================================
    // SECTION 3: CUSTOM COLLECTIONS MANAGER
    // =========================================================================
    let col_card = GtkBox::new(Orientation::Vertical, 10);
    col_card.add_css_class("steam-card");
    let ch = Label::new(Some("󰉋  COLEÇÕES PERSONALIZADAS DA BIBLIOTECA"));
    ch.add_css_class("steam-h2");
    ch.set_halign(Align::Start);
    col_card.append(&ch);

    let csub = Label::new(Some(
        "Organize seus jogos em coleções (ex.: Zerando Agora, Co-op, RPGs, Linux Nativo) e filtre direto na Biblioteca.",
    ));
    csub.add_css_class("steam-muted");
    csub.set_halign(Align::Start);
    csub.set_wrap(true);
    col_card.append(&csub);

    let add_row = GtkBox::new(Orientation::Horizontal, 8);
    let col_entry = Entry::new();
    col_entry.add_css_class("steam-input");
    col_entry.set_hexpand(true);
    col_entry.set_placeholder_text(Some("Nome da nova coleção (ex.: Zerando Agora)..."));
    let btn_add_col = Button::with_label("+ Criar");
    btn_add_col.add_css_class("steam-primary-btn");
    add_row.append(&col_entry);
    add_row.append(&btn_add_col);
    col_card.append(&add_row);

    let col_list_box = GtkBox::new(Orientation::Vertical, 6);
    col_card.append(&col_list_box);

    let refresh_collections_ui: Rc<dyn Fn()> = {
        let lbox = col_list_box.clone();
        let cfg_r = Rc::clone(&cfg_state);
        let on_chg = Rc::clone(&on_collections_changed);
        let toast_c = Rc::clone(&on_toast);
        Rc::new(move || {
            while let Some(c) = lbox.first_child() {
                lbox.remove(&c);
            }
            let snap: Vec<(String, usize)> = cfg_r
                .borrow()
                .collections
                .iter()
                .map(|(k, v)| (k.clone(), v.len()))
                .collect();
            if snap.is_empty() {
                let empty = Label::new(Some(
                    "Nenhuma coleção criada ainda. Crie acima ou diretamente na página de qualquer jogo.",
                ));
                empty.add_css_class("steam-muted");
                empty.set_halign(Align::Start);
                empty.set_wrap(true);
                lbox.append(&empty);
                return;
            }
            for (name, count) in snap {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                row.add_css_class("steam-edition-row");
                let nl = Label::new(Some(&format!("󰉋  {name}")));
                nl.set_hexpand(true);
                nl.set_halign(Align::Start);
                let cnt = Label::new(Some(&format!("{count} jogo(s)")));
                cnt.add_css_class("steam-badge-neutral");
                let bdel = Button::with_label("Remover");
                bdel.add_css_class("steam-danger-btn");
                let cfg_c = Rc::clone(&cfg_r);
                let name_c = name.clone();
                let chg_c = Rc::clone(&on_chg);
                let tc = Rc::clone(&toast_c);
                bdel.connect_clicked(move |_| {
                    {
                        let mut cfg = cfg_c.borrow_mut();
                        cfg.collections.remove(&name_c);
                        let _ = cfg.save();
                    }
                    chg_c();
                    tc(format!("Coleção '{name_c}' removida."));
                });
                row.append(&nl);
                row.append(&cnt);
                row.append(&bdel);
                lbox.append(&row);
            }
        })
    };
    refresh_collections_ui();

    {
        let create_col = {
            let ce = col_entry.clone();
            let cfg_r = Rc::clone(&cfg_state);
            let chg_c = Rc::clone(&on_collections_changed);
            let tc = Rc::clone(&on_toast);
            Rc::new(move || {
                let name = ce.text().trim().to_string();
                if name.is_empty() {
                    return;
                }
                ce.set_text("");
                {
                    let mut cfg = cfg_r.borrow_mut();
                    cfg.collections.entry(name.clone()).or_default();
                    let _ = cfg.save();
                }
                chg_c();
                tc(format!("✓ Coleção '{name}' criada."));
            })
        };
        let c1 = Rc::clone(&create_col);
        btn_add_col.connect_clicked(move |_| c1());
        let c2 = Rc::clone(&create_col);
        col_entry.connect_activate(move |_| c2());
    }

    // Art customization tip
    col_card.append(&Separator::new(Orientation::Horizontal));
    let art_tip = Label::new(Some(
        "󰸉  Artes customizadas (estilo SteamGridDB): na Biblioteca, clique em 'Arte' em qualquer jogo para escolher um banner Hero ou capa vertical local (PNG/JPG/WebP).",
    ));
    art_tip.add_css_class("steam-muted");
    art_tip.set_halign(Align::Start);
    art_tip.set_wrap(true);
    col_card.append(&art_tip);

    split.append(&col_card);
    scroll_inner.append(&split);

    let sync_controls_ui: Rc<dyn Fn()> = {
        let cfg_r = Rc::clone(&cfg_state);
        let lb = Rc::clone(&layout_btns_rc);
        let mb = Rc::clone(&mat_btns_rc);
        let sb = Rc::clone(&scale_btns_rc);
        let ob = Rc::clone(&op_btns_rc);
        let asd = chk_auto_sd.clone();
        let th_lbl = theme_info_lbl.clone();
        Rc::new(move || {
            let (app, auto_sd) = {
                let c = cfg_r.borrow();
                (c.appearance.clone(), c.auto_shutdown_steam_bridge)
            };
            if asd.is_active() != auto_sd {
                asd.set_active(auto_sd);
            }
            for (m, b) in lb.iter() {
                if *m == app.layout {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            for (s, b) in mb.iter() {
                if *s == app.material {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            for (v, b) in sb.iter() {
                if *v == app.card_scale {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            for (v, b) in ob.iter() {
                if *v == app.surface_opacity {
                    b.add_css_class("active");
                } else {
                    b.remove_css_class("active");
                }
            }
            let st = ThemeUiStyle::active();
            th_lbl.set_text(&format!(
                "Tema Soberano ativo: {} (Matugen 100% dinâmico · hot-reload automático) · Raio {}px / {}px · Fonte {}",
                st.display_name, st.shell_radius, st.card_radius, st.font_family
            ));
        })
    };

    CustomizeTabHandle {
        widget: outer,
        refresh_collections_ui,
        sync_controls_ui,
    }
}
