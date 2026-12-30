//! Theme-integrated GTK4 UI for the AppImages tab inside `soberano-sysup-rs`.
//! Uses exclusively Soberano Matugen/ThemeUiStyle CSS classes (zero hardcoded hex).

use crate::appimage::{
    self, AppImageEntry, AppImageRegistry, IntegrateOptions, LooseAppImage, ReleaseUpdate,
};
use gtk4::prelude::*;
use gtk4::{
    gio, glib, pango, Align, Box as GtkBox, Button, CheckButton, Entry, FileDialog, FileFilter,
    Image, Label, Orientation, PolicyType, ScrolledWindow, Window,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

fn shorten_home(path: &Path) -> String {
    let s = path.display().to_string();
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() && s.starts_with(&home) {
            return format!("~{}", &s[home.len()..]);
        }
    }
    s
}

enum WorkerEvent {
    Scanned {
        reg: AppImageRegistry,
        loose: Vec<LooseAppImage>,
    },
    Integrated(Result<AppImageEntry, String>),
    CheckedAll {
        updates: HashMap<String, ReleaseUpdate>,
        errors: Vec<String>,
        checked_count: usize,
    },
    Updated {
        slug: String,
        result: Result<AppImageEntry, String>,
    },
    RolledBack(Result<AppImageEntry, String>),
    Removed(Result<String, String>),
}

struct UiState {
    reg: AppImageRegistry,
    loose: Vec<LooseAppImage>,
    updates: HashMap<String, ReleaseUpdate>,
    busy: bool,
}

