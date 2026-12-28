//! Sub-janelas de Segurança, Compactação Pro, Inspeção de Compactados,
//! Soberano Vault (.svault) e Exclusão Segura (Shred).

use crate::archive_trash::{
    ArchiveEntryInfo, ArchiveFormat, ArchiveInspectResult, CompressionLevel, CompressOptions,
};
use crate::dialogs::{
    kv_row, kv_text_row, section_card, segmented_tabs, spacer, themed_icon, ModalShell,
};
use crate::fs_model::human_size;
use crate::fs_ops::{command_exists, validate_entry_name};
use crate::vault;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, Label, Orientation, PasswordEntry,
    ProgressBar, ScrolledWindow, Window,
};
use std::cell::{Cell as StdCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

// ============================================================================
// Helpers
// ============================================================================

fn set_strength_pill_class(pill: &Label, score: u8) {
    pill.remove_css_class("sf-pill");
    pill.remove_css_class("sf-danger-pill");
    if score >= 2 {
        pill.add_css_class("sf-pill");
    } else {
        pill.add_css_class("sf-danger-pill");
    }
}

fn update_strength_fields(bar: &ProgressBar, pill: &Label, pass: &str) {
    let (score, label) = vault::password_strength_score(pass);
    bar.set_fraction(score as f64 / 4.0);
    pill.set_text(label);
    set_strength_pill_class(pill, score);
}

fn vault_file_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.to_ascii_lowercase().ends_with(".svault") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.svault")
    }
}

fn vault_stem(vault_path: &Path) -> String {
    vault_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("cofre")
        .to_string()
}

// ============================================================================
// 1. Compactação Pro com AES-256
// ============================================================================

