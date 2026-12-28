//! Sub-janelas de produtividade avançada do soberano-files-rs:
//! renomeação em lote, uso de disco, busca avançada, comparação de pastas e
//! conexão a servidor remoto. Todas usam as primitivas modulares de `dialogs`
//! e apenas as classes CSS existentes no tema.

use crate::dialogs::{
    kv_row, kv_text_row, section_card, segmented_tabs, spacer, themed_icon, ModalShell,
};
use crate::fs_model::{human_size, FileEntry, FileKind};
use crate::power_tools::{
    analyze_dir_usage, apply_bulk_rename, build_remote_uri, compare_directories, mount_remote_uri,
    preview_bulk_rename, search_files_advanced, BulkRenameSpec, CaseMode, DiffRow, DiffStatus,
    DirUsageReport, RemoteProtocol, RenamePreviewRow, SearchFilter, SearchHit,
};

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, Label, Orientation, ProgressBar,
    ScrolledWindow, Window,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

// ============================================================================
// Helpers internos
// ============================================================================

fn left_label(text: &str, classes: &[&str]) -> Label {
    let lbl = Label::new(Some(text));
    for class in classes {
        lbl.add_css_class(*class);
    }
    lbl.set_halign(Align::Start);
    lbl.set_xalign(0.0);
    lbl
}

fn input_entry(placeholder: &str) -> Entry {
    let entry = Entry::new();
    entry.add_css_class("sf-input");
    entry.set_placeholder_text(Some(placeholder));
    entry
}

