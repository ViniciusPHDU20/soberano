//! Soberano Welcome (`soberano-welcome-rs`)
//! Interactive multi-page presentation & onboarding guide for Soberano
//! (Desktop Wayland em Rust), illustrated by the FreeBSD Beastie mascot,
//! with full folder architecture guide and zero-overhead startup toggle.

mod config;
mod pages;
mod style;

use config::{config_path, WelcomeConfig};
use gtk4::gdk;
use gtk4::gdk_pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, ContentFit,
    CssProvider, EventControllerKey, Grid, Label, Orientation, Picture, PolicyType, ProgressBar,
    ScrolledWindow, Stack, StackTransitionType, WindowHandle,
};
use pages::{ActionCmd, PageBody, WelcomePage, PAGES, PAGE_COUNT};
use std::cell::RefCell;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{self, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

const APP_ID: &str = "org.soberano.welcome";

fn print_help() {
    println!(
        "soberano-welcome-rs {} — Apresentação interativa do Soberano (Desktop Wayland em Rust)\n\
         \n\
         Uso:\n\
           soberano-welcome-rs                   Abre a apresentação do Soberano\n\
           soberano-welcome-rs --autostart       Abre apenas se 'show_on_startup = true' (sai em <1ms se desativado)\n\
           soberano-welcome-rs --page <1..{}>    Abre diretamente em uma página específica\n\
           soberano-welcome-rs --enable-startup  Ativa a abertura automática ao ligar o PC\n\
           soberano-welcome-rs --disable-startup Desativa a abertura automática ao ligar o PC\n\
           soberano-welcome-rs --status          Mostra o estado atual e caminho da configuração\n\
           soberano-welcome-rs -h, --help        Exibe esta ajuda\n\
           soberano-welcome-rs -V, --version     Exibe a versão",
        env!("CARGO_PKG_VERSION"),
        PAGE_COUNT
    );
}

fn dotfiles_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.file_name().and_then(|n| n.to_str()) == Some("scripts") {
                if let Some(root) = parent.parent() {
                    if root.join("assets/welcome").is_dir() {
                        return root.to_path_buf();
                    }
                }
            }
        }
    }
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())).join("dotfiles")
}

fn welcome_asset_path(filename: &str) -> Option<PathBuf> {
    let candidates = [
        dotfiles_dir().join("assets/welcome").join(filename),
        PathBuf::from(env::var("HOME").unwrap_or_default())
            .join("dotfiles/assets/welcome")
            .join(filename),
        PathBuf::from("/usr/share/soberano/welcome").join(filename),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn load_mascot_texture(filename: &str) -> Option<gdk::Texture> {
    let path = welcome_asset_path(filename)?;
    // Decode at 2x HiDPI resolution via gdk-pixbuf per Soberano Craft invariant
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 460, 460, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

fn spawn_detached(program: &str, args: &[&str]) {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
}

fn run_action(cmd: ActionCmd) {
    let root = dotfiles_dir();
    let scripts = root.join("scripts");
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());

    let run_script = |bin: &str, extra: &[&str]| {
        let full = scripts.join(bin);
        if full.is_file() {
            let p = full.to_string_lossy().to_string();
            spawn_detached(&p, extra);
        } else {
            spawn_detached(bin, extra);
        }
    };

    match cmd {
        ActionCmd::OpenStudio => run_script("soberano-theme-rs", &[]),
        ActionCmd::OpenStudioLock => run_script("soberano-theme-rs", &["lock"]),
        ActionCmd::OpenStudioTools => run_script("soberano-theme-rs", &["ferramentas"]),
        ActionCmd::OpenFilesHome => run_script("soberano-files-rs", &[&home]),
        ActionCmd::OpenFilesDotfiles => {
            let d = root.to_string_lossy().to_string();
            run_script("soberano-files-rs", &[&d]);
        }
        ActionCmd::OpenAudio => run_script("soberano-audiod-rs", &["gui"]),
        ActionCmd::OpenKeybinds => run_script("soberano-keybinds-rs", &[]),
        ActionCmd::OpenWallpapers => run_script("wallpaper-picker-rs", &[]),
        ActionCmd::OpenPower => run_script("soberano-power-rs", &[]),
        ActionCmd::OpenHardware => run_script("soberano-hardware-menu-rs", &[]),
        ActionCmd::OpenSysup => run_script("soberano-sysup-rs", &[]),
        ActionCmd::RunDoctorTerminal => {
            let doctor = scripts.join("soberano-doctor.sh");
            let cmdline = format!(
                "bash '{}'; echo ''; read -rp 'Pressione Enter para fechar...' _",
                doctor.display()
            );
            for term in ["kitty", "ghostty", "alacritty", "foot", "wezterm"] {
                if Command::new("which")
                    .arg(term)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    match term {
                        "kitty" => spawn_detached("kitty", &["--title", "Soberano Doctor", "bash", "-lc", &cmdline]),
                        "ghostty" => spawn_detached("ghostty", &["-e", "bash", "-lc", &cmdline]),
                        "alacritty" => spawn_detached("alacritty", &["-e", "bash", "-lc", &cmdline]),
                        "foot" => spawn_detached("foot", &["bash", "-lc", &cmdline]),
                        _ => spawn_detached(term, &["start", "--", "bash", "-lc", &cmdline]),
                    }
                    return;
                }
            }
        }
        ActionCmd::OpenWebsite => {
            spawn_detached("xdg-open", &["https://ia-soberano-games.com.br"]);
        }
    }
}

fn startup_hint_text(enabled: bool) -> &'static str {
    if enabled {
        "Ativado — abre no login (desmarque para não aparecer ao iniciar)"
    } else {
        "Desativado — zero uso de RAM no boot (reabra pelo Soberano Menu ou soberano-welcome)"
    }
}