pub fn show_compress_pro_dialog(
    parent: &impl IsA<Window>,
    default_stem: &str,
    item_count: usize,
    dest_dir: &Path,
    on_confirm: impl Fn(CompressOptions) + 'static,
) {
    let badge = format!("{item_count} ITEM(NS)");
    let dest_text = dest_dir.display().to_string();
    let modal = ModalShell::new(
        parent,
        "Compactar Arquivos",
        Some(&dest_text),
        &themed_icon("package-x-generic"),
        Some((&badge, false)),
        520,
        false,
    );

    let has_7z = command_exists("7z");
    let initial_format = if has_7z {
        ArchiveFormat::SevenZip
    } else {
        ArchiveFormat::Zip
    };
    let selected_format = Rc::new(StdCell::new(initial_format));
    let selected_level = Rc::new(StdCell::new(CompressionLevel::Balanced));

    // Card 1 widgets
    let name_card = section_card(Some("NOME E FORMATO"));
    let name_entry = Entry::new();
    name_entry.add_css_class("sf-input");
    name_entry.set_text(default_stem);
    name_entry.set_placeholder_text(Some("Nome base do arquivo..."));
    name_entry.set_hexpand(true);

    let preview_lbl = Label::new(None);
    preview_lbl.add_css_class("sf-mono");
    preview_lbl.add_css_class("sf-muted");
    preview_lbl.set_xalign(0.0);
    preview_lbl.set_halign(Align::Start);
    preview_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

    let name_warn = Label::new(None);
    name_warn.add_css_class("sf-warn-text");
    name_warn.set_xalign(0.0);
    name_warn.set_halign(Align::Start);
    name_warn.set_wrap(true);
    name_warn.set_visible(false);

    // Card 3 widgets (created before format handlers so format changes can
    // update password and header-encryption availability)
    let pw_card = section_card(Some("PROTEÇÃO COM SENHA (AES-256)"));
    let chk_pw = CheckButton::with_label("Proteger com senha AES-256");
    pw_card.append(&chk_pw);

    let pw_box = GtkBox::new(Orientation::Vertical, 8);
    pw_box.set_visible(false);

    let pw_lbl = Label::new(Some("Senha do compactado"));
    pw_lbl.add_css_class("sf-muted");
    pw_lbl.set_xalign(0.0);
    pw_lbl.set_halign(Align::Start);
    pw_box.append(&pw_lbl);

    let pw_entry = PasswordEntry::new();
    pw_entry.set_show_peek_icon(true);
    pw_entry.add_css_class("sf-input");
    pw_entry.set_placeholder_text(Some("Senha AES-256 (mín. 4 caracteres)"));
    pw_entry.set_hexpand(true);
    pw_box.append(&pw_entry);

    let pw_confirm = PasswordEntry::new();
    pw_confirm.set_show_peek_icon(true);
    pw_confirm.add_css_class("sf-input");
    pw_confirm.set_placeholder_text(Some("Confirmar senha"));
    pw_confirm.set_hexpand(true);
    pw_box.append(&pw_confirm);

    let strength_row = GtkBox::new(Orientation::Horizontal, 8);
    let strength_bar = ProgressBar::new();
    strength_bar.add_css_class("sf-drive-bar");
    strength_bar.set_hexpand(true);
    strength_bar.set_valign(Align::Center);
    let strength_pill = Label::new(Some("Muito fraca"));
    strength_pill.add_css_class("sf-pill");
    strength_pill.set_valign(Align::Center);
    strength_row.append(&strength_bar);
    strength_row.append(&strength_pill);
    pw_box.append(&strength_row);

    let chk_hdr =
        CheckButton::with_label("Criptografar tambem os nomes dos arquivos (-mhe=on)");
    pw_box.append(&chk_hdr);
    pw_card.append(&pw_box);

    let pw_warn = Label::new(None);
    pw_warn.add_css_class("sf-warn-text");
    pw_warn.set_xalign(0.0);
    pw_warn.set_halign(Align::Start);
    pw_warn.set_wrap(true);
    pw_warn.set_visible(false);
    pw_card.append(&pw_warn);

    // Card 2 widgets
    let level_card = section_card(Some("NÍVEL E VOLUMES"));
    let level_bar = GtkBox::new(Orientation::Horizontal, 6);
    level_bar.set_homogeneous(true);
    let level_btns: Rc<RefCell<Vec<(CompressionLevel, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    for level in [
        CompressionLevel::Fast,
        CompressionLevel::Balanced,
        CompressionLevel::Maximum,
    ] {
        let b = Button::with_label(level.label());
        b.add_css_class("sf-tool-btn");
        if level == CompressionLevel::Balanced {
            b.add_css_class("sf-active");
        }
        level_bar.append(&b);
        level_btns.borrow_mut().push((level, b.clone()));
        let cell = Rc::clone(&selected_level);
        let all = Rc::clone(&level_btns);
        b.connect_clicked(move |_| {
            cell.set(level);
            for (lv, btn) in all.borrow().iter() {
                if *lv == level {
                    btn.add_css_class("sf-active");
                } else {
                    btn.remove_css_class("sf-active");
                }
            }
        });
    }
    level_card.append(&level_bar);

    let split_entry = Entry::new();
    split_entry.add_css_class("sf-input");
    split_entry.set_placeholder_text(Some("Dividir em partes (MB, opcional, ex: 100)"));
    split_entry.set_hexpand(true);
    level_card.append(&split_entry);

    let split_warn = Label::new(None);
    split_warn.add_css_class("sf-warn-text");
    split_warn.set_xalign(0.0);
    split_warn.set_halign(Align::Start);
    split_warn.set_wrap(true);
    split_warn.set_visible(false);
    level_card.append(&split_warn);

    let update_preview: Rc<dyn Fn()> = {
        let entry = name_entry.clone();
        let preview = preview_lbl.clone();
        let fmt_cell = Rc::clone(&selected_format);
        Rc::new(move || {
            let fmt = fmt_cell.get();
            let stem = entry.text().trim().to_string();
            if stem.is_empty() {
                preview.set_text("Arquivo final: —");
                preview.set_tooltip_text(None);
                return;
            }
            let suffix = format!(".{}", fmt.ext());
            let full = if stem.to_ascii_lowercase().ends_with(&suffix) {
                stem
            } else {
                format!("{stem}{suffix}")
            };
            preview.set_text(&format!("Arquivo final: {full}"));
            preview.set_tooltip_text(Some(&full));
        })
    };

    let apply_format: Rc<dyn Fn(ArchiveFormat)> = {
        let chk_pw = chk_pw.clone();
        let chk_hdr = chk_hdr.clone();
        Rc::new(move |fmt: ArchiveFormat| {
            let can_pw = fmt.supports_password();
            chk_pw.set_sensitive(can_pw);
            if !can_pw {
                chk_pw.set_active(false);
            }
            let can_hdr = fmt.supports_header_encryption();
            chk_hdr.set_sensitive(can_hdr);
            if !can_hdr {
                chk_hdr.set_active(false);
            }
        })
    };
    apply_format(initial_format);

    // Format selector
    let fmt_bar = GtkBox::new(Orientation::Horizontal, 6);
    fmt_bar.set_homogeneous(true);
    let fmt_btns: Rc<RefCell<Vec<(ArchiveFormat, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    for fmt in [
        ArchiveFormat::SevenZip,
        ArchiveFormat::Zip,
        ArchiveFormat::TarZst,
        ArchiveFormat::TarGz,
    ] {
        let b = Button::with_label(fmt.label());
        b.add_css_class("sf-tool-btn");
        if fmt == initial_format {
            b.add_css_class("sf-active");
        }
        if fmt == ArchiveFormat::SevenZip && !has_7z {
            b.set_sensitive(false);
            b.set_tooltip_text(Some(
                "Instale o p7zip (comando 7z) para habilitar .7z com AES-256.",
            ));
        }
        fmt_bar.append(&b);
        fmt_btns.borrow_mut().push((fmt, b.clone()));

        let sel_cell = Rc::clone(&selected_format);
        let all = Rc::clone(&fmt_btns);
        let up = Rc::clone(&update_preview);
        let ap = Rc::clone(&apply_format);
        b.connect_clicked(move |_| {
            sel_cell.set(fmt);
            for (bf, btn) in all.borrow().iter() {
                if *bf == fmt {
                    btn.add_css_class("sf-active");
                } else {
                    btn.remove_css_class("sf-active");
                }
            }
            up();
            ap(fmt);
        });
    }

    name_card.append(&name_entry);
    name_card.append(&fmt_bar);
    name_card.append(&preview_lbl);
    name_card.append(&name_warn);
    update_preview();

    {
        let up = Rc::clone(&update_preview);
        let warn = name_warn.clone();
        name_entry.connect_changed(move |_| {
            warn.set_visible(false);
            up();
        });
    }
    {
        let warn = split_warn.clone();
        split_entry.connect_changed(move |_| warn.set_visible(false));
    }

    let update_strength: Rc<dyn Fn()> = {
        let pw = pw_entry.clone();
        let bar = strength_bar.clone();
        let pill = strength_pill.clone();
        Rc::new(move || {
            let text = pw.text().to_string();
            update_strength_fields(&bar, &pill, &text);
        })
    };

    let refresh_pw_warn: Rc<dyn Fn()> = {
        let pw = pw_entry.clone();
        let confirm = pw_confirm.clone();
        let chk = chk_pw.clone();
        let warn = pw_warn.clone();
        Rc::new(move || {
            if !chk.is_active() {
                warn.set_visible(false);
                warn.set_text("");
                return;
            }
            let a = pw.text().to_string();
            let b = confirm.text().to_string();
            let len = a.chars().count();
            let msg = if len > 0 && len < 4 {
                Some("A senha deve ter pelo menos 4 caracteres.")
            } else if !b.is_empty() && a != b {
                Some("As senhas não coincidem.")
            } else {
                None
            };
            match msg {
                Some(m) => {
                    warn.set_text(m);
                    warn.set_visible(true);
                }
                None => {
                    warn.set_text("");
                    warn.set_visible(false);
                }
            }
        })
    };

    {
        let us = Rc::clone(&update_strength);
        let rw = Rc::clone(&refresh_pw_warn);
        pw_entry.connect_changed(move |_| {
            us();
            rw();
        });
    }
    {
        let rw = Rc::clone(&refresh_pw_warn);
        pw_confirm.connect_changed(move |_| rw());
    }
    {
        let bx = pw_box.clone();
        let us = Rc::clone(&update_strength);
        let rw = Rc::clone(&refresh_pw_warn);
        chk_pw.connect_toggled(move |b| {
            let active = b.is_active();
            bx.set_visible(active);
            if active {
                us();
            }
            rw();
        });
    }

    modal.body.append(&name_card);
    modal.body.append(&level_card);
    modal.body.append(&pw_card);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb = Rc::new(on_confirm);
    let btn_ok = Button::with_label("Criar Compactado");
    btn_ok.add_css_class("sf-primary-btn");
    {
        let w = modal.window.clone();
        let f = Rc::clone(&cb);
        let name_entry = name_entry.clone();
        let name_warn = name_warn.clone();
        let split_entry = split_entry.clone();
        let split_warn = split_warn.clone();
        let pw_entry = pw_entry.clone();
        let pw_confirm = pw_confirm.clone();
        let pw_warn = pw_warn.clone();
        let chk_pw = chk_pw.clone();
        let chk_hdr = chk_hdr.clone();
        let selected_format = Rc::clone(&selected_format);
        let selected_level = Rc::clone(&selected_level);
        btn_ok.connect_clicked(move |_| {
            name_warn.set_visible(false);
            split_warn.set_visible(false);
            pw_warn.set_visible(false);

            let stem = name_entry.text().trim().to_string();
            let fmt = selected_format.get();
            if stem.is_empty() {
                name_warn.set_text("Informe um nome para o arquivo.");
                name_warn.set_visible(true);
                return;
            }
            let suffix = format!(".{}", fmt.ext());
            let final_name = if stem.to_ascii_lowercase().ends_with(&suffix) {
                stem
            } else {
                format!("{stem}{suffix}")
            };
            if let Err(e) = validate_entry_name(&final_name) {
                name_warn.set_text(&e);
                name_warn.set_visible(true);
                return;
            }

            let split_mb = {
                let raw = split_entry.text().trim().to_string();
                if raw.is_empty() {
                    None
                } else {
                    match raw.parse::<u32>() {
                        Ok(mb) if mb > 0 => Some(mb),
                        _ => {
                            split_warn.set_text(
                                "Informe um tamanho de volume válido em MB (maior que zero).",
                            );
                            split_warn.set_visible(true);
                            return;
                        }
                    }
                }
            };

            let mut password = None;
            let mut encrypt_headers = false;
            if chk_pw.is_active() {
                if !fmt.supports_password() {
                    pw_warn
                        .set_text("Este formato não aceita senha. Escolha ZIP ou 7-Zip.");
                    pw_warn.set_visible(true);
                    return;
                }
                let pw = pw_entry.text().to_string();
                let confirm = pw_confirm.text().to_string();
                if pw.chars().count() < 4 {
                    pw_warn.set_text("A senha deve ter pelo menos 4 caracteres.");
                    pw_warn.set_visible(true);
                    return;
                }
                if pw != confirm {
                    pw_warn.set_text("As senhas não coincidem.");
                    pw_warn.set_visible(true);
                    return;
                }
                password = Some(pw);
                encrypt_headers = fmt.supports_header_encryption() && chk_hdr.is_active();
            }

            let opts = CompressOptions {
                archive_name: final_name,
                format: fmt,
                level: selected_level.get(),
                password,
                encrypt_headers,
                split_mb,
            };
            w.close();
            f(opts);
        });
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_ok);
    modal.window.present();
    name_entry.grab_focus();
    name_entry.select_region(0, -1);
}

// ============================================================================
// 2. Senha de Arquivo Compactado
// ============================================================================

pub fn show_archive_password_dialog(
    parent: &impl IsA<Window>,
    archive_name: &str,
    on_submit: impl Fn(String) + 'static,
) {
    let modal = ModalShell::new(
        parent,
        "Arquivo Protegido",
        Some(archive_name),
        &themed_icon("dialog-password-symbolic"),
        Some(("AES-256", false)),
        430,
        false,
    );

    let card = section_card(Some("SENHA DO ARQUIVO"));
    let desc = Label::new(Some(
        "Informe a senha AES-256 para descompactar este arquivo.",
    ));
    desc.add_css_class("sf-muted");
    desc.set_wrap(true);
    desc.set_xalign(0.0);
    desc.set_halign(Align::Start);
    card.append(&desc);

    let pw_entry = PasswordEntry::new();
    pw_entry.set_show_peek_icon(true);
    pw_entry.add_css_class("sf-input");
    pw_entry.set_placeholder_text(Some("Senha do arquivo..."));
    pw_entry.set_hexpand(true);
    card.append(&pw_entry);
    modal.body.append(&card);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb = Rc::new(on_submit);
    let btn_ok = Button::with_label("Desbloquear e Extrair");
    btn_ok.add_css_class("sf-primary-btn");
    {
        let w = modal.window.clone();
        let pw = pw_entry.clone();
        let f = Rc::clone(&cb);
        btn_ok.connect_clicked(move |_| {
            let pass = pw.text().to_string();
            if pass.is_empty() {
                return;
            }
            w.close();
            f(pass);
        });
    }
    {
        let btn = btn_ok.clone();
        pw_entry.connect_activate(move |_| btn.emit_clicked());
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_ok);
    modal.window.present();
    pw_entry.grab_focus();
}

// ============================================================================
// 3. Inspetor de Compactados
// ============================================================================

struct InspectorRow {
    path: String,
    search: String,
    size: u64,
    check: CheckButton,
}

#[derive(Clone)]
struct InspectorCtx {
    archive_path: PathBuf,
    dest_dir: PathBuf,
    window: Window,
    content: GtkBox,
    password: Rc<RefCell<Option<String>>>,
    rows: Rc<RefCell<Vec<InspectorRow>>>,
    closed: Rc<StdCell<bool>>,
    btn_selected: Button,
    btn_all: Button,
    on_extract: Rc<dyn Fn(PathBuf, PathBuf, Option<String>, Option<Vec<String>>)>,
    on_toast: Rc<dyn Fn(&str)>,
}

fn inspector_clear(content: &GtkBox) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}

fn inspector_start(ctx: InspectorCtx, password: Option<String>) {
    inspector_clear(&ctx.content);
    ctx.rows.borrow_mut().clear();
    ctx.btn_selected.set_sensitive(false);
    ctx.btn_all.set_sensitive(false);

    let status = Label::new(Some("Inspecionando compactado..."));
    status.add_css_class("sf-muted");
    status.set_xalign(0.0);
    status.set_halign(Align::Start);
    ctx.content.append(&status);

    let (tx, rx) = mpsc::channel();
    let archive = ctx.archive_path.clone();
    let tried_pw = password.clone();
    let pw_thread = password;
    std::thread::spawn(move || {
        let res = crate::archive_trash::inspect_archive(&archive, pw_thread.as_deref());
        let _ = tx.send(res);
    });

    let poll_ctx = ctx.clone();
    glib::timeout_add_local(Duration::from_millis(32), move || {
        if poll_ctx.closed.get() {
            return glib::ControlFlow::Break;
        }
        match rx.try_recv() {
            Ok(result) => {
                inspector_render(&poll_ctx, result, tried_pw.clone());
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                inspector_render(
                    &poll_ctx,
                    Err("Falha na inspeção do compactado.".to_string()),
                    tried_pw.clone(),
                );
                glib::ControlFlow::Break
            }
        }
    });
}

fn inspector_render(
    ctx: &InspectorCtx,
    result: Result<ArchiveInspectResult, String>,
    tried_password: Option<String>,
) {
    inspector_clear(&ctx.content);
    ctx.rows.borrow_mut().clear();
    ctx.btn_selected.set_sensitive(false);
    ctx.btn_all.set_sensitive(false);

    match result {
        Ok(ArchiveInspectResult::PasswordRequired) => {
            inspector_render_password_required(ctx, tried_password.is_some());
        }
        Ok(ArchiveInspectResult::Entries(entries)) => {
            *ctx.password.borrow_mut() = tried_password;
            inspector_render_entries(ctx, entries);
        }
        Err(err) => inspector_render_error(ctx, &err),
    }
}

fn inspector_render_password_required(ctx: &InspectorCtx, retry: bool) {
    let card = section_card(Some("ARQUIVO PROTEGIDO"));

    let intro = Label::new(Some(
        "Este compactado exige uma senha para listar o conteúdo.",
    ));
    intro.add_css_class("sf-muted");
    intro.set_wrap(true);
    intro.set_xalign(0.0);
    intro.set_halign(Align::Start);
    card.append(&intro);

    if retry {
        let warn = Label::new(Some(
            "Senha incorreta ou conteúdo protegido. Tente novamente.",
        ));
        warn.add_css_class("sf-warn-text");
        warn.set_wrap(true);
        warn.set_xalign(0.0);
        warn.set_halign(Align::Start);
        card.append(&warn);
    }

    let pw_entry = PasswordEntry::new();
    pw_entry.set_show_peek_icon(true);
    pw_entry.add_css_class("sf-input");
    pw_entry.set_placeholder_text(Some("Senha do compactado"));
    pw_entry.set_hexpand(true);
    card.append(&pw_entry);

    let btn_open = Button::with_label("Abrir com Senha");
    btn_open.add_css_class("sf-primary-btn");
    btn_open.set_halign(Align::Start);
    {
        let ctx_click = ctx.clone();
        let pw = pw_entry.clone();
        btn_open.connect_clicked(move |_| {
            let pass = pw.text().to_string();
            if pass.is_empty() {
                let toast = Rc::clone(&ctx_click.on_toast);
                toast("Digite a senha do compactado.");
                return;
            }
            *ctx_click.password.borrow_mut() = Some(pass.clone());
            inspector_start(ctx_click.clone(), Some(pass));
        });
    }
    {
        let btn = btn_open.clone();
        pw_entry.connect_activate(move |_| btn.emit_clicked());
    }
    card.append(&btn_open);
    ctx.content.append(&card);
}

fn inspector_render_error(ctx: &InspectorCtx, err: &str) {
    let card = GtkBox::new(Orientation::Vertical, 4);
    card.add_css_class("sf-danger-card");
    let lbl = Label::new(Some(&format!(
        "Não foi possível inspecionar o compactado: {err}"
    )));
    lbl.set_wrap(true);
    lbl.set_xalign(0.0);
    lbl.set_halign(Align::Start);
    card.append(&lbl);
    ctx.content.append(&card);
}

fn inspector_render_entries(ctx: &InspectorCtx, entries: Vec<ArchiveEntryInfo>) {
    let total_count = entries.len();
    let total_size = entries
        .iter()
        .fold(0u64, |acc, e| acc.saturating_add(e.size));

    let filter_row = GtkBox::new(Orientation::Horizontal, 8);
    let filter_entry = Entry::new();
    filter_entry.add_css_class("sf-input");
    filter_entry.set_placeholder_text(Some("Filtrar itens..."));
    filter_entry.set_hexpand(true);
    filter_row.append(&filter_entry);

    let count_lbl = Label::new(Some(&format!(
        "{total_count} itens • {}",
        human_size(total_size)
    )));
    count_lbl.add_css_class("sf-muted");
    count_lbl.add_css_class("sf-mono");
    count_lbl.set_valign(Align::Center);
    count_lbl.set_xalign(1.0);
    filter_row.append(&count_lbl);
    ctx.content.append(&filter_row);

    let action_row = GtkBox::new(Orientation::Horizontal, 8);
    let btn_select_all = Button::with_label("Selecionar tudo");
    btn_select_all.add_css_class("sf-tool-btn");
    let btn_clear = Button::with_label("Limpar");
    btn_clear.add_css_class("sf-tool-btn");
    action_row.append(&btn_select_all);
    action_row.append(&btn_clear);
    ctx.content.append(&action_row);

    let scrolled = ScrolledWindow::new();
    scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scrolled.set_min_content_height(280);
    scrolled.set_max_content_height(280);
    scrolled.set_hexpand(true);

    let list = GtkBox::new(Orientation::Vertical, 4);
    list.set_hexpand(true);

    if entries.is_empty() {
        let empty_lbl = Label::new(Some("Nenhum item encontrado no compactado."));
        empty_lbl.add_css_class("sf-muted");
        empty_lbl.set_xalign(0.0);
        empty_lbl.set_halign(Align::Start);
        list.append(&empty_lbl);
    } else {
        for entry in &entries {
            let row_box = GtkBox::new(Orientation::Horizontal, 8);
            row_box.set_hexpand(true);

            let name_lbl = Label::new(Some(&entry.path));
            name_lbl.add_css_class("sf-mono");
            if entry.is_dir {
                name_lbl.add_css_class("sf-dir-name");
            }
            name_lbl.set_hexpand(true);
            name_lbl.set_halign(Align::Fill);
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            name_lbl.set_tooltip_text(Some(&entry.path));
            row_box.append(&name_lbl);

            if entry.encrypted {
                let lock = Label::new(Some("🔒"));
                lock.add_css_class("sf-pill");
                lock.set_valign(Align::Center);
                lock.set_tooltip_text(Some("Conteúdo criptografado"));
                row_box.append(&lock);
            }

            let size_lbl = Label::new(Some(&human_size(entry.size)));
            size_lbl.add_css_class("sf-muted");
            size_lbl.add_css_class("sf-mono");
            size_lbl.set_valign(Align::Center);
            row_box.append(&size_lbl);

            let check = CheckButton::new();
            check.set_child(Some(&row_box));
            check.set_hexpand(true);
            check.set_halign(Align::Fill);
            list.append(&check);

            ctx.rows.borrow_mut().push(InspectorRow {
                path: entry.path.clone(),
                search: entry.path.to_lowercase(),
                size: entry.size,
                check,
            });
        }
    }
    scrolled.set_child(Some(&list));
    ctx.content.append(&scrolled);

    {
        let rows = Rc::clone(&ctx.rows);
        let counter = count_lbl.clone();
        filter_entry.connect_changed(move |entry| {
            let q = entry.text().trim().to_lowercase();
            let rows_ref = rows.borrow();
            let mut visible_count = 0usize;
            let mut visible_size = 0u64;
            for row in rows_ref.iter() {
                let visible = q.is_empty() || row.search.contains(&q);
                row.check.set_visible(visible);
                if visible {
                    visible_count += 1;
                    visible_size = visible_size.saturating_add(row.size);
                }
            }
            let total = rows_ref.len();
            let text = if visible_count == total {
                format!("{visible_count} itens • {}", human_size(visible_size))
            } else {
                format!(
                    "{visible_count} de {total} itens • {}",
                    human_size(visible_size)
                )
            };
            counter.set_text(&text);
        });
    }
    {
        let rows = Rc::clone(&ctx.rows);
        btn_select_all.connect_clicked(move |_| {
            for row in rows.borrow().iter() {
                if row.check.is_visible() {
                    row.check.set_active(true);
                }
            }
        });
    }
    {
        let rows = Rc::clone(&ctx.rows);
        btn_clear.connect_clicked(move |_| {
            for row in rows.borrow().iter() {
                row.check.set_active(false);
            }
        });
    }

    let has_items = !entries.is_empty();
    ctx.btn_selected.set_sensitive(has_items);
    ctx.btn_all.set_sensitive(has_items);
}

pub fn show_archive_inspector_dialog(
    parent: &impl IsA<Window>,
    archive_path: &Path,
    dest_dir: &Path,
    on_extract: impl Fn(PathBuf, PathBuf, Option<String>, Option<Vec<String>>) + 'static,
    on_toast: Rc<dyn Fn(&str)>,
) {
    let archive_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Compactado")
        .to_string();
    let path_text = archive_path.display().to_string();
    let modal = ModalShell::new(
        parent,
        &archive_name,
        Some(&path_text),
        &themed_icon("package-x-generic"),
        Some(("INSPETOR", false)),
        600,
        false,
    );

    let content = GtkBox::new(Orientation::Vertical, 10);
    modal.body.append(&content);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-tool-btn");
    let w_close = modal.window.clone();
    btn_close.connect_clicked(move |_| w_close.close());

    let btn_selected = Button::with_label("Extrair Selecionados");
    btn_selected.add_css_class("sf-tool-btn");
    btn_selected.set_sensitive(false);

    let btn_all = Button::with_label("Extrair Tudo");
    btn_all.add_css_class("sf-primary-btn");
    btn_all.set_sensitive(false);

    modal.footer.append(&btn_close);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_selected);
    modal.footer.append(&btn_all);

    let closed = Rc::new(StdCell::new(false));
    {
        let cflag = Rc::clone(&closed);
        modal.window.connect_close_request(move |_| {
            cflag.set(true);
            glib::Propagation::Proceed
        });
    }

    let ctx = InspectorCtx {
        archive_path: archive_path.to_path_buf(),
        dest_dir: dest_dir.to_path_buf(),
        window: modal.window.clone(),
        content,
        password: Rc::new(RefCell::new(None)),
        rows: Rc::new(RefCell::new(Vec::new())),
        closed,
        btn_selected: btn_selected.clone(),
        btn_all: btn_all.clone(),
        on_extract: Rc::new(on_extract),
        on_toast,
    };

    {
        let c = ctx.clone();
        btn_selected.connect_clicked(move |_| {
            let selected: Vec<String> = c
                .rows
                .borrow()
                .iter()
                .filter(|row| row.check.is_active())
                .map(|row| row.path.clone())
                .collect();
            if selected.is_empty() {
                let toast = Rc::clone(&c.on_toast);
                toast("Selecione pelo menos um item para extrair.");
                return;
            }
            let password = c.password.borrow().as_ref().cloned();
            let archive = c.archive_path.clone();
            let dest = c.dest_dir.clone();
            let extract = Rc::clone(&c.on_extract);
            c.window.close();
            extract(archive, dest, password, Some(selected));
        });
    }
    {
        let c = ctx.clone();
        btn_all.connect_clicked(move |_| {
            let password = c.password.borrow().as_ref().cloned();
            let archive = c.archive_path.clone();
            let dest = c.dest_dir.clone();
            let extract = Rc::clone(&c.on_extract);
            c.window.close();
            extract(archive, dest, password, None);
        });
    }

    inspector_start(ctx, None);
    modal.window.present();
}

