//! Modular, 100% Matugen-adaptive sub-window suite for `soberano-files-rs`.
//! Every dialog shares a unified frameless `ModalShell` (draggable via `WindowHandle`,
//! `Escape`-dismissable, clean icon header, elevated section cards, and aligned footer):
//! 1. Properties (single file/folder — tabbed Geral / Permissões 3×3 / App & Hash)
//! 2. Multi-selection Properties (async recursive total size + breakdown)
//! 3. Disk / Volume Properties (device, model, fs, usage bar, mount/unmount)
//! 4. Open With (filterable app list with real icons, all-apps toggle, set default, custom cmd)
//! 5. Run Executable / AppImage (one-click chmod+x + run, script terminal/text options)
//! 6. Input Dialog (Rename / New Folder / New File with live validation & stem selection)
//! 7. Permanent Delete Confirmation (item preview, Trash alternative, safe default focus)
//! 8. Compress Archive Dialog (.zip / .tar.zst / .tar.gz / .7z)
//! 9. File Conflict Resolution Dialog (side-by-side comparison: AutoRename / Overwrite / Skip)
//! 10. Preferences (`Ctrl+,`) & Keyboard Shortcuts (`F1`)

use crate::config::{home_dir, FilesConfig};
use crate::fs_model::{
    disk_space, format_mtime, format_permissions, human_size, FileEntry,
};
use crate::fs_ops::{
    compute_checksums, compute_tree_summary, set_executable, set_mode, validate_entry_name, ConflictPolicy,
};
use crate::volumes::{
    all_installed_apps, apps_for_path, content_type_for_path, default_app_for_path,
    detect_terminal, owner_group_names, set_default_app_for_path, ExecKind, MountEntry,
};

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, EventControllerKey, Image, Label,
    Orientation, ProgressBar, Scale, ScrolledWindow, Stack, Widget, Window,
    WindowHandle,
};
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

// ============================================================================
// Reusable Modular Dialog Primitives
// ============================================================================

pub struct ModalShell {
    pub window: Window,
    pub body: GtkBox,
    pub footer: GtkBox,
}

impl ModalShell {
    pub fn new(
        parent: &impl IsA<Window>,
        title: &str,
        subtitle: Option<&str>,
        icon: &gio::Icon,
        badge: Option<(&str, bool)>,
        width: i32,
        danger_header: bool,
    ) -> Self {
        let win = Window::builder()
            .transient_for(parent)
            .modal(true)
            .decorated(false)
            .resizable(false)
            .title(title)
            .default_width(width)
            .build();
        win.add_css_class("sf-modal-window");

        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("sf-modal-root");
        if danger_header {
            root.add_css_class("sf-modal-danger");
        }

        // Draggable custom modal header
        let handle = WindowHandle::new();
        let hdr = GtkBox::new(Orientation::Horizontal, 12);
        hdr.add_css_class("sf-modal-header");

        let icon_box = GtkBox::new(Orientation::Vertical, 0);
        icon_box.add_css_class("sf-modal-icon-box");
        if danger_header {
            icon_box.add_css_class("sf-modal-icon-danger");
        }
        icon_box.set_valign(Align::Center);
        let img = Image::from_gicon(icon);
        img.set_pixel_size(28);
        icon_box.append(&img);
        hdr.append(&icon_box);

        let title_col = GtkBox::new(Orientation::Vertical, 2);
        title_col.set_hexpand(true);
        title_col.set_valign(Align::Center);

        let title_row = GtkBox::new(Orientation::Horizontal, 8);
        title_row.set_hexpand(true);
        let title_lbl = Label::new(Some(title));
        title_lbl.add_css_class("sf-modal-title");
        title_lbl.set_hexpand(true);
        title_lbl.set_halign(Align::Fill);
        title_lbl.set_xalign(0.0);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        title_lbl.set_tooltip_text(Some(title));
        title_row.append(&title_lbl);

        if let Some((btxt, is_danger)) = badge {
            let pill = Label::new(Some(btxt));
            pill.add_css_class(if is_danger { "sf-danger-pill" } else { "sf-pill" });
            pill.set_valign(Align::Center);
            title_row.append(&pill);
        }
        title_col.append(&title_row);

        if let Some(sub) = subtitle {
            let sub_lbl = Label::new(Some(sub));
            sub_lbl.add_css_class("sf-modal-sub");
            sub_lbl.set_hexpand(true);
            sub_lbl.set_halign(Align::Fill);
            sub_lbl.set_xalign(0.0);
            sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            sub_lbl.set_tooltip_text(Some(sub));
            title_col.append(&sub_lbl);
        }
        hdr.append(&title_col);

        let btn_close = Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Fechar (Esc)")
            .build();
        btn_close.add_css_class("sf-modal-close");
        btn_close.set_valign(Align::Center);
        let w_close = win.clone();
        btn_close.connect_clicked(move |_| w_close.close());
        hdr.append(&btn_close);

        handle.set_child(Some(&hdr));
        root.append(&handle);

        let body = GtkBox::new(Orientation::Vertical, 12);
        body.add_css_class("sf-modal-body");
        root.append(&body);

        let footer = GtkBox::new(Orientation::Horizontal, 8);
        footer.add_css_class("sf-modal-footer");
        footer.set_halign(Align::Fill);
        root.append(&footer);

        win.set_child(Some(&root));

        // Escape always closes the modal cleanly
        let key = EventControllerKey::new();
        let w_esc = win.clone();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                w_esc.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        win.add_controller(key);

        Self {
            window: win,
            body,
            footer,
        }
    }
}

pub(crate) fn themed_icon(name: &str) -> gio::Icon {
    gio::ThemedIcon::from_names(&[name, "dialog-information-symbolic"]).upcast()
}

pub(crate) fn section_card(title: Option<&str>) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("sf-modal-section");
    if let Some(t) = title {
        let lbl = Label::new(Some(t));
        lbl.add_css_class("sf-section-title");
        lbl.set_halign(Align::Start);
        card.append(&lbl);
    }
    card
}

pub(crate) fn kv_row(key: &str, value_widget: &impl IsA<Widget>) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.add_css_class("sf-kv-row");
    let kl = Label::new(Some(key));
    kl.add_css_class("sf-kv-key");
    kl.set_width_request(112);
    kl.set_halign(Align::Start);
    kl.set_xalign(0.0);
    kl.set_valign(Align::Center);
    row.append(&kl);
    row.append(value_widget);
    row
}

pub(crate) fn kv_text_row(key: &str, value: &str, mono: bool) -> (GtkBox, Label) {
    let vl = Label::new(Some(value));
    vl.add_css_class("sf-kv-val");
    if mono {
        vl.add_css_class("sf-mono");
    }
    vl.set_selectable(true);
    vl.set_halign(Align::Fill);
    vl.set_xalign(0.0);
    vl.set_hexpand(true);
    vl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    vl.set_tooltip_text(Some(value));
    let row = kv_row(key, &vl);
    (row, vl)
}

pub(crate) fn copy_icon_btn(text: String, on_toast: Rc<dyn Fn(&str)>) -> Button {
    let b = Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text("Copiar para área de transferência")
        .build();
    b.add_css_class("sf-tool-btn");
    b.set_valign(Align::Center);
    b.connect_clicked(move |_| {
        if let Some(disp) = gdk::Display::default() {
            disp.clipboard().set_text(&text);
            on_toast("Copiado para área de transferência");
        }
    });
    b
}

pub(crate) fn segmented_tabs(items: &[(&str, &str, &Widget)]) -> (GtkBox, Stack) {
    let bar = GtkBox::new(Orientation::Horizontal, 4);
    bar.add_css_class("sf-seg-bar");
    bar.set_homogeneous(true);

    let stack = Stack::new();
    stack.set_vhomogeneous(false);
    let btns: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    for (idx, (id, label, widget)) in items.iter().enumerate() {
        stack.add_named(*widget, Some(id));
        let b = Button::with_label(label);
        b.add_css_class("sf-seg-btn");
        if idx == 0 {
            b.add_css_class("sf-seg-active");
        }
        let st_ref = stack.clone();
        let all_btns = Rc::clone(&btns);
        let target_id = (*id).to_string();
        b.connect_clicked(move |_| {
            st_ref.set_visible_child_name(&target_id);
            for (bid, btn) in all_btns.borrow().iter() {
                if bid == &target_id {
                    btn.add_css_class("sf-seg-active");
                } else {
                    btn.remove_css_class("sf-seg-active");
                }
            }
        });
        bar.append(&b);
        btns.borrow_mut().push(((*id).to_string(), b));
    }

    if let Some((first_id, _, _)) = items.first() {
        stack.set_visible_child_name(first_id);
    }
    (bar, stack)
}

pub(crate) fn spacer() -> GtkBox {
    let s = GtkBox::new(Orientation::Horizontal, 0);
    s.set_hexpand(true);
    s
}