fn build_slide_widget(page: &WelcomePage) -> GtkBox {
    let slide = GtkBox::new(Orientation::Vertical, 14);
    slide.set_hexpand(true);
    slide.set_vexpand(true);

    // Header
    let hdr = GtkBox::new(Orientation::Vertical, 4);
    let title = Label::new(Some(page.title));
    title.add_css_class("sw-title");
    title.set_halign(Align::Start);
    title.set_wrap(true);

    let sub = Label::new(Some(page.subtitle));
    sub.add_css_class("sw-subtitle");
    sub.set_halign(Align::Start);
    sub.set_xalign(0.0);
    sub.set_wrap(true);
    hdr.append(&title);
    hdr.append(&sub);
    slide.append(&hdr);

    // Two-column stage: Beastie Presenter (left) + Structured Content Deck (right)
    let split = GtkBox::new(Orientation::Horizontal, 20);
    split.set_hexpand(true);
    split.set_vexpand(true);

    // Left: Mascot Presenter + Speech Bubble
    let mascot_col = GtkBox::new(Orientation::Vertical, 0);
    mascot_col.add_css_class("sw-mascot-col");
    mascot_col.set_valign(Align::Start);
    mascot_col.set_hexpand(false);

    let stage_card = GtkBox::new(Orientation::Vertical, 4);
    stage_card.add_css_class("sw-mascot-stage");
    stage_card.set_halign(Align::Fill);

    if let Some(tex) = load_mascot_texture(page.beastie_asset) {
        let pic = Picture::for_paintable(&tex);
        pic.set_content_fit(ContentFit::Contain);
        pic.set_can_shrink(true);
        pic.set_size_request(216, 216);
        pic.set_halign(Align::Center);
        stage_card.append(&pic);
    } else {
        let fallback = Label::new(Some("󰣠"));
        fallback.set_size_request(216, 216);
        fallback.add_css_class("sw-title");
        stage_card.append(&fallback);
    }

    let cap = Label::new(Some(page.beastie_caption));
    cap.add_css_class("sw-mascot-caption");
    cap.set_halign(Align::Center);
    cap.set_wrap(true);
    stage_card.append(&cap);
    mascot_col.append(&stage_card);

    let bubble = GtkBox::new(Orientation::Vertical, 4);
    bubble.add_css_class("sw-speech-bubble");
    let speech = Label::new(Some(page.speech));
    speech.add_css_class("sw-speech-text");
    speech.set_wrap(true);
    speech.set_xalign(0.0);
    speech.set_max_width_chars(30);
    bubble.append(&speech);
    mascot_col.append(&bubble);

    split.append(&mascot_col);

    // Right: Scrollable Structured Deck
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();

    let deck = GtkBox::new(Orientation::Vertical, 12);
    deck.set_hexpand(true);
    deck.set_margin_end(4);

    match page.body {
        PageBody::HeroCards { stats, cards } => {
            let stats_row = GtkBox::new(Orientation::Horizontal, 10);
            stats_row.set_homogeneous(true);
            for s in stats {
                let chip = GtkBox::new(Orientation::Vertical, 2);
                chip.add_css_class("sw-stat-chip");
                let v = Label::new(Some(s.value));
                v.add_css_class("sw-stat-val");
                v.set_halign(Align::Start);
                let l = Label::new(Some(s.label));
                l.add_css_class("sw-stat-lbl");
                l.set_halign(Align::Start);
                l.set_wrap(true);
                chip.append(&v);
                chip.append(&l);
                stats_row.append(&chip);
            }
            deck.append(&stats_row);
            deck.append(&build_cards_grid(cards, 2));
        }
        PageBody::FolderArchitecture { intro, nodes, tip } => {
            let intro_lbl = Label::new(Some(intro));
            intro_lbl.add_css_class("sw-card-title");
            intro_lbl.set_halign(Align::Start);
            deck.append(&intro_lbl);

            let tree_box = GtkBox::new(Orientation::Vertical, 2);
            tree_box.add_css_class("sw-tree-box");
            for node in nodes {
                let row = GtkBox::new(Orientation::Vertical, 2);
                row.add_css_class("sw-tree-row");
                if node.depth > 0 {
                    row.set_margin_start(18);
                }

                let top = GtkBox::new(Orientation::Horizontal, 8);
                let prefix = if node.depth > 0 { "├─ " } else { "󰉋 " };
                let path_lbl = Label::new(Some(&format!("{prefix}{}", node.path)));
                path_lbl.add_css_class("sw-tree-path");
                path_lbl.set_halign(Align::Start);

                let badge = Label::new(Some(node.badge));
                badge.add_css_class("sw-tree-badge");
                badge.set_halign(Align::Start);

                top.append(&path_lbl);
                top.append(&badge);

                let desc = Label::new(Some(node.desc));
                desc.add_css_class("sw-tree-desc");
                desc.set_halign(Align::Start);
                desc.set_xalign(0.0);
                desc.set_wrap(true);
                if node.depth > 0 {
                    desc.set_margin_start(18);
                }

                row.append(&top);
                row.append(&desc);
                tree_box.append(&row);
            }
            deck.append(&tree_box);
            deck.append(&build_tip_bar(tip));
        }
        PageBody::CardsGrid {
            columns,
            cards,
            footer_note,
        } => {
            deck.append(&build_cards_grid(cards, columns));
            if !footer_note.is_empty() {
                deck.append(&build_tip_bar(footer_note));
            }
        }
        PageBody::ShortcutsGrid { items, footer_note } => {
            let grid = Grid::new();
            grid.set_column_spacing(10);
            grid.set_row_spacing(8);
            grid.set_column_homogeneous(true);
            for (idx, item) in items.iter().enumerate() {
                let col = (idx % 2) as i32;
                let row = (idx / 2) as i32;
                let card = GtkBox::new(Orientation::Vertical, 4);
                card.add_css_class("sw-shortcut-row");

                let top = GtkBox::new(Orientation::Horizontal, 8);
                let k = Label::new(Some(item.keys));
                k.add_css_class("sw-keycap");
                k.set_halign(Align::Start);

                let n = Label::new(Some(item.name));
                n.add_css_class("sw-shortcut-name");
                n.set_halign(Align::Start);
                n.set_hexpand(true);

                top.append(&k);
                top.append(&n);

                let d = Label::new(Some(item.desc));
                d.add_css_class("sw-shortcut-desc");
                d.set_halign(Align::Start);
                d.set_xalign(0.0);
                d.set_wrap(true);

                card.append(&top);
                card.append(&d);
                grid.attach(&card, col, row, 1, 1);
            }
            deck.append(&grid);
            if !footer_note.is_empty() {
                deck.append(&build_tip_bar(footer_note));
            }
        }
    }

    // Action buttons row
    if !page.actions.is_empty() {
        let act_row = GtkBox::new(Orientation::Horizontal, 10);
        act_row.set_margin_top(4);
        act_row.set_halign(Align::Start);
        for act in page.actions {
            let btn = Button::new();
            btn.add_css_class("sw-action-btn");
            if act.primary {
                btn.add_css_class("sw-action-primary");
            }
            let inner = GtkBox::new(Orientation::Horizontal, 7);
            let ic = Label::new(Some(act.icon));
            let lb = Label::new(Some(act.label));
            inner.append(&ic);
            inner.append(&lb);
            btn.set_child(Some(&inner));
            let cmd = act.command;
            btn.connect_clicked(move |_| run_action(cmd));
            act_row.append(&btn);
        }
        deck.append(&act_row);
    }

    scroll.set_child(Some(&deck));
    split.append(&scroll);
    slide.append(&split);
    slide
}