fn set_status_msg(lbl: &Label, text: &str, kind: &str) {
    lbl.remove_css_class("sysup-sub");
    lbl.remove_css_class("sysup-status-ok");
    lbl.remove_css_class("sysup-status-err");
    match kind {
        "ok" => lbl.add_css_class("sysup-status-ok"),
        "err" => lbl.add_css_class("sysup-status-err"),
        _ => lbl.add_css_class("sysup-sub"),
    }
    lbl.set_text(text);
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn make_app_icon(icon_path: &str) -> Image {
    let img = if icon_path.starts_with('/') && Path::new(icon_path).is_file() {
        Image::from_file(icon_path)
    } else if !icon_path.trim().is_empty() {
        Image::from_icon_name(icon_path)
    } else {
        Image::from_icon_name("application-x-executable")
    };
    img.set_pixel_size(36);
    img.add_css_class("appimage-icon");
    img
}

/// Builds the AppImages tab widget and wires background worker channels.
/// Returns `(root_box, trigger_refresh_fn)` so `main.rs` can also refresh when switching tabs.
pub(crate) fn build_appimage_tab(
    window: &Window,
    tab_btn: &Button,
    close_window: Rc<dyn Fn()>,
) -> (GtkBox, Rc<dyn Fn()>) {
    let root = GtkBox::new(Orientation::Vertical, 10);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let init_reg = appimage::load_registry();
    let state = Rc::new(RefCell::new(UiState {
        reg: init_reg.clone(),
        loose: Vec::new(),
        updates: HashMap::new(),
        busy: false,
    }));

    let (tx, rx) = mpsc::channel::<WorkerEvent>();

    // Toolbar
    let toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let btn_add = Button::with_label("󰐕  Integrar .AppImage");
    btn_add.add_css_class("action-start");
    btn_add.set_tooltip_text(Some(
        "Seleciona um arquivo .AppImage, extrai ícone/.desktop com segurança e integra ao launcher",
    ));

    let btn_check = Button::with_label("󰑓  Checar Updates");
    btn_check.add_css_class("scope-btn");
    btn_check.set_tooltip_text(Some(
        "Consulta a última release no GitHub de todos os AppImages configurados",
    ));

    let btn_dir = Button::with_label(&format!("󰉋  {}", shorten_home(&init_reg.install_dir)));
    btn_dir.add_css_class("scope-btn");
    btn_dir.set_tooltip_text(Some(
        "Pasta padrão onde novos AppImages movidos serão organizados (clique para alterar)",
    ));

    let btn_rescan = Button::with_label("󰑐");
    btn_rescan.add_css_class("scope-btn");
    btn_rescan.set_tooltip_text(Some("Reescanear AppImages integrados e soltos no disco"));

    let tb_spacer = GtkBox::new(Orientation::Horizontal, 0);
    tb_spacer.set_hexpand(true);

    toolbar.append(&btn_add);
    toolbar.append(&btn_check);
    toolbar.append(&tb_spacer);
    toolbar.append(&btn_dir);
    toolbar.append(&btn_rescan);
    root.append(&toolbar);

    // Scrollable main list
    let scroll = ScrolledWindow::new();
    scroll.add_css_class("appimage-scroll");
    scroll.set_hscrollbar_policy(PolicyType::Never);
    scroll.set_vscrollbar_policy(PolicyType::Automatic);
    scroll.set_min_content_height(280);
    scroll.set_max_content_height(430);
    scroll.set_propagate_natural_height(true);
    scroll.set_vexpand(true);

    let list_box = GtkBox::new(Orientation::Vertical, 8);
    list_box.set_margin_end(4);
    scroll.set_child(Some(&list_box));
    root.append(&scroll);

    // Bottom status & close row
    let bottom = GtkBox::new(Orientation::Horizontal, 8);
    let status_lbl = Label::new(Some("Carregando AppImages..."));
    status_lbl.add_css_class("sysup-sub");
    status_lbl.set_halign(Align::Start);
    status_lbl.set_hexpand(true);
    status_lbl.set_wrap(true);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("action-cancel");
    {
        let cw = Rc::clone(&close_window);
        btn_close.connect_clicked(move |_| cw());
    }

    bottom.append(&status_lbl);
    bottom.append(&btn_close);
    root.append(&bottom);

    let trigger_scan: Rc<dyn Fn()> = {
        let tx = tx.clone();
        Rc::new(move || {
            let tx_bg = tx.clone();
            std::thread::spawn(move || {
                let reg = appimage::load_registry();
                let loose = appimage::scan_loose_appimages(&reg);
                let _ = tx_bg.send(WorkerEvent::Scanned { reg, loose });
            });
        })
    };

    // Renderer closure: rebuilds integrated + loose cards cleanly from `state`
    let render_list: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        let list_box = list_box.clone();
        let status_lbl = status_lbl.clone();
        let btn_dir = btn_dir.clone();
        let tab_btn = tab_btn.clone();
        let tx = tx.clone();
        let trigger_scan_ref = Rc::clone(&trigger_scan);

        Rc::new(move || {
            clear_box(&list_box);
            let (reg, loose, updates) = {
                let st = state.borrow();
                (st.reg.clone(), st.loose.clone(), st.updates.clone())
            };

            btn_dir.set_label(&format!("󰉋  {}", shorten_home(&reg.install_dir)));
            let upd_avail_count = updates.values().filter(|u| u.update_available).count();
            if upd_avail_count > 0 {
                tab_btn.set_label(&format!(
                    "󰏖  AppImages ({} • ↑{})",
                    reg.apps.len(),
                    upd_avail_count
                ));
            } else if !reg.apps.is_empty() {
                tab_btn.set_label(&format!("󰏖  AppImages ({})", reg.apps.len()));
            } else {
                tab_btn.set_label("󰏖  AppImages");
            }

            // Section 1: Integrated AppImages
            let sec1 = Label::new(Some(&format!(
                "󰏖  Integrados no Soberano ({})",
                reg.apps.len()
            )));
            sec1.add_css_class("sysup-section-lbl");
            sec1.set_halign(Align::Start);
            list_box.append(&sec1);

            if reg.apps.is_empty() {
                let empty_card = GtkBox::new(Orientation::Vertical, 4);
                empty_card.add_css_class("sysup-card");
                let l1 = Label::new(Some("Nenhum AppImage integrado ainda."));
                l1.add_css_class("mode-title");
                l1.set_halign(Align::Start);
                let l2 = Label::new(Some(
                    "Clique em '+ Integrar .AppImage' acima ou integre com 1 clique algum dos arquivos encontrados abaixo.",
                ));
                l2.add_css_class("mode-desc");
                l2.set_halign(Align::Start);
                l2.set_wrap(true);
                empty_card.append(&l1);
                empty_card.append(&l2);
                list_box.append(&empty_card);
            } else {
                for app in &reg.apps {
                    let card = GtkBox::new(Orientation::Vertical, 6);
                    card.add_css_class("sysup-card");
                    card.add_css_class("appimage-card");

                    let top = GtkBox::new(Orientation::Horizontal, 10);
                    let icon = make_app_icon(&app.icon_path);
                    top.append(&icon);

                    let info = GtkBox::new(Orientation::Vertical, 2);
                    info.set_hexpand(true);

                    let title_row = GtkBox::new(Orientation::Horizontal, 6);
                    let name_lbl = Label::new(Some(&app.name));
                    name_lbl.add_css_class("mode-title");
                    name_lbl.set_halign(Align::Start);
                    name_lbl.set_ellipsize(pango::EllipsizeMode::End);
                    title_row.append(&name_lbl);

                    if !app.version.is_empty() {
                        let ver_badge = Label::new(Some(&format!("v{}", app.version)));
                        ver_badge.add_css_class("sysup-badge-off");
                        title_row.append(&ver_badge);
                    }

                    if let Some(upd) = updates.get(&app.slug) {
                        let u_badge = if upd.update_available {
                            let l = Label::new(Some(&format!("↑ v{}", upd.latest_version)));
                            l.add_css_class("sysup-badge-on");
                            l
                        } else {
                            let l = Label::new(Some("✓ Atual"));
                            l.add_css_class("sysup-badge-off");
                            l
                        };
                        title_row.append(&u_badge);
                    }

                    let src_part = if app.github_repo.is_empty() {
                        "sem fonte GitHub".to_string()
                    } else {
                        format!("github:{}", app.github_repo)
                    };
                    let meta_text = format!(
                        "{} • {} • {}",
                        appimage::human_size(app.size_bytes),
                        src_part,
                        shorten_home(&app.exec_path)
                    );
                    let meta_lbl = Label::new(Some(&meta_text));
                    meta_lbl.add_css_class("appimage-meta");
                    meta_lbl.set_halign(Align::Start);
                    meta_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
                    meta_lbl.set_tooltip_text(Some(&app.exec_path.display().to_string()));

                    info.append(&title_row);
                    info.append(&meta_lbl);
                    top.append(&info);

                    // Action buttons
                    let acts = GtkBox::new(Orientation::Horizontal, 5);
                    acts.set_valign(Align::Center);

                    let btn_open = Button::with_label("▶");
                    btn_open.add_css_class("scope-btn");
                    btn_open.set_tooltip_text(Some("Abrir aplicativo"));
                    {
                        let app_c = app.clone();
                        let st_lbl = status_lbl.clone();
                        btn_open.connect_clicked(move |_| match appimage::launch_integrated_app(&app_c) {
                            Ok(()) => set_status_msg(
                                &st_lbl,
                                &format!("✓ Abrindo {}...", app_c.name),
                                "ok",
                            ),
                            Err(e) => set_status_msg(&st_lbl, &e, "err"),
                        });
                    }
                    acts.append(&btn_open);

                    if !app.github_repo.is_empty() {
                        let upd_opt = updates.get(&app.slug).cloned();
                        let has_avail = upd_opt
                            .as_ref()
                            .map(|u| u.update_available)
                            .unwrap_or(false);
                        let btn_upd = Button::with_label(if has_avail { "↑ Atualizar" } else { "󰑓" });
                        if has_avail {
                            btn_upd.add_css_class("action-start");
                        } else {
                            btn_upd.add_css_class("scope-btn");
                        }
                        btn_upd.set_tooltip_text(Some(if has_avail {
                            "Baixar e aplicar atualização atômica (mantém backup .prev)"
                        } else {
                            "Verificar ou baixar última release no GitHub"
                        }));
                        {
                            let app_c = app.clone();
                            let tx_u = tx.clone();
                            let st_lbl = status_lbl.clone();
                            let st_rc = Rc::clone(&state);
                            btn_upd.connect_clicked(move |_| {
                                if st_rc.borrow().busy {
                                    set_status_msg(&st_lbl, "Aguarde a operação em andamento...", "sub");
                                    return;
                                }
                                st_rc.borrow_mut().busy = true;
                                set_status_msg(
                                    &st_lbl,
                                    &format!("Verificando/baixando {} no GitHub...", app_c.name),
                                    "sub",
                                );
                                let tx_bg = tx_u.clone();
                                let app_bg = app_c.clone();
                                let cached = upd_opt.clone();
                                std::thread::spawn(move || {
                                    let res = (|| -> Result<AppImageEntry, String> {
                                        let upd = match cached {
                                            Some(u) if u.update_available => u,
                                            _ => appimage::check_github_update(&app_bg)?,
                                        };
                                        if !upd.update_available {
                                            return Err(format!(
                                                "{} já está na última versão ({}).",
                                                app_bg.name, upd.latest_version
                                            ));
                                        }
                                        appimage::apply_github_update(&upd)
                                    })();
                                    let _ = tx_bg.send(WorkerEvent::Updated {
                                        slug: app_bg.slug,
                                        result: res,
                                    });
                                });
                            });
                        }
                        acts.append(&btn_upd);
                    }

                    if app.has_rollback() {
                        let btn_rb = Button::with_label("↩");
                        btn_rb.add_css_class("scope-btn");
                        btn_rb.set_tooltip_text(Some("Restaurar versão anterior (.prev)"));
                        {
                            let slug = app.slug.clone();
                            let name = app.name.clone();
                            let tx_r = tx.clone();
                            let st_lbl = status_lbl.clone();
                            btn_rb.connect_clicked(move |_| {
                                set_status_msg(
                                    &st_lbl,
                                    &format!("Restaurando backup anterior de {name}..."),
                                    "sub",
                                );
                                let tx_bg = tx_r.clone();
                                let slug_bg = slug.clone();
                                std::thread::spawn(move || {
                                    let _ = tx_bg.send(WorkerEvent::RolledBack(
                                        appimage::rollback_appimage(&slug_bg),
                                    ));
                                });
                            });
                        }
                        acts.append(&btn_rb);
                    }

                    let btn_cfg = Button::with_label("⚙");
                    btn_cfg.add_css_class("scope-btn");
                    btn_cfg.set_tooltip_text(Some("Configurar GitHub, flags e remoção"));
                    acts.append(&btn_cfg);

                    top.append(&acts);
                    card.append(&top);

                    // Inline expandable config drawer
                    let drawer = GtkBox::new(Orientation::Vertical, 6);
                    drawer.add_css_class("appimage-drawer");
                    drawer.set_visible(false);

                    let r1 = GtkBox::new(Orientation::Horizontal, 6);
                    let l_gh = Label::new(Some("GitHub:"));
                    l_gh.add_css_class("sysup-sub");
                    let e_gh = Entry::new();
                    e_gh.add_css_class("time-entry");
                    e_gh.set_hexpand(true);
                    e_gh.set_placeholder_text(Some("dono/repositorio (ex: ebkr/r2modmanPlus)"));
                    e_gh.set_text(&app.github_repo);

                    let l_pat = Label::new(Some("Asset:"));
                    l_pat.add_css_class("sysup-sub");
                    let e_pat = Entry::new();
                    e_pat.add_css_class("time-entry");
                    e_pat.set_width_chars(16);
                    e_pat.set_placeholder_text(Some("*.AppImage"));
                    e_pat.set_text(&app.asset_pattern);

                    r1.append(&l_gh);
                    r1.append(&e_gh);
                    r1.append(&l_pat);
                    r1.append(&e_pat);
                    drawer.append(&r1);

                    let r2 = GtkBox::new(Orientation::Horizontal, 10);
                    let chk_ns = CheckButton::with_label("--no-sandbox");
                    chk_ns.add_css_class("sysup-sub");
                    chk_ns.set_active(app.no_sandbox);

                    let chk_wl = CheckButton::with_label("Wayland env");
                    chk_wl.add_css_class("sysup-sub");
                    chk_wl.set_active(app.wayland_flags);

                    let chk_sym = CheckButton::with_label(&format!("CLI ~/.local/bin/{}", app.slug));
                    chk_sym.add_css_class("sysup-sub");
                    chk_sym.set_active(app.bin_symlink.is_some());

                    r2.append(&chk_ns);
                    r2.append(&chk_wl);
                    r2.append(&chk_sym);
                    drawer.append(&r2);

                    let r3 = GtkBox::new(Orientation::Horizontal, 6);
                    let btn_save = Button::with_label("Salvar Config");
                    btn_save.add_css_class("action-secondary");
                    {
                        let slug = app.slug.clone();
                        let eg = e_gh.clone();
                        let ep = e_pat.clone();
                        let c1 = chk_ns.clone();
                        let c2 = chk_wl.clone();
                        let c3 = chk_sym.clone();
                        let st_lbl = status_lbl.clone();
                        let scan_fn = Rc::clone(&trigger_scan_ref);
                        btn_save.connect_clicked(move |_| {
                            match appimage::update_app_settings(
                                &slug,
                                &eg.text(),
                                &ep.text(),
                                c1.is_active(),
                                c2.is_active(),
                                c3.is_active(),
                            ) {
                                Ok(updated) => {
                                    set_status_msg(
                                        &st_lbl,
                                        &format!("✓ Configurações de {} salvas.", updated.name),
                                        "ok",
                                    );
                                    scan_fn();
                                }
                                Err(e) => set_status_msg(&st_lbl, &e, "err"),
                            }
                        });
                    }

                    let r3_sp = GtkBox::new(Orientation::Horizontal, 0);
                    r3_sp.set_hexpand(true);

                    let btn_unint = Button::with_label("Desintegrar");
                    btn_unint.add_css_class("scope-btn");
                    btn_unint.set_tooltip_text(Some(
                        "Remove atalho .desktop, ícone e registro, mantendo o arquivo .AppImage intacto",
                    ));
                    {
                        let slug = app.slug.clone();
                        let tx_rm = tx.clone();
                        btn_unint.connect_clicked(move |_| {
                            let tx_bg = tx_rm.clone();
                            let slug_bg = slug.clone();
                            std::thread::spawn(move || {
                                let _ = tx_bg.send(WorkerEvent::Removed(
                                    appimage::uninstall_appimage(&slug_bg, false),
                                ));
                            });
                        });
                    }

                    let btn_del = Button::with_label("Apagar Tudo");
                    btn_del.add_css_class("scope-btn");
                    btn_del.add_css_class("danger-btn");
                    btn_del.set_tooltip_text(Some(
                        "Remove integração E apaga o arquivo .AppImage do disco (clique 2× para confirmar)",
                    ));
                    {
                        let armed = Rc::new(RefCell::new(false));
                        let slug = app.slug.clone();
                        let tx_rm = tx.clone();
                        btn_del.connect_clicked(move |b| {
                            if !*armed.borrow() {
                                *armed.borrow_mut() = true;
                                b.set_label("Confirmar?");
                                let b_c = b.clone();
                                let armed_c = Rc::clone(&armed);
                                glib::timeout_add_local_once(Duration::from_secs(4), move || {
                                    if *armed_c.borrow() {
                                        *armed_c.borrow_mut() = false;
                                        b_c.set_label("Apagar Tudo");
                                    }
                                });
                                return;
                            }
                            *armed.borrow_mut() = false;
                            let tx_bg = tx_rm.clone();
                            let slug_bg = slug.clone();
                            std::thread::spawn(move || {
                                let _ = tx_bg.send(WorkerEvent::Removed(
                                    appimage::uninstall_appimage(&slug_bg, true),
                                ));
                            });
                        });
                    }

                    r3.append(&btn_save);
                    r3.append(&r3_sp);
                    r3.append(&btn_unint);
                    r3.append(&btn_del);
                    drawer.append(&r3);

                    {
                        let dr = drawer.clone();
                        btn_cfg.connect_clicked(move |_| {
                            dr.set_visible(!dr.is_visible());
                        });
                    }

                    card.append(&drawer);
                    list_box.append(&card);
                }
            }

            // Section 2: Unintegrated AppImages discovered on disk
            if !loose.is_empty() {
                let sec2 = Label::new(Some(&format!(
                    "󰍉  Encontrados soltos no disco ({})",
                    loose.len()
                )));
                sec2.add_css_class("sysup-section-lbl");
                sec2.set_halign(Align::Start);
                sec2.set_margin_top(6);
                list_box.append(&sec2);

                for item in &loose {
                    let card = GtkBox::new(Orientation::Horizontal, 8);
                    card.add_css_class("sysup-card");

                    let info = GtkBox::new(Orientation::Vertical, 1);
                    info.set_hexpand(true);
                    let l_name = Label::new(Some(&item.file_name));
                    l_name.add_css_class("mode-title");
                    l_name.set_halign(Align::Start);
                    l_name.set_ellipsize(pango::EllipsizeMode::Middle);

                    let kind_tag = if item.is_type2 { "Type 2" } else { "ELF" };
                    let l_path = Label::new(Some(&format!(
                        "{} • {} • {}",
                        appimage::human_size(item.size_bytes),
                        kind_tag,
                        shorten_home(&item.path)
                    )));
                    l_path.add_css_class("appimage-meta");
                    l_path.set_halign(Align::Start);
                    l_path.set_ellipsize(pango::EllipsizeMode::Middle);
                    info.append(&l_name);
                    info.append(&l_path);

                    let btn_move = Button::with_label("Mover");
                    btn_move.add_css_class("action-secondary");
                    btn_move.set_tooltip_text(Some(
                        "Move para a pasta padrão gerenciada, extrai ícone e cria .desktop",
                    ));
                    {
                        let p = item.path.clone();
                        let fname = item.file_name.clone();
                        let tx_i = tx.clone();
                        let st_lbl = status_lbl.clone();
                        btn_move.connect_clicked(move |_| {
                            set_status_msg(
                                &st_lbl,
                                &format!("Integrando e movendo {fname}..."),
                                "sub",
                            );
                            let tx_bg = tx_i.clone();
                            let p_bg = p.clone();
                            std::thread::spawn(move || {
                                let res = appimage::integrate_appimage(
                                    &p_bg,
                                    IntegrateOptions {
                                        in_place: false,
                                        ..Default::default()
                                    },
                                );
                                let _ = tx_bg.send(WorkerEvent::Integrated(res));
                            });
                        });
                    }

                    let btn_inplace = Button::with_label("No Local");
                    btn_inplace.add_css_class("scope-btn");
                    btn_inplace.set_tooltip_text(Some(
                        "Integra no launcher sem mover o arquivo da pasta atual (ideal para /mnt/nvme-data)",
                    ));
                    {
                        let p = item.path.clone();
                        let fname = item.file_name.clone();
                        let tx_i = tx.clone();
                        let st_lbl = status_lbl.clone();
                        btn_inplace.connect_clicked(move |_| {
                            set_status_msg(
                                &st_lbl,
                                &format!("Integrando {fname} no local atual..."),
                                "sub",
                            );
                            let tx_bg = tx_i.clone();
                            let p_bg = p.clone();
                            std::thread::spawn(move || {
                                let res = appimage::integrate_appimage(
                                    &p_bg,
                                    IntegrateOptions {
                                        in_place: true,
                                        ..Default::default()
                                    },
                                );
                                let _ = tx_bg.send(WorkerEvent::Integrated(res));
                            });
                        });
                    }

                    card.append(&info);
                    card.append(&btn_move);
                    card.append(&btn_inplace);
                    list_box.append(&card);
                }
            }
        })
    };

    // Wire toolbar actions
    {
        let win = window.clone();
        let tx_add = tx.clone();
        let st_lbl = status_lbl.clone();
        btn_add.connect_clicked(move |_| {
            let filters = gio::ListStore::new::<FileFilter>();
            let f_ai = FileFilter::new();
            f_ai.set_name(Some("AppImage (*.AppImage)"));
            f_ai.add_pattern("*.AppImage");
            f_ai.add_pattern("*.appimage");
            filters.append(&f_ai);

            let f_all = FileFilter::new();
            f_all.set_name(Some("Todos os arquivos"));
            f_all.add_pattern("*");
            filters.append(&f_all);

            let dlg = FileDialog::builder()
                .title("Selecionar AppImage para integrar")
                .filters(&filters)
                .default_filter(&f_ai)
                .build();
            let tx_c = tx_add.clone();
            let st_c = st_lbl.clone();
            dlg.open(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        set_status_msg(
                            &st_c,
                            &format!(
                                "Integrando {}...",
                                path.file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("AppImage")
                            ),
                            "sub",
                        );
                        let tx_bg = tx_c.clone();
                        std::thread::spawn(move || {
                            let r = appimage::integrate_appimage(&path, IntegrateOptions::default());
                            let _ = tx_bg.send(WorkerEvent::Integrated(r));
                        });
                    }
                }
            });
        });
    }

    {
        let win = window.clone();
        let st_lbl = status_lbl.clone();
        let scan_fn = Rc::clone(&trigger_scan);
        btn_dir.connect_clicked(move |_| {
            let dlg = FileDialog::builder()
                .title("Escolher pasta padrão dos AppImages")
                .build();
            let st_c = st_lbl.clone();
            let scan_c = Rc::clone(&scan_fn);
            dlg.select_folder(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        match appimage::set_install_dir(&path) {
                            Ok(saved) => {
                                set_status_msg(
                                    &st_c,
                                    &format!("✓ Pasta padrão alterada para {}", shorten_home(&saved)),
                                    "ok",
                                );
                                scan_c();
                            }
                            Err(e) => set_status_msg(&st_c, &e, "err"),
                        }
                    }
                }
            });
        });
    }

    {
        let scan_fn = Rc::clone(&trigger_scan);
        let st_lbl = status_lbl.clone();
        btn_rescan.connect_clicked(move |_| {
            set_status_msg(&st_lbl, "Reescaneando disco...", "sub");
            scan_fn();
        });
    }

    {
        let st_rc = Rc::clone(&state);
        let tx_chk = tx.clone();
        let st_lbl = status_lbl.clone();
        btn_check.connect_clicked(move |_| {
            let apps: Vec<AppImageEntry> = {
                let mut st = st_rc.borrow_mut();
                if st.busy {
                    set_status_msg(&st_lbl, "Já existe uma checagem ou download em andamento.", "sub");
                    return;
                }
                let with_gh: Vec<AppImageEntry> = st
                    .reg
                    .apps
                    .iter()
                    .filter(|a| !a.github_repo.is_empty())
                    .cloned()
                    .collect();
                if with_gh.is_empty() {
                    set_status_msg(
                        &st_lbl,
                        "Configure um repositório GitHub em ⚙ de um AppImage para checar updates.",
                        "sub",
                    );
                    return;
                }
                st.busy = true;
                with_gh
            };
            set_status_msg(
                &st_lbl,
                &format!("Consultando GitHub Releases de {} app(s)...", apps.len()),
                "sub",
            );
            let tx_bg = tx_chk.clone();
            std::thread::spawn(move || {
                let mut updates = HashMap::new();
                let mut errors = Vec::new();
                let checked_count = apps.len();
                for app in apps {
                    match appimage::check_github_update(&app) {
                        Ok(u) => {
                            updates.insert(app.slug.clone(), u);
                        }
                        Err(e) => errors.push(format!("{}: {e}", app.name)),
                    }
                }
                let _ = tx_bg.send(WorkerEvent::CheckedAll {
                    updates,
                    errors,
                    checked_count,
                });
            });
        });
    }

    // Event pump on GTK main loop
    {
        let st_rc = Rc::clone(&state);
        let render = Rc::clone(&render_list);
        let scan_fn = Rc::clone(&trigger_scan);
        let st_lbl = status_lbl.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    WorkerEvent::Scanned { reg, loose } => {
                        let n_int = reg.apps.len();
                        let n_loose = loose.len();
                        {
                            let mut st = st_rc.borrow_mut();
                            st.reg = reg;
                            st.loose = loose;
                        }
                        render();
                        if st_lbl.text().starts_with("Carregando")
                            || st_lbl.text().starts_with("Reescaneando")
                        {
                            set_status_msg(
                                &st_lbl,
                                &format!("{n_int} integrado(s) • {n_loose} solto(s) no disco"),
                                "sub",
                            );
                        }
                    }
                    WorkerEvent::Integrated(Ok(entry)) => {
                        set_status_msg(
                            &st_lbl,
                            &format!(
                                "✓ {} integrado ao launcher ({})",
                                entry.name,
                                shorten_home(&entry.exec_path)
                            ),
                            "ok",
                        );
                        scan_fn();
                    }
                    WorkerEvent::Integrated(Err(e)) => {
                        set_status_msg(&st_lbl, &e, "err");
                    }
                    WorkerEvent::CheckedAll {
                        updates,
                        errors,
                        checked_count,
                    } => {
                        let avail = updates.values().filter(|u| u.update_available).count();
                        {
                            let mut st = st_rc.borrow_mut();
                            st.busy = false;
                            st.updates = updates;
                        }
                        render();
                        if avail > 0 {
                            set_status_msg(
                                &st_lbl,
                                &format!("✓ {avail} atualização(ões) disponível(is) em {checked_count} verificado(s)."),
                                "ok",
                            );
                        } else if !errors.is_empty() {
                            set_status_msg(&st_lbl, &errors[0], "err");
                        } else {
                            set_status_msg(
                                &st_lbl,
                                &format!("✓ Todos os {checked_count} AppImage(s) com GitHub estão atualizados."),
                                "ok",
                            );
                        }
                    }
                    WorkerEvent::Updated { slug, result } => {
                        st_rc.borrow_mut().busy = false;
                        match result {
                            Ok(entry) => {
                                st_rc.borrow_mut().updates.remove(&slug);
                                set_status_msg(
                                    &st_lbl,
                                    &format!("✓ {} atualizado para v{} (backup .prev salvo).", entry.name, entry.version),
                                    "ok",
                                );
                                scan_fn();
                            }
                            Err(e) => set_status_msg(&st_lbl, &e, "err"),
                        }
                    }
                    WorkerEvent::RolledBack(Ok(entry)) => {
                        set_status_msg(
                            &st_lbl,
                            &format!("✓ Rollback concluído: {} restaurado.", entry.name),
                            "ok",
                        );
                        scan_fn();
                    }
                    WorkerEvent::RolledBack(Err(e)) => {
                        set_status_msg(&st_lbl, &e, "err");
                    }
                    WorkerEvent::Removed(Ok(name)) => {
                        set_status_msg(&st_lbl, &format!("✓ {name} removido do Soberano."), "ok");
                        scan_fn();
                    }
                    WorkerEvent::Removed(Err(e)) => {
                        set_status_msg(&st_lbl, &e, "err");
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Trigger initial background scan immediately
    trigger_scan();

    (root, trigger_scan)
}