// ============================================================================
// 1. Single File / Folder Properties (Tabbed: Geral | Permissões | App & Hash)
// ============================================================================

#[derive(Clone)]
pub struct PropertiesCallbacks {
    pub on_toast: Rc<dyn Fn(&str)>,
    pub on_reload: Rc<dyn Fn()>,
    pub on_open_with: Rc<dyn Fn(PathBuf)>,
    pub on_run_exec: Rc<dyn Fn(PathBuf)>,
}

pub fn show_properties_dialog(
    parent: &impl IsA<Window>,
    entry: &FileEntry,
    cbs: PropertiesCallbacks,
) {
    let badge_text = if entry.is_dir {
        "PASTA".to_string()
    } else if !entry.ext_lower.is_empty() {
        entry.ext_lower.to_ascii_uppercase()
    } else {
        entry.kind.label().to_ascii_uppercase()
    };

    let parent_str = entry
        .path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "/".to_string());

    let modal = ModalShell::new(
        parent,
        &entry.name,
        Some(&parent_str),
        &entry.gicon(),
        Some((&badge_text, false)),
        520,
        false,
    );

    let cancel_bg = Arc::new(AtomicBool::new(false));
    {
        let cflag = Arc::clone(&cancel_bg);
        modal.window.connect_close_request(move |_| {
            cflag.store(true, Ordering::Relaxed);
            glib::Propagation::Proceed
        });
    }

    // ---- TAB 1: GERAL ----
    let tab_general = GtkBox::new(Orientation::Vertical, 10);

    let info_card = section_card(Some("INFORMAÇÕES"));
    let ctype = if entry.is_dir {
        "inode/directory".to_string()
    } else {
        content_type_for_path(&entry.path)
    };
    let (row_type, _) = kv_text_row("Tipo", &format!("{} ({ctype})", entry.kind.label()), false);
    info_card.append(&row_type);

    // Location row with 1-click copy
    let loc_box = GtkBox::new(Orientation::Horizontal, 6);
    loc_box.set_hexpand(true);
    let loc_lbl = Label::new(Some(&entry.path.display().to_string()));
    loc_lbl.add_css_class("sf-kv-val");
    loc_lbl.add_css_class("sf-mono");
    loc_lbl.set_selectable(true);
    loc_lbl.set_hexpand(true);
    loc_lbl.set_halign(Align::Fill);
    loc_lbl.set_xalign(0.0);
    loc_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    loc_lbl.set_tooltip_text(Some(&entry.path.display().to_string()));
    loc_box.append(&loc_lbl);
    loc_box.append(&copy_icon_btn(
        entry.path.display().to_string(),
        Rc::clone(&cbs.on_toast),
    ));
    info_card.append(&kv_row("Caminho", &loc_box));

    // Size row (live async recursive calculation for directories!)
    let size_initial = if entry.is_dir {
        "Calculando conteúdo...".to_string()
    } else {
        format!("{} ({} bytes)", human_size(entry.size), entry.size)
    };
    let (row_size, size_lbl) = kv_text_row("Tamanho", &size_initial, true);
    info_card.append(&row_size);

    if entry.is_dir {
        let dir_path = entry.path.clone();
        let cflag = Arc::clone(&cancel_bg);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let sum = compute_tree_summary(&[dir_path], &cflag);
            let _ = tx.send(sum);
        });
        let sl = size_lbl.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
            Ok(sum) => {
                let txt = format!(
                    "{} • {} arquivo(s), {} subpasta(s)",
                    human_size(sum.total_bytes),
                    sum.files,
                    sum.dirs
                );
                sl.set_text(&txt);
                sl.set_tooltip_text(Some(&txt));
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        });
    }

    if let Some(ref target) = entry.symlink_target {
        let (row_sym, _) = kv_text_row("Alvo do Link", target, true);
        info_card.append(&row_sym);
    }

    let (owner_u, owner_g) = owner_group_names(&entry.path);
    let (row_owner, _) = kv_text_row("Proprietário", &format!("{owner_u} : {owner_g}"), true);
    info_card.append(&row_owner);

    let (row_mod, _) = kv_text_row("Modificado", &format_mtime(entry.modified_secs), false);
    info_card.append(&row_mod);

    if let Ok(meta) = fs::symlink_metadata(&entry.path) {
        let atime = meta.atime();
        if atime > 0 {
            let (row_acc, _) = kv_text_row("Acessado", &format_mtime(atime), false);
            info_card.append(&row_acc);
        }
    }
    tab_general.append(&info_card);

    // Rich Technical Metadata (ELF / AppImage / ffprobe media / Soberano Vault header)
    if !entry.is_dir {
        if crate::vault::is_vault_file(&entry.path) {
            if let Ok(hdr) = crate::vault::inspect_vault_header(&entry.path) {
                let vc = section_card(Some("COFRE CRIPTOGRAFADO SOBERANO"));
                let (r1, _) = kv_text_row("Cifra", "XChaCha20-Poly1305 AEAD (AAD 81B)", true);
                let (r2, _) = kv_text_row(
                    "KDF Argon2id",
                    &format!("{} MiB • t={} • p={}", hdr.mem_kib / 1024, hdr.t_cost, hdr.p_cost),
                    true,
                );
                let (r3, _) = kv_text_row("Versão", &format!("SVLT v{}", hdr.version), true);
                vc.append(&r1);
                vc.append(&r2);
                vc.append(&r3);
                tab_general.append(&vc);
            }
        } else {
            let rich_card = section_card(Some("DETALHES TÉCNICOS"));
            rich_card.set_visible(false);
            tab_general.append(&rich_card);
            let p_rich = entry.path.clone();
            let (tx_r, rx_r) = mpsc::channel();
            std::thread::spawn(move || {
                let meta = crate::power_tools::probe_rich_metadata(&p_rich);
                let _ = tx_r.send(meta);
            });
            let rc_ref = rich_card.clone();
            glib::timeout_add_local(Duration::from_millis(40), move || match rx_r.try_recv() {
                Ok(meta) => {
                    let extras: Vec<(String, String)> = meta
                        .summary_lines
                        .into_iter()
                        .filter(|(k, _)| k != "Tamanho")
                        .take(6)
                        .collect();
                    if !extras.is_empty() {
                        for (k, v) in extras {
                            let (row, _) = kv_text_row(&k, &v, true);
                            rc_ref.append(&row);
                        }
                        rc_ref.set_visible(true);
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        }
    }

    // Volume usage strip
    let disk_target = if entry.is_dir {
        entry.path.as_path()
    } else {
        entry.path.parent().unwrap_or_else(|| Path::new("/"))
    };
    if let Some(sp) = disk_space(disk_target) {
        let vol_card = section_card(Some("ARMAZENAMENTO DO VOLUME"));
        let bar = ProgressBar::new();
        bar.add_css_class("sf-drive-bar");
        bar.set_fraction(sp.used_fraction());
        let pct = (sp.used_fraction() * 100.0).round() as u32;
        let used = sp.total_bytes.saturating_sub(sp.free_bytes);
        let summary = Label::new(Some(&format!(
            "Usado: {} ({pct}%)  •  Livre: {}  •  Total: {}",
            human_size(used),
            human_size(sp.free_bytes),
            human_size(sp.total_bytes)
        )));
        summary.add_css_class("sf-muted");
        summary.add_css_class("sf-mono");
        summary.set_halign(Align::Start);
        vol_card.append(&bar);
        vol_card.append(&summary);
        tab_general.append(&vol_card);
    }

    // ---- TAB 2: PERMISSÕES (3×3 POSIX Matrix + chmod +x card) ----
    let tab_perms = GtkBox::new(Orientation::Vertical, 10);
    let mode_state = Rc::new(RefCell::new(entry.mode & 0o7777));

    let badge_card = section_card(Some("MODO POSIX ATUAL"));
    let mode_row = GtkBox::new(Orientation::Horizontal, 10);
    let mode_pill = Label::new(Some(&format_permissions(*mode_state.borrow())));
    mode_pill.add_css_class("sf-perm-badge");
    mode_pill.set_halign(Align::Start);
    let owner_badge = Label::new(Some(&format!("{owner_u}:{owner_g}")));
    owner_badge.add_css_class("sf-pill");
    mode_row.append(&mode_pill);
    mode_row.append(&spacer());
    mode_row.append(&owner_badge);
    badge_card.append(&mode_row);
    tab_perms.append(&badge_card);

    let matrix_card = section_card(Some("MATRIZ DE ACESSO (R / W / X)"));
    let grid = gtk4::Grid::new();
    grid.add_css_class("sf-perm-grid");
    grid.set_column_spacing(14);
    grid.set_row_spacing(8);
    grid.set_column_homogeneous(true);

    for (col, hdr_txt) in ["Escopo", "Ler (r)", "Escrever (w)", "Executar (x)"]
        .iter()
        .enumerate()
    {
        let h = Label::new(Some(hdr_txt));
        h.add_css_class("sf-perm-hdr");
        h.set_halign(if col == 0 { Align::Start } else { Align::Center });
        grid.attach(&h, col as i32, 0, 1, 1);
    }

    let exec_checkboxes: Rc<RefCell<Vec<(u32, CheckButton)>>> = Rc::new(RefCell::new(Vec::new()));
    let quick_exec_chk: Rc<RefCell<Option<CheckButton>>> = Rc::new(RefCell::new(None));
    let updating_perms = Rc::new(std::cell::Cell::new(false));

    let scopes = [
        ("Dono", 6u32),
        ("Grupo", 3u32),
        ("Outros", 0u32),
    ];
    for (row_idx, (scope_name, shift)) in scopes.iter().enumerate() {
        let slbl = Label::new(Some(scope_name));
        slbl.add_css_class("sf-kv-key");
        slbl.set_halign(Align::Start);
        grid.attach(&slbl, 0, (row_idx + 1) as i32, 1, 1);

        for (bit_idx, bit_val) in [4u32, 2u32, 1u32].iter().enumerate() {
            let mask = bit_val << shift;
            let chk = CheckButton::new();
            chk.set_halign(Align::Center);
            chk.set_active((*mode_state.borrow() & mask) != 0);
            if entry.is_symlink {
                chk.set_sensitive(false);
            }
            let p_path = entry.path.clone();
            let ms = Rc::clone(&mode_state);
            let mp = mode_pill.clone();
            let toast = Rc::clone(&cbs.on_toast);
            let reload = Rc::clone(&cbs.on_reload);
            let guard = Rc::clone(&updating_perms);
            let qexec = Rc::clone(&quick_exec_chk);
            chk.connect_toggled(move |b| {
                if guard.get() {
                    return;
                }
                let prev = *ms.borrow();
                let next = if b.is_active() {
                    prev | mask
                } else {
                    prev & !mask
                };
                match set_mode(&p_path, next) {
                    Ok(()) => {
                        *ms.borrow_mut() = next;
                        mp.set_text(&format_permissions(next));
                        if let Some(q) = qexec.borrow().as_ref() {
                            guard.set(true);
                            q.set_active((next & 0o111) != 0);
                            guard.set(false);
                        }
                        toast("Permissões atualizadas");
                        reload();
                    }
                    Err(e) => {
                        guard.set(true);
                        b.set_active((prev & mask) != 0);
                        guard.set(false);
                        toast(&e);
                    }
                }
            });
            if *bit_val == 1 {
                exec_checkboxes.borrow_mut().push((mask, chk.clone()));
            }
            grid.attach(&chk, (bit_idx + 1) as i32, (row_idx + 1) as i32, 1, 1);
        }
    }
    matrix_card.append(&grid);
    tab_perms.append(&matrix_card);

    if !entry.is_dir && !entry.is_symlink {
        let exec_card = section_card(Some("EXECUÇÃO DIRETA"));
        let chk_exec = CheckButton::with_label(if entry.ext_lower == "appimage" {
            "Permitir executar este AppImage diretamente (chmod +x)"
        } else {
            "Permitir execução como programa (chmod +x)"
        });
        chk_exec.set_active((*mode_state.borrow() & 0o111) != 0);
        *quick_exec_chk.borrow_mut() = Some(chk_exec.clone());

        let p_path = entry.path.clone();
        let ms = Rc::clone(&mode_state);
        let mp = mode_pill.clone();
        let toast = Rc::clone(&cbs.on_toast);
        let reload = Rc::clone(&cbs.on_reload);
        let guard = Rc::clone(&updating_perms);
        let xchks = Rc::clone(&exec_checkboxes);
        chk_exec.connect_toggled(move |b| {
            if guard.get() {
                return;
            }
            let want = b.is_active();
            match set_executable(&p_path, want) {
                Ok(()) => {
                    let next = if want {
                        *ms.borrow() | 0o111
                    } else {
                        *ms.borrow() & !0o111
                    };
                    *ms.borrow_mut() = next;
                    mp.set_text(&format_permissions(next));
                    guard.set(true);
                    for (mask, cb) in xchks.borrow().iter() {
                        cb.set_active((next & mask) != 0);
                    }
                    guard.set(false);
                    toast("Permissão de execução atualizada");
                    reload();
                }
                Err(e) => {
                    guard.set(true);
                    b.set_active(!want);
                    guard.set(false);
                    toast(&e);
                }
            }
        });
        exec_card.append(&chk_exec);
        tab_perms.append(&exec_card);
    }

    // ---- TAB 3: APP & INTEGRIDADE (files only) ----
    if !entry.is_dir {
        let tab_extra = GtkBox::new(Orientation::Vertical, 10);

        let app_card = section_card(Some("APLICATIVO & EXECUÇÃO"));
        let exec_kind = crate::volumes::classify_exec(&entry.path);
        let app_row = GtkBox::new(Orientation::Horizontal, 10);
        if let ExecKind::AppImage { executable } = exec_kind {
            let lbl = Label::new(Some(if executable {
                "Pacote AppImage pronto para execução direta"
            } else {
                "Pacote AppImage (marque +x ou clique em Executar)"
            }));
            lbl.set_halign(Align::Start);
            lbl.set_hexpand(true);
            lbl.set_wrap(true);
            let run_btn = Button::with_label("Executar AppImage");
            run_btn.add_css_class("sf-primary-btn");
            let w_ref = modal.window.clone();
            let p_run = entry.path.clone();
            let on_run = Rc::clone(&cbs.on_run_exec);
            run_btn.connect_clicked(move |_| {
                w_ref.close();
                on_run(p_run.clone());
            });
            app_row.append(&lbl);
            app_row.append(&run_btn);
        } else {
            let def_app = default_app_for_path(&entry.path);
            if let Some(ref a) = def_app {
                if let Some(ic) = a.icon() {
                    let im = Image::from_gicon(&ic);
                    im.set_pixel_size(24);
                    app_row.append(&im);
                }
            }
            let lbl = Label::new(Some(
                &def_app
                    .as_ref()
                    .map(|a| format!("Padrão: {}", a.name()))
                    .unwrap_or_else(|| "Nenhum aplicativo padrão definido".to_string()),
            ));
            lbl.set_halign(Align::Start);
            lbl.set_hexpand(true);
            let btn_change = Button::with_label("Abrir com / Alterar...");
            btn_change.add_css_class("sf-tool-btn");
            let w_ref = modal.window.clone();
            let p_ow = entry.path.clone();
            let on_ow = Rc::clone(&cbs.on_open_with);
            btn_change.connect_clicked(move |_| {
                w_ref.close();
                on_ow(p_ow.clone());
            });
            app_row.append(&lbl);
            app_row.append(&btn_change);
        }
        app_card.append(&app_row);
        tab_extra.append(&app_card);

        // On-demand SHA-256 + MD5 Checksums
        let hash_card = section_card(Some("INTEGRIDADE (SHA-256 / MD5)"));
        let hash_box = GtkBox::new(Orientation::Vertical, 6);
        let btn_hash = Button::with_label("Calcular SHA-256 e MD5");
        btn_hash.add_css_class("sf-tool-btn");
        btn_hash.set_halign(Align::Start);

        let sha_lbl = Label::new(Some("Clique para calcular os digests criptográficos sob demanda."));
        sha_lbl.add_css_class("sf-muted");
        sha_lbl.set_halign(Align::Start);
        sha_lbl.set_wrap(true);
        hash_box.append(&btn_hash);
        hash_box.append(&sha_lbl);

        {
            let p_hash = entry.path.clone();
            let cflag = Arc::clone(&cancel_bg);
            let hbox = hash_box.clone();
            let toast = Rc::clone(&cbs.on_toast);
            btn_hash.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Calculando...");
                let path_bg = p_hash.clone();
                let flag_bg = Arc::clone(&cflag);
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let res = compute_checksums(&path_bg, &flag_bg);
                    let _ = tx.send(res);
                });
                let btn_ref = btn.clone();
                let hbox_ref = hbox.clone();
                let toast_ref = Rc::clone(&toast);
                glib::timeout_add_local(Duration::from_millis(35), move || match rx.try_recv() {
                    Ok(Ok((sha, md5))) => {
                        while let Some(c) = hbox_ref.first_child() {
                            hbox_ref.remove(&c);
                        }
                        for (algo, digest) in [("SHA-256", sha), ("MD5", md5)] {
                            let row = GtkBox::new(Orientation::Horizontal, 6);
                            let k = Label::new(Some(algo));
                            k.add_css_class("sf-kv-key");
                            k.set_width_request(68);
                            k.set_halign(Align::Start);
                            let v = Label::new(Some(&digest));
                            v.add_css_class("sf-hash-box");
                            v.add_css_class("sf-mono");
                            v.set_selectable(true);
                            v.set_hexpand(true);
                            v.set_halign(Align::Fill);
                            v.set_xalign(0.0);
                            v.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                            v.set_tooltip_text(Some(&digest));
                            row.append(&k);
                            row.append(&v);
                            row.append(&copy_icon_btn(digest, Rc::clone(&toast_ref)));
                            hbox_ref.append(&row);
                        }
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        btn_ref.set_sensitive(true);
                        btn_ref.set_label("Tentar novamente");
                        toast_ref(&e);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
                });
            });
        }
        hash_card.append(&hash_box);
        tab_extra.append(&hash_card);

        let (seg_bar, stack) = segmented_tabs(&[
            ("general", "Geral", tab_general.upcast_ref()),
            ("perms", "Permissões", tab_perms.upcast_ref()),
            ("extra", "App & Hash", tab_extra.upcast_ref()),
        ]);
        modal.body.append(&seg_bar);
        modal.body.append(&stack);
    } else {
        let (seg_bar, stack) = segmented_tabs(&[
            ("general", "Geral", tab_general.upcast_ref()),
            ("perms", "Permissões", tab_perms.upcast_ref()),
        ]);
        modal.body.append(&seg_bar);
        modal.body.append(&stack);
    }

    let btn_ok = Button::with_label("Fechar");
    btn_ok.add_css_class("sf-primary-btn");
    let w_ok = modal.window.clone();
    btn_ok.connect_clicked(move |_| w_ok.close());
    modal.footer.append(&spacer());
    modal.footer.append(&btn_ok);

    modal.window.present();
}