fn build_cards_grid(cards: &[pages::InfoCard], columns: u8) -> Grid {
    let cols = columns.max(1) as usize;
    let grid = Grid::new();
    grid.set_column_spacing(11);
    grid.set_row_spacing(9);
    grid.set_column_homogeneous(true);
    for (idx, c) in cards.iter().enumerate() {
        let col = (idx % cols) as i32;
        let row = (idx / cols) as i32;
        let card = GtkBox::new(Orientation::Vertical, 6);
        card.add_css_class("sw-card");
        card.set_hexpand(true);

        let head = GtkBox::new(Orientation::Horizontal, 8);
        let ic = Label::new(Some(c.icon));
        ic.add_css_class("sw-card-icon");
        let t = Label::new(Some(c.title));
        t.add_css_class("sw-card-title");
        t.set_halign(Align::Start);
        t.set_xalign(0.0);
        t.set_wrap(true);
        head.append(&ic);
        head.append(&t);

        let b = Label::new(Some(c.body));
        b.add_css_class("sw-card-body");
        b.set_halign(Align::Start);
        b.set_xalign(0.0);
        b.set_wrap(true);

        card.append(&head);
        card.append(&b);
        grid.attach(&card, col, row, 1, 1);
    }
    grid
}

fn build_tip_bar(text: &str) -> GtkBox {
    let bar = GtkBox::new(Orientation::Horizontal, 8);
    bar.add_css_class("sw-tip-bar");
    let ic = Label::new(Some("󰌵"));
    ic.add_css_class("sw-card-icon");
    ic.set_valign(Align::Start);
    let lbl = Label::new(Some(text));
    lbl.add_css_class("sw-tip-text");
    lbl.set_halign(Align::Start);
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    bar.append(&ic);
    bar.append(&lbl);
    bar
}