fn clear_list(list: &GtkBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

// ============================================================================
// 1. Renomeação em Lote
// ============================================================================

pub fn show_bulk_rename_dialog(
    parent: &impl IsA<Window>,
    paths: &[PathBuf],
    on_applied: impl Fn(Vec<(PathBuf, PathBuf)>) + 'static,
    on_toast: Rc<dyn Fn(&str)>,
) {
    let subtitle = format!("{} item(ns) selecionados", paths.len());
    let modal = ModalShell::new(
        parent,
        "Renomeação em Lote",
        Some(&subtitle),
        &themed_icon("document-edit-symbolic"),
        Some(("LOTE", false)),
        680,
        false,
    );

    let rules_card = section_card(Some("REGRAS"));

    let find_entry = input_entry("Localizar...");
    find_entry.set_hexpand(true);
    let replace_entry = input_entry("Substituir por...");
    replace_entry.set_hexpand(true);
    let chk_regex = CheckButton::with_label("Regex");
    let chk_case = CheckButton::with_label("Ignorar maiúsc.");
    let row1 = GtkBox::new(Orientation::Horizontal, 8);
    row1.append(&find_entry);
    row1.append(&replace_entry);
    row1.append(&chk_regex);
    row1.append(&chk_case);
    rules_card.append(&row1);

    let prefix_entry = input_entry("Prefixo...");
    prefix_entry.set_hexpand(true);
    let suffix_entry = input_entry("Sufixo...");
    suffix_entry.set_hexpand(true);
    let chk_preserve = CheckButton::with_label("Preservar extensão");
    chk_preserve.set_active(true);
    let row2 = GtkBox::new(Orientation::Horizontal, 8);
    row2.append(&prefix_entry);
    row2.append(&suffix_entry);
    row2.append(&chk_preserve);
    rules_card.append(&row2);

    let case_row = GtkBox::new(Orientation::Horizontal, 4);
    let case_mode = Rc::new(RefCell::new(CaseMode::Unchanged));
    let case_btns: Rc<RefCell<Vec<(CaseMode, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    for (idx, (mode, label)) in [
        (CaseMode::Unchanged, "Original"),
        (CaseMode::Lower, "minúscula"),
        (CaseMode::Upper, "MAIÚSCULA"),
        (CaseMode::Title, "Título"),
    ]
    .into_iter()
    .enumerate()
    {
        let btn = Button::with_label(label);
        btn.add_css_class("sf-tool-btn");
        if idx == 0 {
            btn.add_css_class("sf-active");
        }
        case_row.append(&btn);
        case_btns.borrow_mut().push((mode, btn));
    }

    let chk_counter = CheckButton::with_label("Contador {n}");
    let start_lbl = left_label("Início", &["sf-muted"]);
    let start_entry = input_entry("1");
    start_entry.set_text("1");
    start_entry.set_width_chars(4);
    start_entry.set_max_width_chars(5);
    start_entry.set_sensitive(false);
    let pad_lbl = left_label("Dígitos", &["sf-muted"]);
    let pad_entry = input_entry("3");
    pad_entry.set_text("3");
    pad_entry.set_width_chars(4);
    pad_entry.set_max_width_chars(5);
    pad_entry.set_sensitive(false);
    let row3 = GtkBox::new(Orientation::Horizontal, 8);
    row3.append(&case_row);
    row3.append(&chk_counter);
    row3.append(&start_lbl);
    row3.append(&start_entry);
    row3.append(&pad_lbl);
    row3.append(&pad_entry);
    rules_card.append(&row3);

    modal.body.append(&rules_card);

    let preview_card = section_card(Some("PRÉVIA AO VIVO (ANTES → DEPOIS)"));
    let preview_err_lbl = Label::new(None);
    preview_err_lbl.add_css_class("sf-warn-text");
    preview_err_lbl.add_css_class("sf-mono");
    preview_err_lbl.set_wrap(true);
    preview_err_lbl.set_halign(Align::Start);
    preview_err_lbl.set_xalign(0.0);
    let preview_err_row = kv_row("Erro", &preview_err_lbl);
    preview_err_row.set_visible(false);
    preview_card.append(&preview_err_row);

    let preview_list = GtkBox::new(Orientation::Vertical, 4);
    let preview_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(240)
        .child(&preview_list)
        .build();
    preview_card.append(&preview_scroll);
    modal.body.append(&preview_card);

    let count_lbl = Label::new(Some("0 alterado(s) • 0 conflito(s)"));
    count_lbl.add_css_class("sf-muted");
    count_lbl.add_css_class("sf-mono");
    count_lbl.set_halign(Align::Start);
    count_lbl.set_xalign(0.0);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let win_cancel = modal.window.clone();
    btn_cancel.connect_clicked(move |_| win_cancel.close());

    let btn_apply = Button::with_label("Aplicar Renomeação");
    btn_apply.add_css_class("sf-primary-btn");
    btn_apply.set_sensitive(false);

    modal.footer.append(&count_lbl);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_apply);

    let rows_store: Rc<RefCell<Vec<RenamePreviewRow>>> = Rc::new(RefCell::new(Vec::new()));

    let refresh: Rc<dyn Fn()> = {
        let find_entry = find_entry.clone();
        let replace_entry = replace_entry.clone();
        let prefix_entry = prefix_entry.clone();
        let suffix_entry = suffix_entry.clone();
        let start_entry = start_entry.clone();
        let pad_entry = pad_entry.clone();
        let chk_regex = chk_regex.clone();
        let chk_case = chk_case.clone();
        let chk_preserve = chk_preserve.clone();
        let chk_counter = chk_counter.clone();
        let case_mode = Rc::clone(&case_mode);
        let rows_store = Rc::clone(&rows_store);
        let preview_list = preview_list.clone();
        let err_row = preview_err_row.clone();
        let err_lbl = preview_err_lbl.clone();
        let count_lbl = count_lbl.clone();
        let btn_apply = btn_apply.clone();
        let sources = paths.to_vec();
        Rc::new(move || {
            clear_list(&preview_list);
            let counter_active = chk_counter.is_active();
            let counter_start = if counter_active {
                Some(start_entry.text().trim().parse::<u32>().unwrap_or(1))
            } else {
                None
            };
            let counter_pad = pad_entry.text().trim().parse::<u8>().unwrap_or(3).max(1);
            let spec = BulkRenameSpec {
                find: find_entry.text().to_string(),
                replace: replace_entry.text().to_string(),
                use_regex: chk_regex.is_active(),
                case_insensitive: chk_case.is_active(),
                prefix: prefix_entry.text().to_string(),
                suffix: suffix_entry.text().to_string(),
                case_mode: *case_mode.borrow(),
                counter_start,
                counter_pad,
                preserve_ext: chk_preserve.is_active(),
            };
            match preview_bulk_rename(&sources, &spec) {
                Ok(rows) => {
                    err_row.set_visible(false);
                    let changed = rows.iter().filter(|r| r.changed).count();
                    let conflicts = rows.iter().filter(|r| r.error.is_some()).count();
                    for row in &rows {
                        let container = GtkBox::new(Orientation::Vertical, 2);
                        let line = GtkBox::new(Orientation::Horizontal, 8);
                        let old = left_label(&row.old_name, &["sf-mono", "sf-muted"]);
                        old.set_hexpand(true);
                        old.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                        old.set_tooltip_text(Some(&row.old_name));
                        let arrow = Label::new(Some("→"));
                        arrow.add_css_class("sf-muted");
                        let new_classes: &[&str] = if row.changed {
                            &["sf-mono", "sf-dir-name"]
                        } else {
                            &["sf-mono", "sf-muted"]
                        };
                        let new = left_label(&row.new_name, new_classes);
                        new.set_hexpand(true);
                        new.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                        new.set_tooltip_text(Some(&row.new_name));
                        line.append(&old);
                        line.append(&arrow);
                        line.append(&new);
                        container.append(&line);
                        if let Some(err) = &row.error {
                            let el = left_label(&format!("⚠ {err}"), &["sf-warn-text"]);
                            el.set_wrap(true);
                            container.append(&el);
                        }
                        preview_list.append(&container);
                    }
                    count_lbl.set_text(&format!(
                        "{changed} alterado(s) • {conflicts} conflito(s)"
                    ));
                    btn_apply.set_sensitive(conflicts == 0 && changed > 0);
                    *rows_store.borrow_mut() = rows;
                }
                Err(e) => {
                    err_lbl.set_text(&e);
                    err_row.set_visible(true);
                    count_lbl.set_text("0 alterado(s) • 1 conflito(s)");
                    btn_apply.set_sensitive(false);
                    rows_store.borrow_mut().clear();
                }
            }
        })
    };

    for entry in [
        &find_entry,
        &replace_entry,
        &prefix_entry,
        &suffix_entry,
        &start_entry,
        &pad_entry,
    ] {
        let refresh = Rc::clone(&refresh);
        entry.connect_changed(move |_| refresh());
    }
    for chk in [&chk_regex, &chk_case, &chk_preserve] {
        let refresh = Rc::clone(&refresh);
        chk.connect_toggled(move |_| refresh());
    }
    {
        let refresh = Rc::clone(&refresh);
        let start_entry = start_entry.clone();
        let pad_entry = pad_entry.clone();
        chk_counter.connect_toggled(move |chk| {
            let active = chk.is_active();
            start_entry.set_sensitive(active);
            pad_entry.set_sensitive(active);
            refresh();
        });
    }

    let case_list: Vec<(CaseMode, Button)> = case_btns
        .borrow()
        .iter()
        .map(|(mode, btn)| (*mode, btn.clone()))
        .collect();
    for (mode, btn) in case_list {
        let case_mode = Rc::clone(&case_mode);
        let all_btns = Rc::clone(&case_btns);
        let refresh = Rc::clone(&refresh);
        btn.connect_clicked(move |_| {
            *case_mode.borrow_mut() = mode;
            for (m, b) in all_btns.borrow().iter() {
                if *m == mode {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
            refresh();
        });
    }

    {
        let on_applied: Rc<dyn Fn(Vec<(PathBuf, PathBuf)>)> = Rc::new(on_applied);
        let rows_store = Rc::clone(&rows_store);
        let on_toast = Rc::clone(&on_toast);
        let win = modal.window.clone();
        btn_apply.connect_clicked(move |_| {
            let rows = rows_store.borrow().clone();
            if rows.is_empty() || rows.iter().any(|r| r.error.is_some()) {
                return;
            }
            match apply_bulk_rename(&rows) {
                Ok(pairs) => {
                    if pairs.is_empty() {
                        return;
                    }
                    win.close();
                    on_applied(pairs);
                }
                Err(e) => on_toast(&e),
            }
        });
    }

    refresh();
    modal.window.present();
    find_entry.grab_focus();
}

// ============================================================================
// 2. Analisador de Espaço em Disco
// ============================================================================

fn populate_usage_children(
    list: &GtkBox,
    report: &DirUsageReport,
    loader: &Option<Rc<dyn Fn(PathBuf)>>,
) {
    clear_list(list);
    if report.children.is_empty() {
        list.append(&left_label("Pasta vazia.", &["sf-muted"]));
        return;
    }
    for node in &report.children {
        let btn = Button::new();
        btn.add_css_class("sf-app-row");
        let row = GtkBox::new(Orientation::Vertical, 4);
        let top = GtkBox::new(Orientation::Horizontal, 8);
        let name = left_label(&node.name, &["sf-dir-name"]);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        name.set_tooltip_text(Some(&node.path.display().to_string()));
        let size_lbl = left_label(&human_size(node.bytes), &["sf-mono"]);
        let pct = (node.fraction * 100.0).round() as u32;
        let pct_lbl = left_label(&format!("{pct}%"), &["sf-mono", "sf-muted"]);
        let item_count = if node.is_dir {
            node.files + node.dirs
        } else {
            1
        };
        let count_lbl = left_label(&format!("{item_count} item(ns)"), &["sf-muted"]);
        top.append(&name);
        top.append(&size_lbl);
        top.append(&pct_lbl);
        top.append(&count_lbl);
        row.append(&top);
        let bar = ProgressBar::new();
        bar.add_css_class("sf-drive-bar");
        bar.set_fraction(node.fraction.clamp(0.0, 1.0));
        row.append(&bar);
        btn.set_child(Some(&row));
        if node.is_dir {
            if let Some(loader) = loader {
                let loader = Rc::clone(loader);
                let path = node.path.clone();
                btn.connect_clicked(move |_| loader(path.clone()));
            }
        }
        list.append(&btn);
    }
}

fn populate_usage_top_files(
    list: &GtkBox,
    report: &DirUsageReport,
    on_open_dir: &Rc<dyn Fn(PathBuf)>,
    window: &Window,
) {
    clear_list(list);
    if report.top_files.is_empty() {
        list.append(&left_label("Nenhum arquivo encontrado.", &["sf-muted"]));
        return;
    }
    for (path, bytes) in &report.top_files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let rel_parent = path
            .parent()
            .and_then(|p| p.strip_prefix(&report.root).ok())
            .map(|p| {
                if p.as_os_str().is_empty() {
                    ".".to_string()
                } else {
                    p.display().to_string()
                }
            })
            .unwrap_or_else(|| {
                path.parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            });
        let btn = Button::new();
        btn.add_css_class("sf-app-row");
        let row = GtkBox::new(Orientation::Horizontal, 10);
        let col = GtkBox::new(Orientation::Vertical, 1);
        col.set_hexpand(true);
        let nl = left_label(&name, &["sf-dir-name"]);
        nl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        nl.set_tooltip_text(Some(&path.display().to_string()));
        let pl = left_label(&rel_parent, &["sf-muted", "sf-mono"]);
        pl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        col.append(&nl);
        col.append(&pl);
        let size_lbl = left_label(&human_size(*bytes), &["sf-mono"]);
        size_lbl.set_valign(Align::Center);
        row.append(&col);
        row.append(&size_lbl);
        btn.set_child(Some(&row));
        let parent_dir = path.parent().map(|p| p.to_path_buf());
        let open_cb = Rc::clone(on_open_dir);
        let win = window.clone();
        btn.connect_clicked(move |_| {
            if let Some(parent) = &parent_dir {
                win.close();
                open_cb(parent.clone());
            }
        });
        list.append(&btn);
    }
}

pub fn show_disk_usage_dialog(
    parent: &impl IsA<Window>,
    initial_root: &Path,
    on_open_dir: impl Fn(PathBuf) + 'static,
) {
    let initial_display = initial_root.display().to_string();
    let modal = ModalShell::new(
        parent,
        "Analisador de Espaço em Disco",
        Some(&initial_display),
        &themed_icon("drive-harddisk"),
        Some(("DISCO", false)),
        640,
        false,
    );

    let on_open_dir: Rc<dyn Fn(PathBuf)> = Rc::new(on_open_dir);
    let current_dir: Rc<RefCell<PathBuf>> = Rc::new(RefCell::new(initial_root.to_path_buf()));

    let controls = GtkBox::new(Orientation::Horizontal, 8);
    let btn_up = Button::with_label("↑ Pasta acima");
    btn_up.add_css_class("sf-tool-btn");
    let btn_open_panel = Button::with_label("Abrir no Painel");
    btn_open_panel.add_css_class("sf-tool-btn");
    controls.append(&btn_up);
    controls.append(&btn_open_panel);
    modal.body.append(&controls);

    let (path_row, path_lbl) = kv_text_row("Pasta atual", &initial_display, true);
    modal.body.append(&path_row);

    let children_list = GtkBox::new(Orientation::Vertical, 4);
    let children_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(320)
        .child(&children_list)
        .build();
    let children_tab = GtkBox::new(Orientation::Vertical, 0);
    children_tab.append(&children_scroll);

    let top_files_list = GtkBox::new(Orientation::Vertical, 4);
    let top_files_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(320)
        .child(&top_files_list)
        .build();
    let top_files_tab = GtkBox::new(Orientation::Vertical, 0);
    top_files_tab.append(&top_files_scroll);

    let (seg_bar, stack) = segmented_tabs(&[
        ("children", "Pastas & Itens", children_tab.upcast_ref()),
        ("topfiles", "Maiores Arquivos", top_files_tab.upcast_ref()),
    ]);
    modal.body.append(&seg_bar);
    modal.body.append(&stack);

    let summary_lbl = Label::new(Some("Analisando..."));
    summary_lbl.add_css_class("sf-muted");
    summary_lbl.add_css_class("sf-mono");
    summary_lbl.set_halign(Align::Start);
    summary_lbl.set_xalign(0.0);
    summary_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    summary_lbl.set_max_width_chars(56);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-primary-btn");
    let w_close = modal.window.clone();
    btn_close.connect_clicked(move |_| w_close.close());

    modal.footer.append(&summary_lbl);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_close);

    let current_cancel: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let generation = Rc::new(Cell::new(0u64));
    let load_slot: Rc<RefCell<Option<Rc<dyn Fn(PathBuf)>>>> = Rc::new(RefCell::new(None));

    let load_dir: Rc<dyn Fn(PathBuf)> = {
        let current_dir = Rc::clone(&current_dir);
        let current_cancel = Rc::clone(&current_cancel);
        let generation = Rc::clone(&generation);
        let load_slot = Rc::clone(&load_slot);
        let path_lbl = path_lbl.clone();
        let summary_lbl = summary_lbl.clone();
        let children_list = children_list.clone();
        let top_files_list = top_files_list.clone();
        let btn_up = btn_up.clone();
        let win = modal.window.clone();
        let on_open_dir = Rc::clone(&on_open_dir);
        Rc::new(move |dir: PathBuf| {
            if let Some(prev) = current_cancel.borrow_mut().take() {
                prev.store(true, Ordering::Relaxed);
            }
            let gen = generation.get().wrapping_add(1);
            generation.set(gen);
            *current_dir.borrow_mut() = dir.clone();
            let dir_str = dir.display().to_string();
            path_lbl.set_text(&dir_str);
            path_lbl.set_tooltip_text(Some(&dir_str));
            btn_up.set_sensitive(dir.parent().is_some());
            summary_lbl.set_text("Analisando...");
            summary_lbl.set_tooltip_text(None);
            clear_list(&children_list);
            clear_list(&top_files_list);
            children_list.append(&left_label("Analisando pasta...", &["sf-muted"]));
            top_files_list.append(&left_label("Analisando arquivos...", &["sf-muted"]));

            let cancel = Arc::new(AtomicBool::new(false));
            *current_cancel.borrow_mut() = Some(Arc::clone(&cancel));
            let (tx, rx) = mpsc::channel::<(u64, Result<DirUsageReport, String>)>();
            let dir_bg = dir.clone();
            std::thread::spawn(move || {
                let res = analyze_dir_usage(&dir_bg, &cancel);
                let _ = tx.send((gen, res));
            });

            let cl = children_list.clone();
            let tl = top_files_list.clone();
            let sl = summary_lbl.clone();
            let win_ref = win.clone();
            let open_cb = Rc::clone(&on_open_dir);
            let cur_cancel = Rc::clone(&current_cancel);
            let gen_ref = Rc::clone(&generation);
            let slot = Rc::clone(&load_slot);
            glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
                Ok((res_gen, res)) => {
                    if res_gen != gen_ref.get() {
                        return glib::ControlFlow::Break;
                    }
                    match res {
                        Ok(report) => {
                            let loader = slot.borrow().as_ref().cloned();
                            populate_usage_children(&cl, &report, &loader);
                            populate_usage_top_files(&tl, &report, &open_cb, &win_ref);
                            let text = format!(
                                "Total: {} • {} arquivos • {} pastas",
                                human_size(report.total_bytes),
                                report.total_files,
                                report.total_dirs
                            );
                            sl.set_text(&text);
                            sl.set_tooltip_text(Some(&text));
                        }
                        Err(e) => {
                            clear_list(&cl);
                            clear_list(&tl);
                            let err = left_label(&format!("⚠ {e}"), &["sf-warn-text"]);
                            err.set_wrap(true);
                            cl.append(&err);
                            tl.append(&left_label(
                                "Não foi possível analisar a pasta.",
                                &["sf-muted"],
                            ));
                            sl.set_text(&format!("Erro: {e}"));
                            sl.set_tooltip_text(Some(&e));
                        }
                    }
                    cur_cancel.borrow_mut().take();
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        })
    };
    *load_slot.borrow_mut() = Some(Rc::clone(&load_dir));

    {
        let current_dir = Rc::clone(&current_dir);
        let load_dir = Rc::clone(&load_dir);
        btn_up.connect_clicked(move |_| {
            let parent = current_dir
                .borrow()
                .parent()
                .map(|p| p.to_path_buf());
            if let Some(parent) = parent {
                load_dir(parent);
            }
        });
    }
    {
        let current_dir = Rc::clone(&current_dir);
        let on_open_dir = Rc::clone(&on_open_dir);
        let win = modal.window.clone();
        btn_open_panel.connect_clicked(move |_| {
            let dir = current_dir.borrow().clone();
            win.close();
            on_open_dir(dir);
        });
    }
    {
        let cur_cancel = Rc::clone(&current_cancel);
        modal.window.connect_close_request(move |_| {
            if let Some(c) = cur_cancel.borrow_mut().take() {
                c.store(true, Ordering::Relaxed);
            }
            glib::Propagation::Proceed
        });
    }

    load_dir(initial_root.to_path_buf());
    modal.window.present();
}

// ============================================================================
// 3. Busca Avançada & Conteúdo
// ============================================================================

pub fn show_advanced_search_dialog(
    parent: &impl IsA<Window>,
    root_dir: &Path,
    show_hidden: bool,
    on_jump: impl Fn(PathBuf) + 'static,
) {
    let root_display = root_dir.display().to_string();
    let modal = ModalShell::new(
        parent,
        "Busca Avançada & Conteúdo",
        Some(&root_display),
        &themed_icon("system-search-symbolic"),
        Some(("BUSCA", false)),
        660,
        false,
    );
    let on_jump: Rc<dyn Fn(PathBuf)> = Rc::new(on_jump);

    let filters_card = section_card(Some("FILTROS"));
    let name_entry = input_entry("Nome do arquivo...");
    name_entry.set_hexpand(true);
    let content_entry = input_entry("Texto dentro do arquivo (conteúdo)...");
    content_entry.set_hexpand(true);
    let row1 = GtkBox::new(Orientation::Horizontal, 8);
    row1.append(&name_entry);
    row1.append(&content_entry);
    filters_card.append(&row1);

    let min_entry = input_entry("Tam. mín. (MB)");
    min_entry.set_hexpand(true);
    let max_entry = input_entry("Tam. máx. (MB)");
    max_entry.set_hexpand(true);
    let days_entry = input_entry("Últimos N dias");
    days_entry.set_tooltip_text(Some("Modificado nos últimos N dias"));
    days_entry.set_hexpand(true);
    let chk_case = CheckButton::with_label("Ignorar maiúsc.");
    chk_case.set_active(true);
    let row2 = GtkBox::new(Orientation::Horizontal, 8);
    row2.append(&min_entry);
    row2.append(&max_entry);
    row2.append(&days_entry);
    row2.append(&chk_case);
    filters_card.append(&row2);

    let kind_sel: Rc<RefCell<Option<FileKind>>> = Rc::new(RefCell::new(None));
    let kind_btns: Rc<RefCell<Vec<(Option<FileKind>, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let type_row = GtkBox::new(Orientation::Horizontal, 4);
    for (idx, (kind, label)) in [
        (None, "Todos"),
        (Some(FileKind::Directory), "Pastas"),
        (Some(FileKind::Code), "Código"),
        (Some(FileKind::Document), "Documentos"),
        (Some(FileKind::Image), "Imagens"),
        (Some(FileKind::Video), "Vídeos"),
        (Some(FileKind::Archive), "Compactados"),
        (Some(FileKind::Executable), "Executáveis"),
    ]
    .into_iter()
    .enumerate()
    {
        let btn = Button::with_label(label);
        btn.add_css_class("sf-tool-btn");
        if idx == 0 {
            btn.add_css_class("sf-active");
        }
        type_row.append(&btn);
        kind_btns.borrow_mut().push((kind, btn));
    }
    filters_card.append(&type_row);
    modal.body.append(&filters_card);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let btn_search = Button::with_label("Buscar");
    btn_search.add_css_class("sf-primary-btn");
    let btn_stop = Button::with_label("Parar");
    btn_stop.add_css_class("sf-danger-btn");
    btn_stop.set_sensitive(false);
    actions.append(&btn_search);
    actions.append(&btn_stop);
    modal.body.append(&actions);

    let results_card = section_card(Some("RESULTADOS"));
    let result_count_lbl = left_label("0 resultado(s)", &["sf-muted", "sf-mono"]);
    results_card.append(&kv_row("Resultados", &result_count_lbl));
    let results_list = GtkBox::new(Orientation::Vertical, 4);
    let results_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(260)
        .child(&results_list)
        .build();
    results_card.append(&results_scroll);
    modal.body.append(&results_card);
    let placeholder = left_label("Defina os filtros e clique em Buscar.", &["sf-muted"]);
    placeholder.set_wrap(true);
    results_list.append(&placeholder);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-tool-btn");
    let w_close = modal.window.clone();
    btn_close.connect_clicked(move |_| w_close.close());
    modal.footer.append(&spacer());
    modal.footer.append(&btn_close);

    let kind_list: Vec<(Option<FileKind>, Button)> = kind_btns
        .borrow()
        .iter()
        .map(|(kind, btn)| (*kind, btn.clone()))
        .collect();
    for (kind, btn) in kind_list {
        let kind_sel = Rc::clone(&kind_sel);
        let all_btns = Rc::clone(&kind_btns);
        btn.connect_clicked(move |_| {
            *kind_sel.borrow_mut() = kind;
            for (k, b) in all_btns.borrow().iter() {
                if *k == kind {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
        });
    }

    let active_cancel: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    {
        let active = Rc::clone(&active_cancel);
        modal.window.connect_close_request(move |_| {
            if let Some(c) = active.borrow_mut().take() {
                c.store(true, Ordering::Relaxed);
            }
            glib::Propagation::Proceed
        });
    }
    {
        let active = Rc::clone(&active_cancel);
        btn_stop.connect_clicked(move |_| {
            if let Some(c) = active.borrow().as_ref() {
                c.store(true, Ordering::Relaxed);
            }
        });
    }

    let root_bg = root_dir.to_path_buf();
    {
        let active_cancel = Rc::clone(&active_cancel);
        let name_entry = name_entry.clone();
        let content_entry = content_entry.clone();
        let min_entry = min_entry.clone();
        let max_entry = max_entry.clone();
        let days_entry = days_entry.clone();
        let chk_case = chk_case.clone();
        let kind_sel = Rc::clone(&kind_sel);
        let results_list = results_list.clone();
        let result_count_lbl = result_count_lbl.clone();
        let btn_search = btn_search.clone();
        let btn_stop = btn_stop.clone();
        let win = modal.window.clone();
        let on_jump = Rc::clone(&on_jump);
        let root_bg = root_bg.clone();
        btn_search.connect_clicked(move |btn| {
            if active_cancel.borrow().is_some() {
                return;
            }
            let parse_mb = |raw: &str| -> Option<u64> {
                let cleaned = raw.trim().replace(',', ".");
                if cleaned.is_empty() {
                    return None;
                }
                cleaned
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|mb| (mb * 1024.0 * 1024.0) as u64)
            };
            let filter = SearchFilter {
                name_query: name_entry.text().to_string(),
                content_query: content_entry.text().to_string(),
                min_size_bytes: parse_mb(&min_entry.text()),
                max_size_bytes: parse_mb(&max_entry.text()),
                modified_within_days: days_entry.text().trim().parse::<u32>().ok(),
                kind: *kind_sel.borrow(),
                case_insensitive: chk_case.is_active(),
            };
            btn.set_sensitive(false);
            btn_stop.set_sensitive(true);
            clear_list(&results_list);
            results_list.append(&left_label("Buscando...", &["sf-muted"]));
            result_count_lbl.set_text("Buscando...");

            let cancel = Arc::new(AtomicBool::new(false));
            *active_cancel.borrow_mut() = Some(Arc::clone(&cancel));
            let (tx, rx) = mpsc::channel::<Vec<SearchHit>>();
            let root_thread = root_bg.clone();
            std::thread::spawn(move || {
                let hits =
                    search_files_advanced(&root_thread, &filter, show_hidden, 500, &cancel);
                let _ = tx.send(hits);
            });

            let cl = results_list.clone();
            let cnt = result_count_lbl.clone();
            let search_btn = btn.clone();
            let stop_btn = btn_stop.clone();
            let active = Rc::clone(&active_cancel);
            let root_rel = root_bg.clone();
            let jump = Rc::clone(&on_jump);
            let win_ref = win.clone();
            glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
                Ok(hits) => {
                    active.borrow_mut().take();
                    search_btn.set_sensitive(true);
                    stop_btn.set_sensitive(false);
                    clear_list(&cl);
                    cnt.set_text(&format!("{} resultado(s)", hits.len()));
                    if hits.is_empty() {
                        let empty =
                            left_label("Nenhum arquivo encontrado com esses filtros.", &["sf-muted"]);
                        empty.set_wrap(true);
                        cl.append(&empty);
                    } else {
                        for hit in hits {
                            let btn_hit = Button::new();
                            btn_hit.add_css_class("sf-app-row");
                            let col = GtkBox::new(Orientation::Vertical, 2);
                            let line1 = GtkBox::new(Orientation::Horizontal, 8);
                            let nm = left_label(&hit.entry.name, &["sf-dir-name"]);
                            nm.set_hexpand(true);
                            nm.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                            nm.set_tooltip_text(Some(&hit.entry.path.display().to_string()));
                            let size = if hit.entry.is_dir {
                                "Pasta".to_string()
                            } else {
                                human_size(hit.entry.size)
                            };
                            let sz_lbl = left_label(&size, &["sf-muted", "sf-mono"]);
                            line1.append(&nm);
                            line1.append(&sz_lbl);
                            col.append(&line1);
                            let rel = hit
                                .entry
                                .path
                                .strip_prefix(&root_rel)
                                .unwrap_or(&hit.entry.path);
                            let rel_str = rel.display().to_string();
                            let rel_lbl = left_label(&rel_str, &["sf-muted", "sf-mono"]);
                            rel_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                            rel_lbl
                                .set_tooltip_text(Some(&hit.entry.path.display().to_string()));
                            col.append(&rel_lbl);
                            if let Some(snippet) = &hit.snippet {
                                let line_no = hit.line_number.unwrap_or(1);
                                let snip =
                                    left_label(&format!("L{line_no}: {snippet}"), &["sf-mono"]);
                                snip.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                                snip.set_tooltip_text(Some(snippet));
                                col.append(&snip);
                            }
                            btn_hit.set_child(Some(&col));
                            let path_hit = hit.entry.path.clone();
                            let jump_cb = Rc::clone(&jump);
                            let win_hit = win_ref.clone();
                            btn_hit.connect_clicked(move |_| {
                                win_hit.close();
                                jump_cb(path_hit.clone());
                            });
                            cl.append(&btn_hit);
                        }
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    active.borrow_mut().take();
                    search_btn.set_sensitive(true);
                    stop_btn.set_sensitive(false);
                    glib::ControlFlow::Break
                }
            });
        });
    }

    modal.window.present();
    name_entry.grab_focus();
}

// ============================================================================
// 4. Comparar Pastas (Painel A ↔ B)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompareFilter {
    Differences,
    OnlyLeft,
    OnlyRight,
    Newer,
    All,
}

fn compare_filter_matches(filter: CompareFilter, status: DiffStatus) -> bool {
    match filter {
        CompareFilter::Differences => status != DiffStatus::Identical,
        CompareFilter::OnlyLeft => status == DiffStatus::OnlyLeft,
        CompareFilter::OnlyRight => status == DiffStatus::OnlyRight,
        CompareFilter::Newer => matches!(status, DiffStatus::NewerLeft | DiffStatus::NewerRight),
        CompareFilter::All => true,
    }
}

fn diff_side_size(entry: &Option<FileEntry>) -> String {
    match entry {
        Some(e) if e.is_dir => "Pasta".to_string(),
        Some(e) => human_size(e.size),
        None => "—".to_string(),
    }
}

pub fn show_folder_compare_dialog(
    parent: &impl IsA<Window>,
    left_dir: &Path,
    right_dir: &Path,
    show_hidden: bool,
    on_sync: impl Fn(Vec<PathBuf>, PathBuf) + 'static,
    on_toast: Rc<dyn Fn(&str)>,
) {
    let subtitle = format!("{}  ↔  {}", left_dir.display(), right_dir.display());
    let modal = ModalShell::new(
        parent,
        "Comparar Pastas (Painel A ↔ B)",
        Some(&subtitle),
        &themed_icon("view-dual-symbolic"),
        Some(("DIFF", false)),
        700,
        false,
    );

    let on_sync: Rc<dyn Fn(Vec<PathBuf>, PathBuf)> = Rc::new(on_sync);
    let mut load_failed = false;
    let rows: Rc<Vec<DiffRow>> =
        match compare_directories(left_dir, right_dir, show_hidden) {
            Ok(list) => Rc::new(list),
            Err(e) => {
                load_failed = true;
                on_toast(&e);
                let err_card = GtkBox::new(Orientation::Vertical, 4);
                err_card.add_css_class("sf-danger-card");
                let err_lbl =
                    left_label(&format!("Falha ao comparar pastas: {e}"), &["sf-warn-text"]);
                err_lbl.set_wrap(true);
                err_card.append(&err_lbl);
                modal.body.append(&err_card);
                Rc::new(Vec::new())
            }
        };

    let filter_state = Rc::new(RefCell::new(CompareFilter::Differences));
    let filter_btns: Rc<RefCell<Vec<(CompareFilter, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let filter_bar = GtkBox::new(Orientation::Horizontal, 4);
    for (idx, (filter, label)) in [
        (CompareFilter::Differences, "Diferenças"),
        (CompareFilter::OnlyLeft, "Só em A"),
        (CompareFilter::OnlyRight, "Só em B"),
        (CompareFilter::Newer, "Mais Novos"),
        (CompareFilter::All, "Todos"),
    ]
    .into_iter()
    .enumerate()
    {
        let btn = Button::with_label(label);
        btn.add_css_class("sf-tool-btn");
        if idx == 0 {
            btn.add_css_class("sf-active");
        }
        filter_bar.append(&btn);
        filter_btns.borrow_mut().push((filter, btn));
    }
    modal.body.append(&filter_bar);

    let summary_lbl = left_label("", &["sf-muted", "sf-mono"]);
    modal.body.append(&kv_row("Resumo", &summary_lbl));

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(300)
        .child(&list_box)
        .build();
    modal.body.append(&scroll);

    let btn_sync_ab = Button::with_label("Copiar difs A → B");
    btn_sync_ab.add_css_class("sf-tool-btn");
    btn_sync_ab.set_sensitive(!load_failed);
    let btn_sync_ba = Button::with_label("Copiar difs B → A");
    btn_sync_ba.add_css_class("sf-tool-btn");
    btn_sync_ba.set_sensitive(!load_failed);
    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-primary-btn");
    let w_close = modal.window.clone();
    btn_close.connect_clicked(move |_| w_close.close());

    modal.footer.append(&btn_sync_ab);
    modal.footer.append(&btn_sync_ba);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_close);

    let refresh: Rc<dyn Fn()> = {
        let rows = Rc::clone(&rows);
        let filter_state = Rc::clone(&filter_state);
        let list_box = list_box.clone();
        let summary_lbl = summary_lbl.clone();
        Rc::new(move || {
            clear_list(&list_box);
            let filter = *filter_state.borrow();
            let differences = rows
                .iter()
                .filter(|r| r.status != DiffStatus::Identical)
                .count();
            let identical = rows
                .iter()
                .filter(|r| r.status == DiffStatus::Identical)
                .count();
            let visible: Vec<&DiffRow> = rows
                .iter()
                .filter(|r| compare_filter_matches(filter, r.status))
                .collect();
            summary_lbl.set_text(&format!(
                "{} diferença(s) • {} igual(is) • {} exibido(s)",
                differences,
                identical,
                visible.len()
            ));
            if visible.is_empty() {
                list_box.append(&left_label("Nenhum item neste filtro.", &["sf-muted"]));
                return;
            }
            for row in visible {
                let card = GtkBox::new(Orientation::Vertical, 3);
                card.add_css_class("sf-info-card");
                let line1 = GtkBox::new(Orientation::Horizontal, 8);
                let name = left_label(&row.name, &["sf-dir-name"]);
                name.set_hexpand(true);
                name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                name.set_tooltip_text(Some(&row.name));
                let (status_txt, danger) = match row.status {
                    DiffStatus::OnlyLeft => ("SÓ EM A", true),
                    DiffStatus::OnlyRight => ("SÓ EM B", true),
                    DiffStatus::NewerLeft => ("A MAIS NOVO", true),
                    DiffStatus::NewerRight => ("B MAIS NOVO", true),
                    DiffStatus::DifferentSize => ("TAMANHO DIF.", true),
                    DiffStatus::Identical => ("IGUAL", false),
                };
                let pill_class = if danger {
                    "sf-danger-pill"
                } else {
                    "sf-pill"
                };
                let pill = left_label(status_txt, &[pill_class]);
                line1.append(&name);
                line1.append(&pill);
                card.append(&line1);
                let sizes = left_label(
                    &format!(
                        "A: {}   •   B: {}",
                        diff_side_size(&row.left),
                        diff_side_size(&row.right)
                    ),
                    &["sf-muted", "sf-mono"],
                );
                card.append(&sizes);
                list_box.append(&card);
            }
        })
    };

    let filter_list: Vec<(CompareFilter, Button)> = filter_btns
        .borrow()
        .iter()
        .map(|(filter, btn)| (*filter, btn.clone()))
        .collect();
    for (filter, btn) in filter_list {
        let state = Rc::clone(&filter_state);
        let all_btns = Rc::clone(&filter_btns);
        let refresh = Rc::clone(&refresh);
        btn.connect_clicked(move |_| {
            *state.borrow_mut() = filter;
            for (f, b) in all_btns.borrow().iter() {
                if *f == filter {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
            refresh();
        });
    }

    let left_owned = left_dir.to_path_buf();
    let right_owned = right_dir.to_path_buf();
    {
        let rows = Rc::clone(&rows);
        let on_sync = Rc::clone(&on_sync);
        let on_toast = Rc::clone(&on_toast);
        let left = left_owned.clone();
        let right = right_owned.clone();
        btn_sync_ab.connect_clicked(move |_| {
            let sources: Vec<PathBuf> = rows
                .iter()
                .filter(|r| matches!(r.status, DiffStatus::OnlyLeft | DiffStatus::NewerLeft))
                .map(|r| {
                    r.left
                        .as_ref()
                        .map(|e| e.path.clone())
                        .unwrap_or_else(|| left.join(&r.name))
                })
                .collect();
            if sources.is_empty() {
                on_toast("Nenhuma diferença para copiar de A para B.");
            } else {
                on_sync(sources, right.clone());
            }
        });
    }
    {
        let rows = Rc::clone(&rows);
        let on_sync = Rc::clone(&on_sync);
        let on_toast = Rc::clone(&on_toast);
        let left = left_owned.clone();
        let right = right_owned.clone();
        btn_sync_ba.connect_clicked(move |_| {
            let sources: Vec<PathBuf> = rows
                .iter()
                .filter(|r| matches!(r.status, DiffStatus::OnlyRight | DiffStatus::NewerRight))
                .map(|r| {
                    r.right
                        .as_ref()
                        .map(|e| e.path.clone())
                        .unwrap_or_else(|| right.join(&r.name))
                })
                .collect();
            if sources.is_empty() {
                on_toast("Nenhuma diferença para copiar de B para A.");
            } else {
                on_sync(sources, left.clone());
            }
        });
    }

    refresh();
    modal.window.present();
}

// ============================================================================
// 5. Conectar ao Servidor Remoto (GVFS / GIO)
// ============================================================================

pub fn show_connect_server_dialog(
    parent: &impl IsA<Window>,
    on_connected: impl Fn(String) + 'static,
    on_toast: Rc<dyn Fn(&str)>,
) {
    let modal = ModalShell::new(
        parent,
        "Conectar ao Servidor",
        Some("Montagem remota nativa via GVFS / GIO"),
        &themed_icon("folder-remote"),
        Some(("REDE", false)),
        500,
        false,
    );
    let on_connected: Rc<dyn Fn(String)> = Rc::new(on_connected);

    let proto_card = section_card(Some("PROTOCOLO"));
    let proto_state = Rc::new(RefCell::new(RemoteProtocol::Sftp));
    let proto_btns: Rc<RefCell<Vec<(RemoteProtocol, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let proto_row = GtkBox::new(Orientation::Horizontal, 4);
    proto_row.set_homogeneous(true);
    for (idx, (proto, label)) in [
        (RemoteProtocol::Sftp, "SFTP"),
        (RemoteProtocol::Smb, "SMB"),
        (RemoteProtocol::WebDav, "WebDAV"),
        (RemoteProtocol::WebDavTls, "WebDAVS"),
        (RemoteProtocol::Ftp, "FTP"),
    ]
    .into_iter()
    .enumerate()
    {
        let btn = Button::with_label(label);
        btn.add_css_class("sf-tool-btn");
        if idx == 0 {
            btn.add_css_class("sf-active");
        }
        proto_row.append(&btn);
        proto_btns.borrow_mut().push((proto, btn));
    }
    proto_card.append(&proto_row);
    modal.body.append(&proto_card);

    let conn_card = section_card(Some("CONEXÃO"));
    let host_entry = input_entry("Host ou IP (ex: 192.168.1.10)");
    host_entry.set_hexpand(true);
    let port_entry = input_entry("Porta");
    port_entry.set_tooltip_text(Some("Porta (opcional)"));
    port_entry.set_width_chars(8);
    port_entry.set_max_width_chars(10);
    let host_row = GtkBox::new(Orientation::Horizontal, 6);
    host_row.set_hexpand(true);
    host_row.append(&host_entry);
    host_row.append(&port_entry);
    conn_card.append(&kv_row("Host", &host_row));

    let user_entry = input_entry("Usuário (opcional)");
    user_entry.set_hexpand(true);
    conn_card.append(&kv_row("Usuário", &user_entry));

    let path_entry = input_entry("/home/user ou compartilhamento");
    path_entry.set_hexpand(true);
    conn_card.append(&kv_row("Pasta", &path_entry));
    modal.body.append(&conn_card);

    let uri_lbl = Label::new(None);
    uri_lbl.add_css_class("sf-hash-box");
    uri_lbl.add_css_class("sf-mono");
    uri_lbl.set_selectable(true);
    uri_lbl.set_hexpand(true);
    uri_lbl.set_halign(Align::Fill);
    uri_lbl.set_xalign(0.0);
    uri_lbl.set_wrap(true);
    modal.body.append(&uri_lbl);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_cancel = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_cancel.close());

    let btn_connect = Button::with_label("Conectar");
    btn_connect.add_css_class("sf-primary-btn");
    btn_connect.set_sensitive(false);

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_connect);

    let current_uri: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let alive = Rc::new(Cell::new(true));

    let refresh_preview: Rc<dyn Fn()> = {
        let proto_state = Rc::clone(&proto_state);
        let host_entry = host_entry.clone();
        let port_entry = port_entry.clone();
        let user_entry = user_entry.clone();
        let path_entry = path_entry.clone();
        let uri_lbl = uri_lbl.clone();
        let current_uri = Rc::clone(&current_uri);
        let btn_connect = btn_connect.clone();
        Rc::new(move || {
            let port_text = port_entry.text().trim().to_string();
            let port = if port_text.is_empty() {
                None
            } else {
                port_text.parse::<u16>().ok()
            };
            let result = if !port_text.is_empty() && port.is_none() {
                Err("Porta inválida.".to_string())
            } else {
                build_remote_uri(
                    *proto_state.borrow(),
                    &host_entry.text(),
                    port,
                    &user_entry.text(),
                    &path_entry.text(),
                )
            };
            match result {
                Ok(uri) => {
                    uri_lbl.set_text(&uri);
                    uri_lbl.remove_css_class("sf-warn-text");
                    uri_lbl.set_tooltip_text(Some(&uri));
                    *current_uri.borrow_mut() = Some(uri);
                    btn_connect.set_sensitive(true);
                }
                Err(e) => {
                    uri_lbl.set_text(&format!("URI inválida: {e}"));
                    uri_lbl.add_css_class("sf-warn-text");
                    uri_lbl.set_tooltip_text(Some(&e));
                    *current_uri.borrow_mut() = None;
                    btn_connect.set_sensitive(false);
                }
            }
        })
    };

    let proto_list: Vec<(RemoteProtocol, Button)> = proto_btns
        .borrow()
        .iter()
        .map(|(proto, btn)| (*proto, btn.clone()))
        .collect();
    for (proto, btn) in proto_list {
        let state = Rc::clone(&proto_state);
        let all_btns = Rc::clone(&proto_btns);
        let refresh = Rc::clone(&refresh_preview);
        btn.connect_clicked(move |_| {
            *state.borrow_mut() = proto;
            for (p, b) in all_btns.borrow().iter() {
                if *p == proto {
                    b.add_css_class("sf-active");
                } else {
                    b.remove_css_class("sf-active");
                }
            }
            refresh();
        });
    }
    for entry in [&host_entry, &port_entry, &user_entry, &path_entry] {
        let refresh = Rc::clone(&refresh_preview);
        entry.connect_changed(move |_| refresh());
    }

    {
        let alive = Rc::clone(&alive);
        modal.window.connect_close_request(move |_| {
            alive.set(false);
            glib::Propagation::Proceed
        });
    }

    {
        let current_uri = Rc::clone(&current_uri);
        let btn_connect = btn_connect.clone();
        let on_connected = Rc::clone(&on_connected);
        let on_toast = Rc::clone(&on_toast);
        let win = modal.window.clone();
        let alive = Rc::clone(&alive);
        btn_connect.connect_clicked(move |btn| {
            let Some(uri) = current_uri.borrow().clone() else {
                return;
            };
            btn.set_sensitive(false);
            btn.set_label("Conectando...");
            let (tx, rx) = mpsc::channel::<(String, Result<String, String>)>();
            let uri_bg = uri.clone();
            std::thread::spawn(move || {
                let res = mount_remote_uri(&uri_bg);
                let _ = tx.send((uri_bg, res));
            });
            let btn_ref = btn.clone();
            let win_ref = win.clone();
            let connected = Rc::clone(&on_connected);
            let toast = Rc::clone(&on_toast);
            let alive_ref = Rc::clone(&alive);
            glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
                Ok((mounted_uri, res)) => {
                    if !alive_ref.get() {
                        return glib::ControlFlow::Break;
                    }
                    match res {
                        Ok(_) => {
                            win_ref.close();
                            connected(mounted_uri);
                        }
                        Err(e) => {
                            btn_ref.set_sensitive(true);
                            btn_ref.set_label("Conectar");
                            toast(&e);
                        }
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if alive_ref.get() {
                        btn_ref.set_sensitive(true);
                        btn_ref.set_label("Conectar");
                    }
                    glib::ControlFlow::Break
                }
            });
        });
    }

    refresh_preview();
    modal.window.present();
    host_entry.grab_focus();
}