// ============================================================================
// 2. Multi-Selection Properties
// ============================================================================

pub fn show_multi_properties_dialog(
    parent: &impl IsA<Window>,
    entries: &[FileEntry],
    on_toast: Rc<dyn Fn(&str)>,
) {
    let total = entries.len();
    let dirs = entries.iter().filter(|e| e.is_dir && !e.is_symlink).count();
    let files = entries.iter().filter(|e| !e.is_dir && !e.is_symlink).count();
    let syms = entries.iter().filter(|e| e.is_symlink).count();
    let common_parent = entries
        .first()
        .and_then(|e| e.path.parent())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "/".to_string());

    let modal = ModalShell::new(
        parent,
        &format!("{total} itens selecionados"),
        Some(&common_parent),
        &themed_icon("folder-documents"),
        Some(("SELEÇÃO", false)),
        480,
        false,
    );

    let cancel_bg = Arc::new(AtomicBool::new(false));
    {
        let cflag = Arc::clone(&cancel_bg);
        modal.window.connect_close_request(move |_| {
            cflag.store(true, Ordering::Relaxed);
            glib::Propagation::Proceed
        });
    }

    let card = section_card(Some("RESUMO DA SELEÇÃO"));
    let (r_cnt, _) = kv_text_row(
        "Composição",
        &format!("{files} arquivo(s) • {dirs} pasta(s) • {syms} link(s)"),
        false,
    );
    card.append(&r_cnt);

    let loc_box = GtkBox::new(Orientation::Horizontal, 6);
    loc_box.set_hexpand(true);
    let loc_l = Label::new(Some(&common_parent));
    loc_l.add_css_class("sf-kv-val");
    loc_l.add_css_class("sf-mono");
    loc_l.set_hexpand(true);
    loc_l.set_halign(Align::Fill);
    loc_l.set_xalign(0.0);
    loc_l.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    loc_box.append(&loc_l);
    loc_box.append(&copy_icon_btn(common_parent.clone(), on_toast));
    card.append(&kv_row("Pasta pai", &loc_box));

    let (r_sz, sz_lbl) = kv_text_row("Tamanho total", "Calculando recursivamente...", true);
    card.append(&r_sz);
    modal.body.append(&card);

    let paths: Vec<PathBuf> = entries.iter().map(|e| e.path.clone()).collect();
    let cflag = Arc::clone(&cancel_bg);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let sum = compute_tree_summary(&paths, &cflag);
        let _ = tx.send(sum);
    });
    glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
        Ok(sum) => {
            let txt = format!(
                "{} ({} bytes) • {} arq., {} pastas",
                human_size(sum.total_bytes),
                sum.total_bytes,
                sum.files,
                sum.dirs
            );
            sz_lbl.set_text(&txt);
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });

    if let Some(sp) = disk_space(Path::new(&common_parent)) {
        let vc = section_card(Some("VOLUME"));
        let bar = ProgressBar::new();
        bar.add_css_class("sf-drive-bar");
        bar.set_fraction(sp.used_fraction());
        let l = Label::new(Some(&format!(
            "Livre: {} / Total: {}",
            human_size(sp.free_bytes),
            human_size(sp.total_bytes)
        )));
        l.add_css_class("sf-muted");
        l.add_css_class("sf-mono");
        l.set_halign(Align::Start);
        vc.append(&bar);
        vc.append(&l);
        modal.body.append(&vc);
    }

    let close_b = Button::with_label("Fechar");
    close_b.add_css_class("sf-primary-btn");
    let w = modal.window.clone();
    close_b.connect_clicked(move |_| w.close());
    modal.footer.append(&spacer());
    modal.footer.append(&close_b);

    modal.window.present();
}