fn theme_watch_stamp() -> Vec<(PathBuf, Option<SystemTime>)> {
    let home = PathBuf::from(env::var("HOME").unwrap_or_default());
    let cfg = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let cache = env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));
    let paths = [
        cfg.join("gtk-4.0/colors.css"),
        cfg.join("gtk-4.0/settings.ini"),
        cache.join(soberano_theme_style::ACTIVE_THEME_FILE),
        cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE),
        cache.join(soberano_theme_style::MATUGEN_LIGHT_FILE),
    ];
    paths
        .into_iter()
        .map(|p| {
            let m = fs::metadata(&p).and_then(|m| m.modified()).ok();
            (p, m)
        })
        .collect()
}

fn sync_gtk_settings_ini() {
    let home = PathBuf::from(env::var("HOME").unwrap_or_default());
    let cfg = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let Ok(raw) = fs::read_to_string(cfg.join("gtk-4.0/settings.ini")) else {
        return;
    };
    let Some(settings) = gtk4::Settings::default() else {
        return;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "gtk-icon-theme-name" if !val.is_empty() => {
                settings.set_gtk_icon_theme_name(Some(val));
            }
            "gtk-font-name" if !val.is_empty() => {
                settings.set_gtk_font_name(Some(val));
            }
            "gtk-cursor-theme-name" if !val.is_empty() => {
                settings.set_gtk_cursor_theme_name(Some(val));
            }
            "gtk-application-prefer-dark-theme" => {
                let dark = matches!(val, "1" | "true" | "True" | "TRUE");
                settings.set_gtk_application_prefer_dark_theme(dark);
            }
            _ => {}
        }
    }
}