// ============================================================================
// 4. Criação de Cofre Soberano (.svault)
// ============================================================================

pub fn show_vault_create_dialog(
    parent: &impl IsA<Window>,
    initial_sources: &[PathBuf],
    dest_dir: &Path,
    on_created: impl Fn(PathBuf, Vec<PathBuf>, String, u32, bool) + 'static,
) {
    let dest_text = dest_dir.display().to_string();
    let modal = ModalShell::new(
        parent,
        "Novo Cofre Soberano (.svault)",
        Some(&dest_text),
        &themed_icon("changes-prevent-symbolic"),
        Some(("ARGON2ID", false)),
        520,
        false,
    );

    // Card 1: Cofre
    let name_card = section_card(Some("COFRE"));
    let name_entry = Entry::new();
    name_entry.add_css_class("sf-input");
    name_entry.set_placeholder_text(Some("Ex.: documentos-privados"));
    name_entry.set_hexpand(true);
    name_card.append(&name_entry);

    let (name_row, name_preview) = kv_text_row("Arquivo", "—.svault", true);
    name_card.append(&name_row);

    let summary_text = if initial_sources.is_empty() {
        "Cofre vazio".to_string()
    } else {
        let dirs = initial_sources.iter().filter(|p| p.is_dir()).count();
        let files = initial_sources.len().saturating_sub(dirs);
        match (files, dirs) {
            (0, d) => format!("{d} pasta(s) inicial(is) serão guardadas no cofre."),
            (f, 0) => format!("{f} arquivo(s) inicial(is) serão guardados no cofre."),
            (f, d) => format!(
                "{f} arquivo(s) e {d} pasta(s) iniciais serão guardados no cofre."
            ),
        }
    };
    let summary_lbl = Label::new(Some(&summary_text));
    summary_lbl.add_css_class("sf-muted");
    summary_lbl.set_wrap(true);
    summary_lbl.set_xalign(0.0);
    summary_lbl.set_halign(Align::Start);
    name_card.append(&summary_lbl);

    let name_warn = Label::new(None);
    name_warn.add_css_class("sf-warn-text");
    name_warn.set_wrap(true);
    name_warn.set_xalign(0.0);
    name_warn.set_halign(Align::Start);
    name_warn.set_visible(false);
    name_card.append(&name_warn);

    // Card 2: Senha mestra
    let pw_card = section_card(Some("SENHA MESTRA (XCHACHA20-POLY1305)"));
    let pw_entry = PasswordEntry::new();
    pw_entry.set_show_peek_icon(true);
    pw_entry.add_css_class("sf-input");
    pw_entry.set_placeholder_text(Some("Senha mestra (mín. 4 caracteres)"));
    pw_entry.set_hexpand(true);
    pw_card.append(&pw_entry);

    let confirm_entry = PasswordEntry::new();
    confirm_entry.set_show_peek_icon(true);
    confirm_entry.add_css_class("sf-input");
    confirm_entry.set_placeholder_text(Some("Confirmar senha mestra"));
    confirm_entry.set_hexpand(true);
    pw_card.append(&confirm_entry);

    let strength_row = GtkBox::new(Orientation::Horizontal, 8);
    let strength_bar = ProgressBar::new();
    strength_bar.add_css_class("sf-drive-bar");
    strength_bar.set_hexpand(true);
    strength_bar.set_valign(Align::Center);
    let strength_pill = Label::new(Some("Muito fraca"));
    strength_pill.add_css_class("sf-pill");
    strength_pill.set_valign(Align::Center);
    strength_row.append(&strength_bar);
    strength_row.append(&strength_pill);
    pw_card.append(&strength_row);

    let pw_warn = Label::new(None);
    pw_warn.add_css_class("sf-warn-text");
    pw_warn.set_wrap(true);
    pw_warn.set_xalign(0.0);
    pw_warn.set_halign(Align::Start);
    pw_warn.set_visible(false);
    pw_card.append(&pw_warn);

    // Card 3: Segurança Argon2id
    let sec_card = section_card(Some("SEGURANÇA ARGON2ID"));
    let kdf_info = Label::new(Some(
        "Memória usada pelo Argon2id para derivar a chave mestra:",
    ));
    kdf_info.add_css_class("sf-muted");
    kdf_info.set_wrap(true);
    kdf_info.set_xalign(0.0);
    kdf_info.set_halign(Align::Start);
    sec_card.append(&kdf_info);

    let page_64 = GtkBox::new(Orientation::Vertical, 0);
    let page_128 = GtkBox::new(Orientation::Vertical, 0);
    let page_256 = GtkBox::new(Orientation::Vertical, 0);
    let (mem_bar, mem_stack) = segmented_tabs(&[
        ("64", "64 MiB Padrão", page_64.upcast_ref()),
        ("128", "128 MiB Alto", page_128.upcast_ref()),
        ("256", "256 MiB Máximo", page_256.upcast_ref()),
    ]);
    mem_stack.set_visible(false);
    sec_card.append(&mem_bar);
    sec_card.append(&mem_stack);

    let mem_cell = Rc::new(StdCell::new(vault::DEFAULT_MEM_KIB));
    {
        let cell = Rc::clone(&mem_cell);
        mem_stack.connect_visible_child_name_notify(move |stack| {
            if let Some(id) = stack.visible_child_name() {
                let kib = match id.as_str() {
                    "128" => 128 * 1024,
                    "256" => 256 * 1024,
                    _ => vault::DEFAULT_MEM_KIB,
                };
                cell.set(kib);
            }
        });
    }

    let chk_destroy = if initial_sources.is_empty() {
        None
    } else {
        let chk = CheckButton::with_label(
            "Destruir originais com Shred apos trancar no cofre",
        );
        chk.set_tooltip_text(Some(
            "Sobrescreve os arquivos originais antes de removê-los após criar o cofre.",
        ));
        sec_card.append(&chk);
        Some(chk)
    };

    modal.body.append(&name_card);
    modal.body.append(&pw_card);
    modal.body.append(&sec_card);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb = Rc::new(on_created);
    let btn_create = Button::with_label("Criar Cofre");
    btn_create.add_css_class("sf-primary-btn");
    btn_create.set_sensitive(false);

    let refresh: Rc<dyn Fn()> = {
        let name_entry = name_entry.clone();
        let name_preview = name_preview.clone();
        let name_warn = name_warn.clone();
        let pw_entry = pw_entry.clone();
        let confirm_entry = confirm_entry.clone();
        let strength_bar = strength_bar.clone();
        let strength_pill = strength_pill.clone();
        let pw_warn = pw_warn.clone();
        let btn_create = btn_create.clone();
        Rc::new(move || {
            let raw_name = name_entry.text().trim().to_string();
            let filename = vault_file_name(&raw_name);
            let name_check = if raw_name.is_empty() || raw_name == "." || raw_name == ".." {
                Err("Informe um nome válido para o cofre.".to_string())
            } else {
                validate_entry_name(&filename).map(|_| ())
            };
            let name_valid = name_check.is_ok();
            if raw_name.is_empty() {
                name_preview.set_text("—.svault");
                name_preview.set_tooltip_text(Some("—.svault"));
                name_warn.set_visible(false);
            } else {
                name_preview.set_text(&filename);
                name_preview.set_tooltip_text(Some(&filename));
                match &name_check {
                    Ok(()) => name_warn.set_visible(false),
                    Err(e) => {
                        name_warn.set_text(e);
                        name_warn.set_visible(true);
                    }
                }
            }

            let pw = pw_entry.text().to_string();
            let confirm = confirm_entry.text().to_string();
            let (score, label) = vault::password_strength_score(&pw);
            strength_bar.set_fraction(score as f64 / 4.0);
            strength_pill.set_text(label);
            set_strength_pill_class(&strength_pill, score);

            let pw_len = pw.chars().count();
            let pw_msg = if pw_len > 0 && pw_len < 4 {
                Some("A senha mestra deve ter pelo menos 4 caracteres.")
            } else if !confirm.is_empty() && pw != confirm {
                Some("As senhas não coincidem.")
            } else {
                None
            };
            match pw_msg {
                Some(m) => {
                    pw_warn.set_text(m);
                    pw_warn.set_visible(true);
                }
                None => {
                    pw_warn.set_text("");
                    pw_warn.set_visible(false);
                }
            }

            let ready = name_valid && pw_len >= 4 && pw == confirm;
            btn_create.set_sensitive(ready);
        })
    };

    {
        let r = Rc::clone(&refresh);
        name_entry.connect_changed(move |_| r());
    }
    {
        let r = Rc::clone(&refresh);
        pw_entry.connect_changed(move |_| r());
    }
    {
        let r = Rc::clone(&refresh);
        confirm_entry.connect_changed(move |_| r());
    }

    {
        let w = modal.window.clone();
        let f = Rc::clone(&cb);
        let name_entry = name_entry.clone();
        let pw_entry = pw_entry.clone();
        let confirm_entry = confirm_entry.clone();
        let mem_cell = Rc::clone(&mem_cell);
        let chk_destroy = chk_destroy.clone();
        let dest = dest_dir.to_path_buf();
        let sources = initial_sources.to_vec();
        btn_create.connect_clicked(move |_| {
            let raw_name = name_entry.text().trim().to_string();
            if raw_name.is_empty() || raw_name == "." || raw_name == ".." {
                return;
            }
            let filename = vault_file_name(&raw_name);
            if validate_entry_name(&filename).is_err() {
                return;
            }
            let pw = pw_entry.text().to_string();
            let confirm = confirm_entry.text().to_string();
            if pw.chars().count() < 4 || pw != confirm {
                return;
            }
            let vault_path = dest.join(&filename);
            let mem_kib = mem_cell.get();
            let destroy = chk_destroy
                .as_ref()
                .map(|c| c.is_active())
                .unwrap_or(false);
            w.close();
            f(vault_path, sources.clone(), pw, mem_kib, destroy);
        });
    }

    {
        let btn = btn_create.clone();
        name_entry.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }
    {
        let btn = btn_create.clone();
        confirm_entry.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_create);
    refresh();
    modal.window.present();
    name_entry.grab_focus();
}