// ============================================================================
// 3. Disk / Volume Properties
// ============================================================================

pub fn show_disk_properties_dialog(
    parent: &impl IsA<Window>,
    entry: &MountEntry,
    on_open: impl Fn(PathBuf) + 'static,
    on_mount: impl Fn(MountEntry) + 'static,
    on_unmount: impl Fn(MountEntry) + 'static,
) {
    let badge = if entry.is_mounted {
        ("MONTADO", false)
    } else {
        ("DESMONTADO", false)
    };
    let modal = ModalShell::new(
        parent,
        &entry.name,
        entry.model.as_deref().or(entry.device.as_deref()),
        &themed_icon(&entry.icon),
        Some(badge),
        470,
        false,
    );

    let spec = section_card(Some("ESPECIFICAÇÕES DO DISCO"));
    let (r1, _) = kv_text_row(
        "Dispositivo",
        entry.device.as_deref().unwrap_or("Volume virtual / GVFS"),
        true,
    );
    spec.append(&r1);
    if let Some(ref model) = entry.model {
        let (rm, _) = kv_text_row("Modelo", model, false);
        spec.append(&rm);
    }
    let (r2, _) = kv_text_row(
        "Sistema de arq.",
        entry.fstype.as_deref().unwrap_or("Desconhecido"),
        true,
    );
    spec.append(&r2);
    let mp_str = entry
        .root
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Não montado".to_string());
    let (r3, _) = kv_text_row("Montagem", &mp_str, true);
    spec.append(&r3);
    let cap_str = entry
        .size_bytes
        .or_else(|| entry.space.map(|s| s.total_bytes))
        .map(human_size)
        .unwrap_or_else(|| "—".to_string());
    let (r4, _) = kv_text_row("Capacidade", &cap_str, true);
    spec.append(&r4);
    let (r5, _) = kv_text_row(
        "Tipo",
        if entry.is_removable {
            "Mídia removível / USB"
        } else {
            "Disco interno / fixo"
        },
        false,
    );
    spec.append(&r5);
    modal.body.append(&spec);

    if let Some(sp) = entry.space {
        let usage = section_card(Some("USO DO ESPAÇO"));
        let used = sp.total_bytes.saturating_sub(sp.free_bytes);
        let pct = (sp.used_fraction() * 100.0).round() as u32;
        let bar = ProgressBar::new();
        bar.add_css_class("sf-drive-bar");
        bar.set_fraction(sp.used_fraction());
        let l = Label::new(Some(&format!(
            "Usado: {} ({pct}%)  •  Livre: {}  •  Total: {}",
            human_size(used),
            human_size(sp.free_bytes),
            human_size(sp.total_bytes)
        )));
        l.add_css_class("sf-mono");
        l.add_css_class("sf-muted");
        l.set_halign(Align::Start);
        usage.append(&bar);
        usage.append(&l);
        modal.body.append(&usage);
    }

    if entry.is_mounted && entry.can_unmount {
        let btn_um = Button::with_label("Desmontar / Ejetar");
        btn_um.add_css_class("sf-danger-btn");
        let w = modal.window.clone();
        let e_cl = entry.clone();
        btn_um.connect_clicked(move |_| {
            w.close();
            on_unmount(e_cl.clone());
        });
        modal.footer.append(&btn_um);
    }

    modal.footer.append(&spacer());

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-tool-btn");
    let w_cl = modal.window.clone();
    btn_close.connect_clicked(move |_| w_cl.close());
    modal.footer.append(&btn_close);

    if let Some(root) = entry.root.clone() {
        let btn_open = Button::with_label("Abrir disco");
        btn_open.add_css_class("sf-primary-btn");
        let w = modal.window.clone();
        btn_open.connect_clicked(move |_| {
            w.close();
            on_open(root.clone());
        });
        modal.footer.append(&btn_open);
    } else {
        let btn_m = Button::with_label("Montar e abrir");
        btn_m.add_css_class("sf-primary-btn");
        let w = modal.window.clone();
        let e_cl = entry.clone();
        btn_m.connect_clicked(move |_| {
            w.close();
            on_mount(e_cl.clone());
        });
        modal.footer.append(&btn_m);
    }

    modal.window.present();
}