fn build_ui(app: &Application, start_page: usize) {
    sync_gtk_settings_ini();
    let provider = CssProvider::new();
    provider.load_from_string(&style::build_css());
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    let cfg_state = Rc::new(RefCell::new(WelcomeConfig::load()));
    let current_idx = Rc::new(RefCell::new(start_page.saturating_sub(1).min(PAGE_COUNT - 1)));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano Welcome — Apresentação do Sistema")
        .default_width(1160)
        .default_height(760)
        .decorated(false)
        .resizable(true)
        .build();
    window.add_css_class("sw-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("sw-root");

    let body_row = GtkBox::new(Orientation::Horizontal, 0);
    body_row.set_hexpand(true);
    body_row.set_vexpand(true);

    // -------------------------------------------------------------------------
    // LEFT NAVIGATION RAIL
    // -------------------------------------------------------------------------
    let rail = GtkBox::new(Orientation::Vertical, 4);
    rail.add_css_class("sw-rail");

    let brand = GtkBox::new(Orientation::Vertical, 2);
    brand.add_css_class("sw-brand-badge");
    let bt = Label::new(Some("SOBERANO"));
    bt.add_css_class("sw-brand-title");
    bt.set_halign(Align::Start);
    let bs = Label::new(Some("Desktop Wayland em Rust"));
    bs.add_css_class("sw-brand-sub");
    bs.set_halign(Align::Start);
    brand.append(&bt);
    brand.append(&bs);
    rail.append(&brand);

    let mut nav_buttons: Vec<Button> = Vec::with_capacity(PAGE_COUNT);
    for page in PAGES {
        let btn = Button::new();
        btn.add_css_class("sw-nav-btn");
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let num = Label::new(Some(&format!("{:02}", page.id)));
        num.add_css_class("sw-nav-num");
        let ic = Label::new(Some(page.nav_icon));
        ic.add_css_class("sw-nav-icon");
        let lb = Label::new(Some(page.nav_title));
        lb.add_css_class("sw-nav-label");
        lb.set_halign(Align::Start);
        lb.set_hexpand(true);
        row.append(&num);
        row.append(&ic);
        row.append(&lb);
        btn.set_child(Some(&row));
        rail.append(&btn);
        nav_buttons.push(btn);
    }

    let rail_spacer = GtkBox::new(Orientation::Vertical, 0);
    rail_spacer.set_vexpand(true);
    rail.append(&rail_spacer);

    let prog_wrap = GtkBox::new(Orientation::Vertical, 6);
    prog_wrap.add_css_class("sw-rail-progress-wrap");
    let prog_lbl = Label::new(Some("Página 1 de 9"));
    prog_lbl.add_css_class("sw-rail-progress-lbl");
    prog_lbl.set_halign(Align::Start);
    let prog_bar = ProgressBar::new();
    prog_bar.add_css_class("sw-progress");
    prog_bar.set_fraction(1.0 / PAGE_COUNT as f64);
    prog_wrap.append(&prog_lbl);
    prog_wrap.append(&prog_bar);
    rail.append(&prog_wrap);

    body_row.append(&rail);

    // -------------------------------------------------------------------------
    // RIGHT PRESENTATION STAGE (Draggable Header + Crossfade Stack)
    // -------------------------------------------------------------------------
    let stage_col = GtkBox::new(Orientation::Vertical, 0);
    stage_col.set_hexpand(true);
    stage_col.set_vexpand(true);

    let handle = WindowHandle::new();
    let top_bar = GtkBox::new(Orientation::Horizontal, 10);
    top_bar.set_margin_top(14);
    top_bar.set_margin_start(26);
    top_bar.set_margin_end(20);

    let eyebrow_lbl = Label::new(Some(PAGES[0].eyebrow));
    eyebrow_lbl.add_css_class("sw-eyebrow");
    eyebrow_lbl.set_halign(Align::Start);
    eyebrow_lbl.set_hexpand(true);

    let active_st = soberano_theme_style::ThemeUiStyle::active();
    let theme_lbl = Label::new(Some(&format!("󰏘 {}", active_st.display_name)));
    theme_lbl.add_css_class("sw-tree-badge");
    theme_lbl.set_valign(Align::Center);

    let close_btn = Button::with_label("✕");
    close_btn.add_css_class("sw-close-btn");
    close_btn.set_tooltip_text(Some("Fechar apresentação (Esc)"));
    {
        let w = window.clone();
        close_btn.connect_clicked(move |_| w.close());
    }

    top_bar.append(&eyebrow_lbl);
    top_bar.append(&theme_lbl);
    top_bar.append(&close_btn);
    handle.set_child(Some(&top_bar));
    stage_col.append(&handle);

    let stage_wrap = GtkBox::new(Orientation::Vertical, 0);
    stage_wrap.add_css_class("sw-stage");
    stage_wrap.set_hexpand(true);
    stage_wrap.set_vexpand(true);

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(180);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    for page in PAGES {
        let slide = build_slide_widget(page);
        stack.add_named(&slide, Some(&format!("page-{}", page.id)));
    }
    stage_wrap.append(&stack);
    stage_col.append(&stage_wrap);

    body_row.append(&stage_col);
    root.append(&body_row);

    // -------------------------------------------------------------------------
    // PERSISTENT FOOTER BAR (Autostart Toggle + Dots + Prev/Next)
    // -------------------------------------------------------------------------
    let footer = GtkBox::new(Orientation::Horizontal, 14);
    footer.add_css_class("sw-footer");

    let startup_col = GtkBox::new(Orientation::Vertical, 2);
    startup_col.set_hexpand(true);
    startup_col.set_valign(Align::Center);

    let initial_show = cfg_state.borrow().show_on_startup;
    let startup_check = CheckButton::with_label("Mostrar esta apresentação ao ligar o PC");
    startup_check.add_css_class("sw-startup-check");
    startup_check.set_active(initial_show);

    let startup_hint = Label::new(Some(startup_hint_text(initial_show)));
    startup_hint.add_css_class("sw-startup-hint");
    startup_hint.set_halign(Align::Start);
    startup_hint.set_xalign(0.0);

    {
        let cfg_ref = cfg_state.clone();
        let hint_ref = startup_hint.clone();
        startup_check.connect_toggled(move |cb| {
            let active = cb.is_active();
            hint_ref.set_text(startup_hint_text(active));
            let mut c = cfg_ref.borrow_mut();
            c.show_on_startup = active;
            let _ = c.save();
        });
    }

    startup_col.append(&startup_check);
    startup_col.append(&startup_hint);
    footer.append(&startup_col);

    // Center progress dots
    let dots_box = GtkBox::new(Orientation::Horizontal, 2);
    dots_box.set_valign(Align::Center);
    let mut dot_buttons: Vec<Button> = Vec::with_capacity(PAGE_COUNT);
    for _ in 0..PAGE_COUNT {
        let dot = Button::new();
        dot.add_css_class("sw-dot");
        dots_box.append(&dot);
        dot_buttons.push(dot);
    }
    footer.append(&dots_box);

    // Right Prev / Next controls
    let pager = GtkBox::new(Orientation::Horizontal, 8);
    pager.set_valign(Align::Center);

    let prev_btn = Button::with_label("← Anterior");
    prev_btn.add_css_class("sw-pager-btn");

    let next_btn = Button::with_label("Próximo →");
    next_btn.add_css_class("sw-pager-btn");
    next_btn.add_css_class("sw-pager-next");

    pager.append(&prev_btn);
    pager.append(&next_btn);
    footer.append(&pager);

    root.append(&footer);
    window.set_child(Some(&root));

    // Shared page-switch closure
    let nav_rc = Rc::new(nav_buttons);
    let dots_rc = Rc::new(dot_buttons);

    let go_to_page: Rc<dyn Fn(usize)> = {
        let stack = stack.clone();
        let eyebrow_lbl = eyebrow_lbl.clone();
        let prog_lbl = prog_lbl.clone();
        let prog_bar = prog_bar.clone();
        let prev_btn = prev_btn.clone();
        let next_btn = next_btn.clone();
        let nav_rc = nav_rc.clone();
        let dots_rc = dots_rc.clone();
        let current_idx = current_idx.clone();
        let cfg_state = cfg_state.clone();

        Rc::new(move |idx: usize| {
            let clamped = idx.min(PAGE_COUNT - 1);
            *current_idx.borrow_mut() = clamped;
            let page = &PAGES[clamped];

            stack.set_visible_child_name(&format!("page-{}", page.id));
            eyebrow_lbl.set_text(page.eyebrow);
            prog_lbl.set_text(&format!("Página {} de {}", page.id, PAGE_COUNT));
            prog_bar.set_fraction(page.id as f64 / PAGE_COUNT as f64);

            for (i, b) in nav_rc.iter().enumerate() {
                if i == clamped {
                    b.add_css_class("sw-nav-active");
                } else {
                    b.remove_css_class("sw-nav-active");
                }
            }
            for (i, d) in dots_rc.iter().enumerate() {
                if i == clamped {
                    d.add_css_class("sw-dot-active");
                } else {
                    d.remove_css_class("sw-dot-active");
                }
            }

            prev_btn.set_sensitive(clamped > 0);
            if clamped + 1 >= PAGE_COUNT {
                next_btn.set_label("Concluir ✓");
            } else {
                next_btn.set_label("Próximo →");
            }

            let mut c = cfg_state.borrow_mut();
            if c.last_page != page.id {
                c.last_page = page.id;
                let _ = c.save();
            }
        })
    };

    // Wire left nav buttons & bottom dots
    for i in 0..PAGE_COUNT {
        let go = go_to_page.clone();
        nav_rc[i].connect_clicked(move |_| go(i));
        let go2 = go_to_page.clone();
        dots_rc[i].connect_clicked(move |_| go2(i));
    }

    // Wire Prev / Next
    {
        let cur = current_idx.clone();
        let go = go_to_page.clone();
        prev_btn.connect_clicked(move |_| {
            let idx = *cur.borrow();
            if idx > 0 {
                go(idx - 1);
            }
        });
    }
    {
        let cur = current_idx.clone();
        let go = go_to_page.clone();
        let win = window.clone();
        next_btn.connect_clicked(move |_| {
            let idx = *cur.borrow();
            if idx + 1 >= PAGE_COUNT {
                win.close();
            } else {
                go(idx + 1);
            }
        });
    }

    // Keyboard navigation (Left/Right/PageUp/PageDown/1..8/Esc)
    let key_ctrl = EventControllerKey::new();
    {
        let cur = current_idx.clone();
        let go = go_to_page.clone();
        let win = window.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => {
                    win.close();
                    glib::Propagation::Stop
                }
                gdk::Key::Right | gdk::Key::Page_Down => {
                    let idx = *cur.borrow();
                    if idx + 1 < PAGE_COUNT {
                        go(idx + 1);
                    }
                    glib::Propagation::Stop
                }
                gdk::Key::Left | gdk::Key::Page_Up => {
                    let idx = *cur.borrow();
                    if idx > 0 {
                        go(idx - 1);
                    }
                    glib::Propagation::Stop
                }
                gdk::Key::_1 => { go(0); glib::Propagation::Stop }
                gdk::Key::_2 => { go(1); glib::Propagation::Stop }
                gdk::Key::_3 => { go(2); glib::Propagation::Stop }
                gdk::Key::_4 => { go(3); glib::Propagation::Stop }
                gdk::Key::_5 => { go(4); glib::Propagation::Stop }
                gdk::Key::_6 => { go(5); glib::Propagation::Stop }
                gdk::Key::_7 => { go(6); glib::Propagation::Stop }
                gdk::Key::_8 => { go(7); glib::Propagation::Stop }
                gdk::Key::_9 => { go(8); glib::Propagation::Stop }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_ctrl);

    // Apply initial page
    go_to_page(start_page.saturating_sub(1).min(PAGE_COUNT - 1));

    // Live Matugen + theme hot-reload watcher
    let last_stamp = Rc::new(RefCell::new(theme_watch_stamp()));
    {
        let prov = provider.clone();
        let theme_lbl = theme_lbl.clone();
        let stamp_ref = last_stamp.clone();
        glib::timeout_add_local(Duration::from_millis(900), move || {
            let now = theme_watch_stamp();
            if *stamp_ref.borrow() != now {
                *stamp_ref.borrow_mut() = now;
                sync_gtk_settings_ini();
                prov.load_from_string(&style::build_css());
                let st = soberano_theme_style::ThemeUiStyle::active();
                theme_lbl.set_text(&format!("󰏘 {}", st.display_name));
            }
            glib::ControlFlow::Continue
        });
    }

    window.present();
}

fn main() {
    // Prefer Cairo GSK renderer unless explicitly overridden so software-rendered
    // or low-VRAM sessions never load a heavy Mesa llvmpipe GL/Vulkan context.
    if env::var_os("GSK_RENDERER").is_none() {
        env::set_var("GSK_RENDERER", "cairo");
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let mut autostart = false;
    let mut start_page: usize = 1;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-welcome-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--autostart" => {
                autostart = true;
            }
            "--enable-startup" => {
                let mut cfg = WelcomeConfig::load();
                cfg.show_on_startup = true;
                if let Err(e) = cfg.save() {
                    eprintln!("Erro ao salvar {}: {e}", config_path().display());
                    process::exit(1);
                }
                println!("Soberano Welcome ativado na inicialização ({}).", config_path().display());
                return;
            }
            "--disable-startup" => {
                let mut cfg = WelcomeConfig::load();
                cfg.show_on_startup = false;
                if let Err(e) = cfg.save() {
                    eprintln!("Erro ao salvar {}: {e}", config_path().display());
                    process::exit(1);
                }
                println!("Soberano Welcome desativado na inicialização ({}).", config_path().display());
                return;
            }
            "--status" => {
                let cfg = WelcomeConfig::load();
                let asset_ok = welcome_asset_path("01_welcome.webp").is_some();
                println!("soberano-welcome-rs {}", env!("CARGO_PKG_VERSION"));
                println!("  config: {}", config_path().display());
                println!("  show_on_startup: {}", cfg.show_on_startup);
                println!("  last_page: {}/{}", cfg.last_page, PAGE_COUNT);
                println!("  beastie_assets_found: {}", asset_ok);
                return;
            }
            "--page" => {
                i += 1;
                if let Some(p) = args.get(i).and_then(|s| s.parse::<usize>().ok()) {
                    start_page = p.clamp(1, PAGE_COUNT);
                } else {
                    eprintln!("Uso: soberano-welcome-rs --page <1..{PAGE_COUNT}>");
                    process::exit(2);
                }
            }
            other if other.starts_with("--page=") => {
                if let Ok(p) = other.trim_start_matches("--page=").parse::<usize>() {
                    start_page = p.clamp(1, PAGE_COUNT);
                } else {
                    eprintln!("Valor inválido para --page (use 1..{PAGE_COUNT})");
                    process::exit(2);
                }
            }
            other => {
                eprintln!("Opção desconhecida: {other}");
                print_help();
                process::exit(2);
            }
        }
        i += 1;
    }

    // Fast path: when launched at Hyprland login, exit immediately with zero GTK init if disabled
    if autostart {
        let cfg = WelcomeConfig::load();
        if !cfg.show_on_startup {
            return;
        }
    }

    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| {
        if let Some(win) = app.active_window() {
            win.present();
            return;
        }
        build_ui(app, start_page);
    });
    // Pass empty argv to GTK Application so custom CLI flags (--page, --autostart) are never rejected
    app.run_with_args::<&str>(&[]);
}