// ============================================================================
// 5. Desbloqueio de Cofre Soberano (.svault)
// ============================================================================

pub fn show_vault_unlock_dialog(
    parent: &impl IsA<Window>,
    vault_path: &Path,
    on_unlock: impl Fn(PathBuf, String) + 'static,
    on_change_pass: impl Fn(PathBuf) + 'static,
) {
    let vault_name = vault_stem(vault_path);
    let path_text = vault_path.display().to_string();
    let modal = ModalShell::new(
        parent,
        &vault_name,
        Some(&path_text),
        &themed_icon("changes-prevent-symbolic"),
        Some(("COFRE", false)),
        460,
        false,
    );

    let header_card = section_card(Some("DETALHES DO COFRE"));
    let header_ok = match vault::inspect_vault_header(vault_path) {
        Ok(hdr) => {
            let (r1, _) = kv_text_row("Cifra", "XChaCha20-Poly1305 AEAD", true);
            header_card.append(&r1);
            let (r2, _) = kv_text_row(
                "Argon2id",
                &format!(
                    "{} MiB · t={} · p={}",
                    hdr.mem_kib / 1024,
                    hdr.t_cost,
                    hdr.p_cost
                ),
                true,
            );
            header_card.append(&r2);
            let (r3, _) = kv_text_row(
                "Tamanho",
                &format!("{} ({} bytes)", human_size(hdr.file_size), hdr.file_size),
                true,
            );
            header_card.append(&r3);
            true
        }
        Err(e) => {
            let warn = Label::new(Some(&e));
            warn.add_css_class("sf-warn-text");
            warn.set_wrap(true);
            warn.set_xalign(0.0);
            warn.set_halign(Align::Start);
            header_card.append(&warn);
            false
        }
    };
    modal.body.append(&header_card);

    let info_card = GtkBox::new(Orientation::Vertical, 4);
    info_card.add_css_class("sf-info-card");
    let info_lbl = Label::new(Some(
        "Os arquivos serão abertos em memória RAM (/dev/shm) e limpos ao trancar o cofre.",
    ));
    info_lbl.set_wrap(true);
    info_lbl.set_xalign(0.0);
    info_lbl.set_halign(Align::Start);
    info_card.append(&info_lbl);
    modal.body.append(&info_card);

    let pw_card = section_card(Some("SENHA MESTRA"));
    let pw_entry = PasswordEntry::new();
    pw_entry.set_show_peek_icon(true);
    pw_entry.add_css_class("sf-input");
    pw_entry.set_placeholder_text(Some("Digite a senha mestra para destrancar"));
    pw_entry.set_hexpand(true);
    pw_card.append(&kv_row("Senha", &pw_entry));
    modal.body.append(&pw_card);

    let cb_change = Rc::new(on_change_pass);
    let btn_change = Button::with_label("Trocar Senha");
    btn_change.add_css_class("sf-tool-btn");
    {
        let w = modal.window.clone();
        let vp = vault_path.to_path_buf();
        btn_change.connect_clicked(move |_| {
            w.close();
            cb_change(vp.clone());
        });
    }

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb_unlock = Rc::new(on_unlock);
    let btn_unlock = Button::with_label("Destrancar em RAM");
    btn_unlock.add_css_class("sf-primary-btn");
    if !header_ok {
        btn_unlock.set_sensitive(false);
    }
    {
        let w = modal.window.clone();
        let pw = pw_entry.clone();
        let vp = vault_path.to_path_buf();
        let f = Rc::clone(&cb_unlock);
        btn_unlock.connect_clicked(move |_| {
            let pass = pw.text().to_string();
            if pass.is_empty() {
                return;
            }
            w.close();
            f(vp.clone(), pass);
        });
    }
    {
        let btn = btn_unlock.clone();
        pw_entry.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }

    modal.footer.append(&btn_change);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_unlock);
    modal.window.present();
    if header_ok {
        pw_entry.grab_focus();
    } else {
        btn_cancel.grab_focus();
    }
}