// ============================================================================
// 4. Open With Dialog (Filterable, Real Icons, All Apps Toggle, Set Default, Custom Cmd)
// ============================================================================

pub fn show_open_with_dialog(
    parent: &impl IsA<Window>,
    path: &Path,
    on_open_app: impl Fn(&Path, &gio::AppInfo) + 'static,
    on_open_cmd: impl Fn(&Path, &str) + 'static,
    on_toast: Rc<dyn Fn(&str)>,
) {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Arquivo");
    let ctype = content_type_for_path(path);
    let file_icon = gio::content_type_get_icon(&ctype);

    let modal = ModalShell::new(
        parent,
        "Abrir com...",
        Some(&format!("{fname}  •  {ctype}")),
        &file_icon,
        None,
        460,
        false,
    );

    let top_row = GtkBox::new(Orientation::Horizontal, 8);
    let filter_entry = Entry::new();
    filter_entry.add_css_class("sf-input");
    filter_entry.set_hexpand(true);
    filter_entry.set_placeholder_text(Some("Filtrar aplicativos..."));
    filter_entry.set_primary_icon_name(Some("system-search-symbolic"));

    let chk_all = CheckButton::with_label("Mostrar todos");
    let rec_apps = apps_for_path(path);
    if rec_apps.is_empty() {
        chk_all.set_active(true);
    }
    top_row.append(&filter_entry);
    top_row.append(&chk_all);
    modal.body.append(&top_row);

    let list_card = section_card(Some("APLICATIVOS"));
    let list_box = GtkBox::new(Orientation::Vertical, 4);
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .height_request(230)
        .child(&list_box)
        .build();
    list_card.append(&scroll);
    modal.body.append(&list_card);

    let custom_card = section_card(Some("COMANDO PERSONALIZADO"));
    let custom_entry = Entry::new();
    custom_entry.add_css_class("sf-input");
    custom_entry.set_placeholder_text(Some("Ex: code, mpv, gimp, kitty -e nvim"));
    custom_card.append(&custom_entry);
    modal.body.append(&custom_card);

    let chk_default = CheckButton::with_label(&format!("Definir como padrão para {ctype}"));
    modal.body.append(&chk_default);

    let selected_app: Rc<RefCell<Option<gio::AppInfo>>> = Rc::new(RefCell::new(rec_apps.first().cloned()));
    let all_apps_cache: Rc<RefCell<Option<Vec<gio::AppInfo>>>> = Rc::new(RefCell::new(None));
    let on_open_app = Rc::new(on_open_app);
    let on_open_cmd = Rc::new(on_open_cmd);
    let target_path = path.to_path_buf();

    let rebuild_list: Rc<dyn Fn()> = {
        let lb = list_box.clone();
        let fe = filter_entry.clone();
        let ca = chk_all.clone();
        let rec = rec_apps.clone();
        let all_cache = Rc::clone(&all_apps_cache);
        let sel = Rc::clone(&selected_app);
        let win_ref = modal.window.clone();
        let p_ref = target_path.clone();
        let cb_app = Rc::clone(&on_open_app);
        let cd = chk_default.clone();
        let toast = Rc::clone(&on_toast);
        Rc::new(move || {
            while let Some(c) = lb.first_child() {
                lb.remove(&c);
            }
            let q = fe.text().trim().to_ascii_lowercase();
            let apps: Vec<gio::AppInfo> = if ca.is_active() {
                let mut guard = all_cache.borrow_mut();
                guard.get_or_insert_with(all_installed_apps).clone()
            } else {
                rec.clone()
            };

            let filtered: Vec<gio::AppInfo> = apps
                .into_iter()
                .filter(|a| {
                    if q.is_empty() {
                        return true;
                    }
                    a.name().to_string().to_ascii_lowercase().contains(&q)
                        || a.description()
                            .map(|d| d.to_string().to_ascii_lowercase().contains(&q))
                            .unwrap_or(false)
                })
                .take(80)
                .collect();

            if filtered.is_empty() {
                let empty = Label::new(Some("Nenhum aplicativo encontrado. Marque 'Mostrar todos' ou digite um comando."));
                empty.add_css_class("sf-muted");
                empty.set_wrap(true);
                empty.set_margin_top(16);
                lb.append(&empty);
                return;
            }

            let row_btns: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
            let cur_id = sel
                .borrow()
                .as_ref()
                .and_then(|a| a.id())
                .map(|s| s.to_string());

            for app in filtered {
                let aid = app
                    .id()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| app.name().to_string());
                let btn = Button::new();
                btn.add_css_class("sf-app-row");
                if cur_id.as_deref() == Some(aid.as_str()) {
                    btn.add_css_class("sf-app-row-selected");
                }
                let inner = GtkBox::new(Orientation::Horizontal, 10);
                let img = if let Some(ic) = app.icon() {
                    Image::from_gicon(&ic)
                } else {
                    Image::from_icon_name("application-x-executable")
                };
                img.set_pixel_size(24);
                let txt_col = GtkBox::new(Orientation::Vertical, 1);
                txt_col.set_hexpand(true);
                let nl = Label::new(Some(&app.name()));
                nl.add_css_class("sf-dir-name");
                nl.set_halign(Align::Start);
                nl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                txt_col.append(&nl);
                if let Some(desc) = app.description() {
                    let dl = Label::new(Some(&desc));
                    dl.add_css_class("sf-muted");
                    dl.set_halign(Align::Start);
                    dl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    txt_col.append(&dl);
                }
                inner.append(&img);
                inner.append(&txt_col);
                btn.set_child(Some(&inner));

                let sel_c = Rc::clone(&sel);
                let rbs = Rc::clone(&row_btns);
                let aid_c = aid.clone();
                let app_c = app.clone();
                btn.connect_clicked(move |_| {
                    *sel_c.borrow_mut() = Some(app_c.clone());
                    for (id, b) in rbs.borrow().iter() {
                        if id == &aid_c {
                            b.add_css_class("sf-app-row-selected");
                        } else {
                            b.remove_css_class("sf-app-row-selected");
                        }
                    }
                });

                // Double-click launches immediately
                let dbl = gtk4::GestureClick::new();
                let w2 = win_ref.clone();
                let p2 = p_ref.clone();
                let app2 = app.clone();
                let cb2 = Rc::clone(&cb_app);
                let cd2 = cd.clone();
                let t2 = Rc::clone(&toast);
                dbl.connect_pressed(move |_, n_press, _, _| {
                    if n_press == 2 {
                        if cd2.is_active() {
                            if let Err(e) = set_default_app_for_path(&p2, &app2) {
                                t2(&e);
                            }
                        }
                        w2.close();
                        cb2(&p2, &app2);
                    }
                });
                btn.add_controller(dbl);

                lb.append(&btn);
                row_btns.borrow_mut().push((aid, btn));
            }
        })
    };

    rebuild_list();
    {
        let rl = Rc::clone(&rebuild_list);
        filter_entry.connect_changed(move |_| rl());
    }
    {
        let rl = Rc::clone(&rebuild_list);
        chk_all.connect_toggled(move |_| rl());
    }

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let btn_open = Button::with_label("Abrir");
    btn_open.add_css_class("sf-primary-btn");
    {
        let w = modal.window.clone();
        let p = target_path.clone();
        let sel = Rc::clone(&selected_app);
        let ce = custom_entry.clone();
        let cd = chk_default.clone();
        let cb_a = Rc::clone(&on_open_app);
        let cb_c = Rc::clone(&on_open_cmd);
        let t = Rc::clone(&on_toast);
        btn_open.connect_clicked(move |_| {
            let cmd = ce.text().trim().to_string();
            if !cmd.is_empty() {
                w.close();
                cb_c(&p, &cmd);
                return;
            }
            if let Some(app) = sel.borrow().clone() {
                if cd.is_active() {
                    if let Err(e) = set_default_app_for_path(&p, &app) {
                        t(&e);
                    }
                }
                w.close();
                cb_a(&p, &app);
            } else {
                t("Selecione um aplicativo ou digite um comando.");
            }
        });
    }
    {
        let bo = btn_open.clone();
        custom_entry.connect_activate(move |_| bo.emit_clicked());
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_open);
    modal.window.present();
    filter_entry.grab_focus();
}

// ============================================================================
// 5. Run Executable / Non-Executable AppImage / Script Modal
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecChoice {
    RunAppImage { remember_auto: bool },
    IntegrateAppImage,
    RunDirect,
    RunInTerminal,
    OpenAsText,
    OpenWith,
}

pub fn show_run_executable_dialog(
    parent: &impl IsA<Window>,
    entry: &FileEntry,
    kind: ExecKind,
    on_choice: impl Fn(ExecChoice) + 'static,
) {
    let (title, badge, icon_name, desc) = match kind {
        ExecKind::AppImage { executable: false } => (
            "Executar AppImage",
            "APPIMAGE",
            "application-x-executable",
            format!(
                "'{}' ({}) é um pacote AppImage sem permissão de execução (+x). Deseja marcar como executável e abrir diretamente?",
                entry.name,
                human_size(entry.size)
            ),
        ),
        ExecKind::Script { .. } => (
            "Executar Script",
            "SCRIPT",
            "text-x-script",
            format!(
                "'{}' ({}) é um script executável. Como você deseja abri-lo?",
                entry.name,
                human_size(entry.size)
            ),
        ),
        _ => (
            "Executar Programa",
            "BINÁRIO",
            "application-x-executable",
            format!(
                "'{}' ({}) é um executável nativo Linux. Deseja executá-lo agora?",
                entry.name,
                human_size(entry.size)
            ),
        ),
    };

    let modal = ModalShell::new(
        parent,
        title,
        Some(&entry.path.display().to_string()),
        &themed_icon(icon_name),
        Some((badge, false)),
        480,
        false,
    );

    let info = GtkBox::new(Orientation::Vertical, 8);
    info.add_css_class("sf-info-card");
    let dl = Label::new(Some(&desc));
    dl.set_wrap(true);
    dl.set_halign(Align::Start);
    info.append(&dl);
    modal.body.append(&info);

    let cb = Rc::new(on_choice);
    let chk_auto = CheckButton::with_label("Sempre marcar AppImages como executáveis automaticamente");
    if matches!(kind, ExecKind::AppImage { executable: false }) {
        modal.body.append(&chk_auto);
    }

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    match kind {
        ExecKind::AppImage { executable: false } => {
            let btn_ow = Button::with_label("Abrir com...");
            btn_ow.add_css_class("sf-tool-btn");
            let w1 = modal.window.clone();
            let cb1 = Rc::clone(&cb);
            btn_ow.connect_clicked(move |_| {
                w1.close();
                cb1(ExecChoice::OpenWith);
            });
            modal.footer.append(&btn_ow);

            let btn_int = Button::with_label("Integrar no Soberano");
            btn_int.add_css_class("sf-tool-btn");
            btn_int.set_tooltip_text(Some(
                "Extrai ícone e .desktop com segurança e adiciona ao launcher pelo Soberano Update",
            ));
            let w_int = modal.window.clone();
            let cb_int = Rc::clone(&cb);
            btn_int.connect_clicked(move |_| {
                w_int.close();
                cb_int(ExecChoice::IntegrateAppImage);
            });
            modal.footer.append(&btn_int);
            modal.footer.append(&spacer());
            modal.footer.append(&btn_cancel);

            let btn_run = Button::with_label("Tornar executável e abrir");
            btn_run.add_css_class("sf-primary-btn");
            let w2 = modal.window.clone();
            let cb2 = Rc::clone(&cb);
            let ca = chk_auto.clone();
            btn_run.connect_clicked(move |_| {
                let rem = ca.is_active();
                w2.close();
                cb2(ExecChoice::RunAppImage { remember_auto: rem });
            });
            modal.footer.append(&btn_run);
        }
        ExecKind::Script { .. } => {
            let btn_txt = Button::with_label("Abrir como texto");
            btn_txt.add_css_class("sf-tool-btn");
            let w1 = modal.window.clone();
            let cb1 = Rc::clone(&cb);
            btn_txt.connect_clicked(move |_| {
                w1.close();
                cb1(ExecChoice::OpenAsText);
            });
            modal.footer.append(&btn_txt);
            modal.footer.append(&spacer());
            modal.footer.append(&btn_cancel);

            let btn_term = Button::with_label("No Terminal");
            btn_term.add_css_class("sf-tool-btn");
            let w2 = modal.window.clone();
            let cb2 = Rc::clone(&cb);
            btn_term.connect_clicked(move |_| {
                w2.close();
                cb2(ExecChoice::RunInTerminal);
            });
            modal.footer.append(&btn_term);

            let btn_run = Button::with_label("Executar");
            btn_run.add_css_class("sf-primary-btn");
            let w3 = modal.window.clone();
            let cb3 = Rc::clone(&cb);
            btn_run.connect_clicked(move |_| {
                w3.close();
                cb3(ExecChoice::RunDirect);
            });
            modal.footer.append(&btn_run);
        }
        _ => {
            modal.footer.append(&spacer());
            modal.footer.append(&btn_cancel);

            let btn_term = Button::with_label("No Terminal");
            btn_term.add_css_class("sf-tool-btn");
            let w2 = modal.window.clone();
            let cb2 = Rc::clone(&cb);
            btn_term.connect_clicked(move |_| {
                w2.close();
                cb2(ExecChoice::RunInTerminal);
            });
            modal.footer.append(&btn_term);

            let btn_run = Button::with_label("Executar");
            btn_run.add_css_class("sf-primary-btn");
            let w3 = modal.window.clone();
            let cb3 = Rc::clone(&cb);
            btn_run.connect_clicked(move |_| {
                w3.close();
                cb3(ExecChoice::RunDirect);
            });
            modal.footer.append(&btn_run);
        }
    }

    modal.window.present();
}

// ============================================================================
// 6. Live-Validated Input Dialog (Rename / New Folder / New File)
// ============================================================================

pub fn show_input_dialog(
    parent: &impl IsA<Window>,
    title: &str,
    icon_name: &str,
    parent_dir: &Path,
    placeholder: &str,
    initial: &str,
    confirm_label: &str,
    select_stem_only: bool,
    on_submit: impl Fn(String) + 'static,
) {
    let modal = ModalShell::new(
        parent,
        title,
        Some(&parent_dir.display().to_string()),
        &themed_icon(icon_name),
        None,
        440,
        false,
    );

    let card = section_card(None);
    let entry = Entry::new();
    entry.add_css_class("sf-input");
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(initial);

    let hint = Label::new(None);
    hint.add_css_class("sf-warn-text");
    hint.set_halign(Align::Start);
    hint.set_visible(false);

    card.append(&entry);
    card.append(&hint);
    modal.body.append(&card);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let btn_ok = Button::with_label(confirm_label);
    btn_ok.add_css_class("sf-primary-btn");

    let parent_owned = parent_dir.to_path_buf();
    let initial_owned = initial.to_string();
    let validate_now: Rc<dyn Fn(&str) -> bool> = {
        let hl = hint.clone();
        let ok_b = btn_ok.clone();
        let pdir = parent_owned.clone();
        let orig = initial_owned.clone();
        Rc::new(move |raw: &str| {
            let err = match validate_entry_name(raw) {
                Err(e) => Some(e),
                Ok(clean) => {
                    if clean != orig && fs::symlink_metadata(pdir.join(clean)).is_ok() {
                        Some(format!("Já existe um item chamado '{clean}' nesta pasta."))
                    } else {
                        None
                    }
                }
            };
            match err {
                Some(msg) => {
                    hl.set_text(&msg);
                    hl.set_visible(true);
                    ok_b.set_sensitive(false);
                    false
                }
                None => {
                    hl.set_visible(false);
                    ok_b.set_sensitive(true);
                    true
                }
            }
        })
    };

    if initial.is_empty() {
        btn_ok.set_sensitive(false);
    } else {
        validate_now(initial);
    }

    {
        let vn = Rc::clone(&validate_now);
        entry.connect_changed(move |e| {
            vn(e.text().as_str());
        });
    }

    let cb = Rc::new(on_submit);
    {
        let w = modal.window.clone();
        let e = entry.clone();
        let f = Rc::clone(&cb);
        let vn = Rc::clone(&validate_now);
        btn_ok.connect_clicked(move |_| {
            let txt = e.text().to_string();
            if vn(&txt) {
                w.close();
                f(txt);
            }
        });
    }
    {
        let w = modal.window.clone();
        let f = Rc::clone(&cb);
        let vn = Rc::clone(&validate_now);
        entry.connect_activate(move |e| {
            let txt = e.text().to_string();
            if vn(&txt) {
                w.close();
                f(txt);
            }
        });
    }

    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_ok);
    modal.window.present();
    entry.grab_focus();

    if select_stem_only && !initial.is_empty() {
        let stem_chars = stem_char_len(initial);
        entry.select_region(0, stem_chars as i32);
    } else {
        entry.select_region(0, -1);
    }
}

pub(crate) fn stem_char_len(name: &str) -> usize {
    let lower = name.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.zst", ".tar.xz", ".tar.bz2"] {
        if lower.ends_with(compound) && name.len() > compound.len() {
            return name[..name.len() - compound.len()].chars().count();
        }
    }
    if let Some(dot) = name.rfind('.') {
        if dot > 0 && dot + 1 < name.len() {
            return name[..dot].chars().count();
        }
    }
    name.chars().count()
}