// ============================================================================
// 6. Alteração de Senha de Cofre (.svault)
// ============================================================================

pub fn show_vault_change_password_dialog(
    parent: &impl IsA<Window>,
    vault_path: &Path,
    on_submit: impl Fn(PathBuf, String, String) + 'static,
) {
    let vault_name = vault_stem(vault_path);
    let modal = ModalShell::new(
        parent,
        "Alterar Senha do Cofre",
        Some(&vault_name),
        &themed_icon("dialog-password-symbolic"),
        Some(("SVLT", false)),
        450,
        false,
    );

    let old_card = section_card(Some("SENHA ATUAL"));
    let old_pw = PasswordEntry::new();
    old_pw.set_show_peek_icon(true);
    old_pw.add_css_class("sf-input");
    old_pw.set_placeholder_text(Some("Senha atual do cofre"));
    old_pw.set_hexpand(true);
    old_card.append(&old_pw);
    modal.body.append(&old_card);

    let new_card = section_card(Some("NOVA SENHA"));
    let new_pw = PasswordEntry::new();
    new_pw.set_show_peek_icon(true);
    new_pw.add_css_class("sf-input");
    new_pw.set_placeholder_text(Some("Nova senha (mín. 4 caracteres)"));
    new_pw.set_hexpand(true);
    new_card.append(&new_pw);

    let confirm_pw = PasswordEntry::new();
    confirm_pw.set_show_peek_icon(true);
    confirm_pw.add_css_class("sf-input");
    confirm_pw.set_placeholder_text(Some("Confirmar nova senha"));
    confirm_pw.set_hexpand(true);
    new_card.append(&confirm_pw);

    let strength_row = GtkBox::new(Orientation::Horizontal, 8);
    let strength_bar = ProgressBar::new();
    strength_bar.add_css_class("sf-drive-bar");
    strength_bar.set_hexpand(true);
    strength_bar.set_valign(Align::Center);
    let strength_pill = Label::new(Some("Muito fraca"));
    strength_pill.add_css_class("sf-pill");
    strength_pill.set_valign(Align::Center);
    strength_row.append(&strength_bar);
    strength_row.append(&strength_pill);
    new_card.append(&strength_row);

    let warn_lbl = Label::new(None);
    warn_lbl.add_css_class("sf-warn-text");
    warn_lbl.set_wrap(true);
    warn_lbl.set_xalign(0.0);
    warn_lbl.set_halign(Align::Start);
    warn_lbl.set_visible(false);
    new_card.append(&warn_lbl);

    modal.body.append(&new_card);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb = Rc::new(on_submit);
    let btn_ok = Button::with_label("Alterar Senha");
    btn_ok.add_css_class("sf-primary-btn");
    btn_ok.set_sensitive(false);

    let refresh: Rc<dyn Fn()> = {
        let old_pw = old_pw.clone();
        let new_pw = new_pw.clone();
        let confirm_pw = confirm_pw.clone();
        let strength_bar = strength_bar.clone();
        let strength_pill = strength_pill.clone();
        let warn_lbl = warn_lbl.clone();
        let btn_ok = btn_ok.clone();
        Rc::new(move || {
            let old = old_pw.text().to_string();
            let new = new_pw.text().to_string();
            let confirm = confirm_pw.text().to_string();

            let (score, label) = vault::password_strength_score(&new);
            strength_bar.set_fraction(score as f64 / 4.0);
            strength_pill.set_text(label);
            set_strength_pill_class(&strength_pill, score);

            let new_len = new.chars().count();
            let msg = if new_len > 0 && new_len < 4 {
                Some("A nova senha deve ter pelo menos 4 caracteres.")
            } else if !confirm.is_empty() && new != confirm {
                Some("As novas senhas não coincidem.")
            } else {
                None
            };
            match msg {
                Some(m) => {
                    warn_lbl.set_text(m);
                    warn_lbl.set_visible(true);
                }
                None => {
                    warn_lbl.set_text("");
                    warn_lbl.set_visible(false);
                }
            }

            let ready = !old.is_empty() && new_len >= 4 && new == confirm;
            btn_ok.set_sensitive(ready);
        })
    };

    {
        let r = Rc::clone(&refresh);
        old_pw.connect_changed(move |_| r());
    }
    {
        let r = Rc::clone(&refresh);
        new_pw.connect_changed(move |_| r());
    }
    {
        let r = Rc::clone(&refresh);
        confirm_pw.connect_changed(move |_| r());
    }

    {
        let w = modal.window.clone();
        let f = Rc::clone(&cb);
        let old_pw = old_pw.clone();
        let new_pw = new_pw.clone();
        let confirm_pw = confirm_pw.clone();
        let vp = vault_path.to_path_buf();
        btn_ok.connect_clicked(move |_| {
            let old = old_pw.text().to_string();
            let new = new_pw.text().to_string();
            let confirm = confirm_pw.text().to_string();
            if old.is_empty() || new.chars().count() < 4 || new != confirm {
                return;
            }
            w.close();
            f(vp.clone(), old, new);
        });
    }
    {
        let btn = btn_ok.clone();
        old_pw.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }
    {
        let btn = btn_ok.clone();
        new_pw.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }
    {
        let btn = btn_ok.clone();
        confirm_pw.connect_activate(move |_| {
            if btn.is_sensitive() {
                btn.emit_clicked();
            }
        });
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_ok);
    refresh();
    modal.window.present();
    old_pw.grab_focus();
}