// ============================================================================
// 7. Permanent Delete Confirmation (Item Preview + Safe Trash Alternative)
// ============================================================================

pub fn show_delete_confirm_dialog(
    parent: &impl IsA<Window>,
    paths: &[PathBuf],
    on_trash: impl Fn() + 'static,
    on_delete: impl Fn() + 'static,
) {
    let count = paths.len();
    let badge = format!("{count} ITEM(NS)");
    let modal = ModalShell::new(
        parent,
        "Excluir Permanentemente",
        Some("Esta ação ignora a Lixeira e não pode ser desfeita"),
        &themed_icon("dialog-warning-symbolic"),
        Some((&badge, true)),
        460,
        true,
    );

    let list_card = section_card(Some("ITENS MARCADOS PARA EXCLUSÃO"));
    let preview_max = 7;
    for p in paths.iter().take(preview_max) {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("—");
        let l = Label::new(Some(&format!("•  {name}")));
        l.add_css_class("sf-mono");
        l.set_halign(Align::Start);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        list_card.append(&l);
    }
    if count > preview_max {
        let more = Label::new(Some(&format!("... e mais {} item(ns)", count - preview_max)));
        more.add_css_class("sf-muted");
        more.set_halign(Align::Start);
        list_card.append(&more);
    }
    modal.body.append(&list_card);

    let warn = GtkBox::new(Orientation::Vertical, 4);
    warn.add_css_class("sf-danger-card");
    let wl = Label::new(Some(
        "Os arquivos serão removidos imediatamente do sistema de arquivos. Links simbólicos nunca removem o destino.",
    ));
    wl.set_wrap(true);
    wl.set_halign(Align::Start);
    warn.append(&wl);
    modal.body.append(&warn);

    let btn_trash = Button::with_label("Enviar para Lixeira");
    btn_trash.add_css_class("sf-tool-btn");
    let w_tr = modal.window.clone();
    btn_trash.connect_clicked(move |_| {
        w_tr.close();
        on_trash();
    });

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let w_c = modal.window.clone();
    btn_cancel.connect_clicked(move |_| w_c.close());

    let btn_del = Button::with_label("Excluir de vez");
    btn_del.add_css_class("sf-danger-btn");
    let w_d = modal.window.clone();
    btn_del.connect_clicked(move |_| {
        w_d.close();
        on_delete();
    });

    modal.footer.append(&btn_trash);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_cancel);
    modal.footer.append(&btn_del);

    modal.window.present();
    btn_cancel.grab_focus();
}

// (Compactação Pro AES-256 vive em `security_dialogs::show_compress_pro_dialog`)

// ============================================================================
// 9. File Transfer Conflict Resolution Dialog
// ============================================================================

pub fn show_conflict_dialog(
    parent: &impl IsA<Window>,
    conflicts: &[(PathBuf, PathBuf)],
    is_move: bool,
    on_policy: impl Fn(ConflictPolicy) + 'static,
) {
    let total = conflicts.len();
    let badge = format!("{total} CONFLITO(S)");
    let modal = ModalShell::new(
        parent,
        if is_move {
            "Conflito ao Mover"
        } else {
            "Conflito ao Copiar"
        },
        Some("Um ou mais arquivos já existem na pasta de destino"),
        &themed_icon("dialog-question-symbolic"),
        Some((&badge, false)),
        520,
        false,
    );

    if let Some((src, dst)) = conflicts.first() {
        let name = dst
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Arquivo");
        let cmp_row = GtkBox::new(Orientation::Horizontal, 10);
        cmp_row.set_homogeneous(true);

        for (title, path) in [("ORIGEM (NOVO)", src), ("DESTINO (EXISTENTE)", dst)] {
            let card = section_card(Some(title));
            let nl = Label::new(Some(name));
            nl.add_css_class("sf-dir-name");
            nl.set_halign(Align::Start);
            nl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            card.append(&nl);

            let (sz, mt) = FileEntry::from_path(path.clone())
                .map(|e| {
                    (
                        if e.is_dir {
                            "Pasta".to_string()
                        } else {
                            human_size(e.size)
                        },
                        format_mtime(e.modified_secs),
                    )
                })
                .unwrap_or_else(|| ("—".to_string(), "—".to_string()));
            let sl = Label::new(Some(&format!("Tamanho: {sz}")));
            sl.add_css_class("sf-muted");
            sl.add_css_class("sf-mono");
            sl.set_halign(Align::Start);
            let ml = Label::new(Some(&format!("Modificado: {mt}")));
            ml.add_css_class("sf-muted");
            ml.set_halign(Align::Start);
            card.append(&sl);
            card.append(&ml);
            cmp_row.append(&card);
        }
        modal.body.append(&cmp_row);
    }

    if total > 1 {
        let note = Label::new(Some(&format!(
            "A ação escolhida será aplicada a todos os {total} itens em conflito."
        )));
        note.add_css_class("sf-muted");
        note.set_halign(Align::Start);
        modal.body.append(&note);
    }

    let cb = Rc::new(on_policy);

    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("sf-tool-btn");
    let wc = modal.window.clone();
    btn_cancel.connect_clicked(move |_| wc.close());

    let btn_skip = Button::with_label("Pular");
    btn_skip.add_css_class("sf-tool-btn");
    let ws = modal.window.clone();
    let cbs = Rc::clone(&cb);
    btn_skip.connect_clicked(move |_| {
        ws.close();
        cbs(ConflictPolicy::Skip);
    });

    let btn_over = Button::with_label("Substituir");
    btn_over.add_css_class("sf-danger-btn");
    let wo = modal.window.clone();
    let cbo = Rc::clone(&cb);
    btn_over.connect_clicked(move |_| {
        wo.close();
        cbo(ConflictPolicy::Overwrite);
    });

    let btn_ren = Button::with_label("Renomear (seguro)");
    btn_ren.add_css_class("sf-primary-btn");
    let wr = modal.window.clone();
    let cbr = Rc::clone(&cb);
    btn_ren.connect_clicked(move |_| {
        wr.close();
        cbr(ConflictPolicy::AutoRename);
    });

    modal.footer.append(&btn_cancel);
    modal.footer.append(&spacer());
    modal.footer.append(&btn_skip);
    modal.footer.append(&btn_over);
    modal.footer.append(&btn_ren);

    modal.window.present();
    btn_ren.grab_focus();
}

// ============================================================================
// 10. Preferences (`Ctrl+,`) & Keyboard Shortcuts (`F1`)
// ============================================================================

pub fn show_preferences_dialog(
    parent: &impl IsA<Window>,
    cfg: &Rc<RefCell<FilesConfig>>,
    on_changed: impl Fn() + 'static,
) {
    let modal = ModalShell::new(
        parent,
        "Preferências — Soberano Files",
        Some("Comportamento, execução de AppImages, conflitos e aparência"),
        &themed_icon("preferences-system-symbolic"),
        Some(("CONFIG", false)),
        500,
        false,
    );

    let on_changed = Rc::new(on_changed);

    // Tab 1: Comportamento
    let tab_beh = GtkBox::new(Orientation::Vertical, 10);
    let nav_card = section_card(Some("LISTAGEM E NAVEGAÇÃO"));

    let chk_dirs = CheckButton::with_label("Manter pastas sempre no topo da lista");
    chk_dirs.set_active(cfg.borrow().dirs_first);
    {
        let c = Rc::clone(cfg);
        let ch = Rc::clone(&on_changed);
        chk_dirs.connect_toggled(move |b| {
            c.borrow_mut().dirs_first = b.is_active();
            let _ = c.borrow().save();
            ch();
        });
    }

    let chk_hid = CheckButton::with_label("Mostrar arquivos e pastas ocultas (.*)");
    chk_hid.set_active(cfg.borrow().show_hidden);
    {
        let c = Rc::clone(cfg);
        let ch = Rc::clone(&on_changed);
        chk_hid.connect_toggled(move |b| {
            c.borrow_mut().show_hidden = b.is_active();
            let _ = c.borrow().save();
            ch();
        });
    }
    nav_card.append(&chk_dirs);
    nav_card.append(&chk_hid);
    tab_beh.append(&nav_card);

    let term_card = section_card(Some("TERMINAL INTEGRADO (F4)"));
    let term_entry = Entry::new();
    term_entry.add_css_class("sf-input");
    term_entry.set_text(&cfg.borrow().terminal_cmd);
    let detected = detect_terminal("");
    term_entry.set_placeholder_text(Some(&format!("Automático (detectado: {detected})")));
    {
        let c = Rc::clone(cfg);
        term_entry.connect_changed(move |e| {
            c.borrow_mut().terminal_cmd = e.text().trim().to_string();
            let _ = c.borrow().save();
        });
    }
    term_card.append(&term_entry);
    tab_beh.append(&term_card);

    // Tab 2: Execução & Segurança
    let tab_exec = GtkBox::new(Orientation::Vertical, 10);
    let run_card = section_card(Some("APPIMAGE & CONFLITOS"));

    let chk_appimg = CheckButton::with_label(
        "Marcar .AppImage como executável (+x) automaticamente ao abrir",
    );
    chk_appimg.set_active(cfg.borrow().auto_exec_appimage);
    {
        let c = Rc::clone(cfg);
        chk_appimg.connect_toggled(move |b| {
            c.borrow_mut().auto_exec_appimage = b.is_active();
            let _ = c.borrow().save();
        });
    }

    let chk_conf = CheckButton::with_label(
        "Perguntar o que fazer quando houver conflito ao copiar ou mover",
    );
    chk_conf.set_active(cfg.borrow().confirm_conflict);
    {
        let c = Rc::clone(cfg);
        chk_conf.connect_toggled(move |b| {
            c.borrow_mut().confirm_conflict = b.is_active();
            let _ = c.borrow().save();
        });
    }
    run_card.append(&chk_appimg);
    run_card.append(&chk_conf);
    tab_exec.append(&run_card);

    let thumb_card = section_card(Some("MINIATURAS NA GRADE (CTRL+2)"));
    let th_row = GtkBox::new(Orientation::Horizontal, 8);
    let th_lbl = Label::new(Some("Tamanho das miniaturas (aplicado em novas janelas)"));
    th_lbl.add_css_class("sf-muted");
    th_lbl.set_hexpand(true);
    th_lbl.set_halign(Align::Start);
    let th_val = Label::new(Some(&format!("{} px", cfg.borrow().thumb_size)));
    th_val.add_css_class("sf-pill");
    th_row.append(&th_lbl);
    th_row.append(&th_val);
    let th_scale = Scale::with_range(Orientation::Horizontal, 48.0, 192.0, 8.0);
    th_scale.set_draw_value(false);
    th_scale.set_value(cfg.borrow().thumb_size as f64);
    {
        let c = Rc::clone(cfg);
        let tv = th_val.clone();
        th_scale.connect_value_changed(move |s| {
            let v = s.value().round() as u16;
            c.borrow_mut().thumb_size = v;
            let _ = c.borrow().save();
            tv.set_text(&format!("{v} px"));
        });
    }
    thumb_card.append(&th_row);
    thumb_card.append(&th_scale);
    tab_exec.append(&thumb_card);

    // Tab 3: Visual & Motor de Temas
    let tab_vis = GtkBox::new(Orientation::Vertical, 10);
    let theme_card = section_card(Some("INTEGRAÇÃO COM O MOTOR DE TEMAS SOBERANO"));
    let st = soberano_theme_style::ThemeUiStyle::active();
    let cur_cfg = cfg.borrow().clone();
    let (rt1, _) = kv_text_row("Tema ativo", &format!("#{} — {}", st.theme_id, st.display_name), false);
    let (rt2, _) = kv_text_row("Layout atual", cur_cfg.layout.label(), false);
    let (rt3, _) = kv_text_row("Material", cur_cfg.material.label(), false);
    let (rt4, _) = kv_text_row("Opacidade", &format!("{}%", cur_cfg.surface_opacity), true);
    theme_card.append(&rt1);
    theme_card.append(&rt2);
    theme_card.append(&rt3);
    theme_card.append(&rt4);

    let btn_studio = Button::with_label("Abrir Galeria Visual no Soberano Studio");
    btn_studio.add_css_class("sf-primary-btn");
    btn_studio.set_halign(Align::Start);
    let w_st = modal.window.clone();
    btn_studio.connect_clicked(move |_| {
        w_st.close();
        let studio_bin = home_dir().join("dotfiles/scripts/soberano-theme-rs");
        let _ = std::process::Command::new("setsid")
            .arg("-f")
            .arg(studio_bin)
            .args(["ferramentas", "--tool", "files"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    });
    theme_card.append(&btn_studio);
    tab_vis.append(&theme_card);

    let (seg_bar, stack) = segmented_tabs(&[
        ("beh", "Geral", tab_beh.upcast_ref()),
        ("exec", "Execução", tab_exec.upcast_ref()),
        ("vis", "Aparência", tab_vis.upcast_ref()),
    ]);
    modal.body.append(&seg_bar);
    modal.body.append(&stack);

    let btn_close = Button::with_label("Concluir");
    btn_close.add_css_class("sf-primary-btn");
    let w_cl = modal.window.clone();
    btn_close.connect_clicked(move |_| w_cl.close());
    modal.footer.append(&spacer());
    modal.footer.append(&btn_close);

    modal.window.present();
}

pub fn show_shortcuts_dialog(parent: &impl IsA<Window>) {
    let modal = ModalShell::new(
        parent,
        "Atalhos de Teclado",
        Some("Navegação rápida e produtividade no Soberano Files"),
        &themed_icon("preferences-desktop-keyboard-shortcuts-symbolic"),
        Some(("F1", false)),
        580,
        false,
    );

    let cols = GtkBox::new(Orientation::Horizontal, 12);
    cols.set_homogeneous(true);

    let left_col = GtkBox::new(Orientation::Vertical, 10);
    let right_col = GtkBox::new(Orientation::Vertical, 10);

    let groups_left: [(&str, &[(&str, &str)]); 2] = [
        (
            "NAVEGAÇÃO",
            &[
                ("Alt+← / Alt+→", "Voltar / Avançar"),
                ("Alt+↑ / Backspace", "Pasta acima"),
                ("Ctrl+L", "Editar barra de caminho"),
                ("Ctrl+F", "Filtrar / Buscar"),
                ("Ctrl+D", "Fixar nos Favoritos"),
                ("F5", "Atualizar pasta e discos"),
            ],
        ),
        (
            "ABAS & PAINÉIS",
            &[
                ("Ctrl+T / Ctrl+W", "Nova aba / Fechar aba"),
                ("F3", "Alternar Painel Duplo"),
                ("Tab", "Alternar foco entre painéis"),
                ("Espaço", "Preview Rápido (Quick Look)"),
                ("F9", "Mostrar/Ocultar barra lateral"),
                ("F4", "Abrir Terminal na pasta"),
            ],
        ),
    ];

    let groups_right: [(&str, &[(&str, &str)]); 2] = [
        (
            "ARQUIVOS & SEGURANÇA",
            &[
                ("Enter / 2× Clique", "Abrir / AppImage / Cofre"),
                ("F2 / Shift+F2", "Renomear / Em Lote"),
                ("Ctrl+Shift+N", "Nova pasta"),
                ("Ctrl+C / X / V", "Copiar / Recortar / Colar"),
                ("Ctrl+Z", "Desfazer movimentação"),
                ("Del / Shift+Del", "Lixeira / Excluir de vez"),
            ],
        ),
        (
            "FERRAMENTAS & SUB-JANELAS",
            &[
                ("Ctrl+Shift+F", "Busca Avançada & Conteúdo"),
                ("Ctrl+U", "Analisar Espaço em Disco"),
                ("Ctrl+K", "Conectar ao Servidor"),
                ("Alt+Enter", "Propriedades & Permissões"),
                ("Ctrl+,", "Preferências"),
                ("F1", "Esta lista de atalhos"),
            ],
        ),
    ];

    let fill_col = |target: &GtkBox, groups: &[(&str, &[(&str, &str)])]| {
        for (gtitle, items) in groups {
            let card = section_card(Some(gtitle));
            for (keys, desc) in *items {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let kl = Label::new(Some(keys));
                kl.add_css_class("sf-keycap");
                kl.set_halign(Align::Start);
                let dl = Label::new(Some(desc));
                dl.add_css_class("sf-muted");
                dl.set_halign(Align::End);
                dl.set_hexpand(true);
                row.append(&kl);
                row.append(&dl);
                card.append(&row);
            }
            target.append(&card);
        }
    };

    fill_col(&left_col, &groups_left);
    fill_col(&right_col, &groups_right);
    cols.append(&left_col);
    cols.append(&right_col);
    modal.body.append(&cols);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("sf-primary-btn");
    let w = modal.window.clone();
    btn_close.connect_clicked(move |_| w.close());
    modal.footer.append(&spacer());
    modal.footer.append(&btn_close);

    modal.window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stem_char_len_handles_compound_and_utf8_extensions() {
        assert_eq!(stem_char_len("relatório.pdf"), "relatório".chars().count());
        assert_eq!(stem_char_len("backup.tar.zst"), "backup".chars().count());
        assert_eq!(stem_char_len("Soberano-Studio.AppImage"), "Soberano-Studio".chars().count());
        assert_eq!(stem_char_len(".bashrc"), ".bashrc".chars().count());
        assert_eq!(stem_char_len("README"), "README".chars().count());
    }
}