// ============================================================================
// 7. Exclusão Segura (Shred)
// ============================================================================

pub fn show_secure_delete_dialog(
    parent: &impl IsA<Window>,
    paths: &[PathBuf],
    on_confirm: impl Fn(u8) + 'static,
) {
    let count = paths.len();
    let badge = format!("{count} ITEM(NS)");
    let modal = ModalShell::new(
        parent,
        "Exclusão Segura (Shred)",
        Some("Sobrescrita de bytes antes de remover o arquivo"),
        &themed_icon("security-high-symbolic"),
        Some((&badge, true)),
        480,
        true,
    );

    let list_card = section_card(Some("ITENS MARCADOS PARA DESTRUIÇÃO"));
    let preview_max = 6;
    if paths.is_empty() {
        let empty_lbl = Label::new(Some("Nenhum item selecionado."));
        empty_lbl.add_css_class("sf-muted");
        empty_lbl.set_xalign(0.0);
        empty_lbl.set_halign(Align::Start);
        list_card.append(&empty_lbl);
    } else {
        for p in paths.iter().take(preview_max) {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("—");
            let l = Label::new(Some(&format!("•  {name}")));
            l.add_css_class("sf-mono");
            l.set_xalign(0.0);
            l.set_halign(Align::Start);
            l.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            l.set_tooltip_text(Some(&p.display().to_string()));
            list_card.append(&l);
        }
        if count > preview_max {
            let more = Label::new(Some(&format!(
                "... e mais {} item(ns)",
                count - preview_max
            )));
            more.add_css_class("sf-muted");
            more.set_xalign(0.0);
            more.set_halign(Align::Start);
            list_card.append(&more);
        }
    }
    modal.body.append(&list_card);

    let pass_card = section_card(Some("PASSADAS DE SOBRESCRITA"));
    let passes = Rc::new(StdCell::new(3u8));
    let pass_btns: Rc<RefCell<Vec<(u8, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let pass_box = GtkBox::new(Orientation::Vertical, 6);
    for (val, label) in [
        (1u8, "1× Rápido (zero)"),
        (3u8, "3× Padrão (random+zero)"),
        (7u8, "7× Máximo"),
    ] {
        let b = Button::with_label(label);
        b.add_css_class("sf-tool-btn");
        b.set_halign(Align::Fill);
        if val == 3 {
            b.add_css_class("sf-active");
        }
        pass_box.append(&b);
        pass_btns.borrow_mut().push((val, b.clone()));

        let cell = Rc::clone(&passes);
        let all = Rc::clone(&pass_btns);
        b.connect_clicked(move |_| {
            cell.set(val);
            for (v, btn) in all.borrow().iter() {
                if *v == val {
                    btn.add_css_class("sf-active");
                } else {
                    btn.remove_css_class("sf-active");
                }
            }
        });
    }
    pass_card.append(&pass_box);
    modal.body.append(&pass_card);

    let danger = GtkBox::new(Orientation::Vertical, 4);
    danger.add_css_class("sf-danger-card");
    let dl = Label::new(Some(
        "Os bytes dos arquivos serão sobrescritos antes de apagar e não podem ser recuperados. Esta ação é irreversível.",
    ));
    dl.set_wrap(true);
    dl.set_xalign(0.0);
    dl.set_halign(Align::Start);
    danger.append(&dl);
    modal.body.append(&danger);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let cb = Rc::new(on_confirm);
    let btn_destroy = Button::with_label("Sobrescrever e Destruir");
    btn_destroy.add_css_class("sf-danger-btn");
    if count == 0 {
        btn_destroy.set_sensitive(false);
    }
    {
        let w = modal.window.clone();
        let ps = Rc::clone(&passes);
        let f = Rc::clone(&cb);
        btn_destroy.connect_clicked(move |_| {
            let p = ps.get();
            w.close();
            f(p);
        });
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_destroy);
    modal.window.present();
    btn_cancel.grab_focus();
}
