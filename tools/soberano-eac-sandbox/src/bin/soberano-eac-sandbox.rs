use gtk4::prelude::*;
use gtk4::{
    gdk, gio, glib, Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton,
    DropDown, Entry, EventControllerKey, FileDialog, FileFilter, Grid, Label, Orientation,
    PasswordEntry, ScrolledWindow, Separator, Spinner, Stack, Switch, TextView, Window, WrapMode,
};
use soberano_eac_core::model::*;
use soberano_eac_core::probe::{default_config_from_probe, probe_host, resolve_helper_path};
use soberano_eac_core::theme;
use std::cell::RefCell;
use std::env;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP_ID: &str = "org.soberano.eac-sandbox";
const VERSION: &str = env!("CARGO_PKG_VERSION");

enum WorkerMsg {
    Log(String),
    AuditResult(AuditReport),
    Finished { ok: bool, summary: String, refresh: bool },
}

struct ProtectedCheckbox {
    target: ProtectedTarget,
    check: CheckButton,
}

struct UiRefs {
    window: ApplicationWindow,
    stack: Stack,
    nav_buttons: Vec<(String, Button)>,
    probe: Rc<RefCell<HostProbe>>,
    // Header status pills
    pill_kernel: Label,
    pill_sandbox: Label,
    pill_hw: Label,
    // Tab 1 dynamic containers
    preflight_grid: Grid,
    sandbox_summary_box: GtkBox,
    btn_boot_eac: Button,
    btn_setup_eac: Button,
    btn_eac_status: Button,
    btn_fix_nvidia: Button,
    btn_audit_now: Button,
    // Tab 2 form controls
    entry_user: Entry,
    label_user_valid: Label,
    entry_pass: PasswordEntry,
    dd_disk: DropDown,
    disk_parents: Rc<RefCell<Vec<String>>>,
    entry_appimage: Entry,
    label_appimage_hint: Label,
    protected_box: GtkBox,
    protected_checks: Rc<RefCell<Vec<ProtectedCheckbox>>>,
    btn_apply: Button,
    btn_rollback: Button,
    // Tab 3 controls
    label_gpu_info: Label,
    dd_monitor: DropDown,
    monitor_list: Rc<RefCell<Vec<MonitorInfo>>>,
    entry_kb: Entry,
    dd_dialect: DropDown,
    sw_tearing: Switch,
    sw_vrr: Switch,
    cb_gamemode: CheckButton,
    cb_mangohud: CheckButton,
    cb_polkit: CheckButton,
    cb_audio: CheckButton,
    cb_discord: CheckButton,
    // Tab 4 audit & log
    audit_results_box: GtkBox,
    log_view: TextView,
    spinner: Spinner,
    status_label: Label,
    busy: Rc<RefCell<bool>>,
    tx: mpsc::Sender<WorkerMsg>,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first() {
        match first.as_str() {
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("soberano-eac-sandbox {VERSION}");
                return ExitCode::SUCCESS;
            }
            "--hud-keys" | "--keys" => {
                theme::init_fast_gtk_env();
                let app = Application::builder()
                    .application_id("org.soberano.eac-sandbox.hud")
                    .flags(gio::ApplicationFlags::NON_UNIQUE)
                    .build();
                app.connect_activate(build_hud_keys_ui);
                let code = app.run_with_args::<&str>(&[]);
                return ExitCode::from(code.get());
            }
            "--check" | "--status" => {
                let probe = probe_host();
                print_cli_status(&probe);
                return ExitCode::SUCCESS;
            }
            "--json" => {
                let probe = probe_host();
                match serde_json::to_string_pretty(&probe) {
                    Ok(j) => {
                        println!("{j}");
                        return ExitCode::SUCCESS;
                    }
                    Err(e) => {
                        eprintln!("Erro ao serializar JSON: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            other => {
                eprintln!("Opção desconhecida: '{other}'. Use --help.");
                return ExitCode::FAILURE;
            }
        }
    }

    theme::init_fast_gtk_env();
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    let code = app.run_with_args::<&str>(&[]);
    ExitCode::from(code.get())
}

fn print_help() {
    println!(
        "soberano-eac-sandbox {VERSION} — Sandbox isolada para Epic Games AppImage + EAC Linux v2\n\
\n\
Uso:\n\
  soberano-eac-sandbox            Abre a interface gráfica GTK4\n\
  soberano-eac-sandbox --hud-keys Abre o HUD leve de atalhos e ações rápidas (Super+K na sessão isolada)\n\
  soberano-eac-sandbox --check    Exibe diagnóstico de hardware, EAC v2 e sandbox no terminal\n\
  soberano-eac-sandbox --json     Exporta diagnóstico completo em JSON\n\
  soberano-eac-sandbox --version  Exibe a versão\n"
    );
}

fn print_cli_status(probe: &HostProbe) {
    println!("=== Soberano EAC Sandbox {VERSION} ===");
    println!("Sistema  : {} ({})", probe.distro_name, probe.distro_id);
    println!("Kernel   : {}", probe.kernel_release);
    println!(
        "GPU      : {} (driver={})",
        probe.gpu_vendor.label(),
        probe.gpu_driver
    );
    println!("Hyprland : {} | Teclado: {}", probe.hyprland_version_str, probe.kb_layout);
    if let Some(m) = probe.monitors.first() {
        println!("Monitor  : {}", m.display_label());
    }
    println!("\n--- Pré-checagem EAC Linux v2 ---");
    for c in &probe.eac_checks {
        println!("[{:^5}] {:<24} {}", c.status.tag(), c.title, c.detail);
    }
    println!("\n--- Sandbox Isolada ---");
    match &probe.existing_sandbox {
        Some(sb) => {
            println!("Status   : ATIVA (usuário={}, HOME={})", sb.sandbox_user, sb.sandbox_home);
            println!(
                "Origem   : {}",
                if sb.from_state_file {
                    "gerenciada por soberano-eac-sandbox"
                } else {
                    "detectada no sistema (pronta para sincronizar)"
                }
            );
        }
        None => println!("Status   : NÃO CONFIGURADA"),
    }
    println!("Helper   : {}", resolve_helper_path().display());
}

fn build_ui(app: &Application) {
    let active_preset = Rc::new(RefCell::new(theme::load_saved_preset()));
    let css_provider = Rc::new(RefCell::new(theme::apply_theme(*active_preset.borrow(), None)));
    let last_theme_fp = Rc::new(RefCell::new(theme::system_theme_fingerprint()));

    let initial_probe = probe_host();
    let initial_cfg = default_config_from_probe(&initial_probe);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Soberano EAC Sandbox")
        .default_width(1020)
        .default_height(720)
        .build();
    window.add_css_class("eac-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("eac-root");

    // ── Header Bar ──────────────────────────────────────────────────────────
    let header = GtkBox::new(Orientation::Horizontal, 12);
    header.add_css_class("eac-header");

    let title_box = GtkBox::new(Orientation::Vertical, 2);
    let lbl_title = Label::new(Some("Soberano EAC Sandbox"));
    lbl_title.add_css_class("eac-title");
    lbl_title.set_halign(Align::Start);
    let lbl_sub = Label::new(Some(
        "Isolamento dedicado para Epic Games Launcher AppImage + Easy Anti-Cheat Linux v2",
    ));
    lbl_sub.add_css_class("eac-subtitle");
    lbl_sub.set_halign(Align::Start);
    title_box.append(&lbl_title);
    title_box.append(&lbl_sub);
    title_box.set_hexpand(true);

    let pills_box = GtkBox::new(Orientation::Horizontal, 8);
    pills_box.set_valign(Align::Center);
    let pill_kernel = make_pill("...", CheckStatus::Info);
    let pill_sandbox = make_pill("...", CheckStatus::Info);
    let pill_hw = make_pill("...", CheckStatus::Info);

    let theme_labels: Vec<&str> = theme::ThemePreset::ALL.iter().map(|p| p.label()).collect();
    let dd_theme = DropDown::from_strings(&theme_labels);
    dd_theme.set_selected(active_preset.borrow().index());

    let btn_refresh = Button::with_label("Reescanear");
    btn_refresh.add_css_class("eac-secondary");

    pills_box.append(&pill_hw);
    pills_box.append(&pill_sandbox);
    pills_box.append(&pill_kernel);
    pills_box.append(&dd_theme);
    pills_box.append(&btn_refresh);

    header.append(&title_box);
    header.append(&pills_box);
    root.append(&header);

    // ── Navigation Bar ──────────────────────────────────────────────────────
    let nav_bar = GtkBox::new(Orientation::Horizontal, 6);
    nav_bar.add_css_class("eac-nav-strip");

    let stack = Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    let nav_specs = [
        ("overview", "1. Painel & Boot EAC"),
        ("sandbox", "2. Isolamento & Discos"),
        ("session", "3. Sessão & Hardware"),
        ("logs", "4. Auditoria & Log"),
    ];
    let mut nav_buttons = Vec::new();
    for (id, label) in nav_specs {
        let btn = Button::with_label(label);
        btn.add_css_class("eac-nav-btn");
        if id == "overview" {
            btn.add_css_class("active");
        }
        nav_bar.append(&btn);
        nav_buttons.push((id.to_string(), btn));
    }
    root.append(&nav_bar);
    root.append(&Separator::new(Orientation::Horizontal));

    // ── Tab 1: Overview & EAC Boot ──────────────────────────────────────────
    let tab1 = GtkBox::new(Orientation::Vertical, 14);
    set_margins(&tab1, 18);

    let card_eac = make_card("Pré-checagem do Kernel Easy Anti-Cheat Linux v2");
    let eac_hint = Label::new(Some(
        "Verificação instantânea de UEFI, Secure Boot, TPM 2.0, IOMMU e kernel assinado CachyOS EAC.",
    ));
    eac_hint.add_css_class("eac-section-hint");
    eac_hint.set_halign(Align::Start);
    card_eac.append(&eac_hint);

    let preflight_grid = Grid::new();
    preflight_grid.set_row_spacing(8);
    preflight_grid.set_column_spacing(10);
    preflight_grid.set_column_homogeneous(true);
    card_eac.append(&preflight_grid);

    let eac_actions = GtkBox::new(Orientation::Horizontal, 8);
    eac_actions.set_margin_top(6);
    let btn_eac_status = Button::with_label("Auditar EAC (eac-status)");
    btn_eac_status.add_css_class("eac-secondary");
    let btn_fix_nvidia = Button::with_label("Instalar driver NVIDIA 580xx (corrige Xid 109)");
    btn_fix_nvidia.add_css_class("eac-secondary");
    btn_fix_nvidia.set_visible(initial_probe.gpu_vendor == GpuVendor::Nvidia);
    let btn_setup_eac = Button::with_label("Configurar Kernel EAC (terminal)");
    btn_setup_eac.add_css_class("eac-secondary");
    let btn_boot_eac = Button::with_label("Reiniciar no Kernel EAC (1 Boot)");
    btn_boot_eac.add_css_class("eac-primary");
    eac_actions.append(&btn_eac_status);
    eac_actions.append(&btn_fix_nvidia);
    eac_actions.append(&btn_setup_eac);
    eac_actions.append(&btn_boot_eac);
    card_eac.append(&eac_actions);
    tab1.append(&card_eac);

    let card_sb = make_card("Estado da Sandbox Isolada");
    let sandbox_summary_box = GtkBox::new(Orientation::Vertical, 6);
    card_sb.append(&sandbox_summary_box);
    let sb_actions = GtkBox::new(Orientation::Horizontal, 8);
    sb_actions.set_margin_top(6);
    let btn_audit_now = Button::with_label("Auditar Isolamento Agora");
    btn_audit_now.add_css_class("eac-primary");
    let btn_go_config = Button::with_label("Abrir Configuração da Sandbox");
    btn_go_config.add_css_class("eac-secondary");
    sb_actions.append(&btn_audit_now);
    sb_actions.append(&btn_go_config);
    card_sb.append(&sb_actions);
    tab1.append(&card_sb);

    let card_model = make_card("Modelo de Segurança (Honesto)");
    let lbl_model = Label::new(Some(
        "• Isola Epic Games Launcher, Wine/Proton e dados do jogo em um usuário Linux sem privilégios (0 grupos sudo/wheel/storage), com /home/<você>, SSH, chaves e outros discos travados em 0700 (e NTFS em fmask/dmask=0077).\n\
• O kernel EAC Linux v2 do CachyOS só roda quando você escolhe 'Reiniciar no Kernel EAC (1 Boot)' — no próximo reinício o PC volta automaticamente para o seu kernel normal.\n\
• Limite real: durante um boot ativo no kernel EAC, o módulo do kernel opera em ring 0 enquanto aquele boot estiver ativo; por isso esta ferramenta mantém a sessão 100% separada do seu desktop principal e da Steam.",
    ));
    lbl_model.set_wrap(true);
    lbl_model.set_xalign(0.0);
    lbl_model.add_css_class("eac-section-hint");
    card_model.append(&lbl_model);
    tab1.append(&card_model);

    let sc1 = ScrolledWindow::builder().child(&tab1).build();
    stack.add_named(&sc1, Some("overview"));

    // ── Tab 2: Sandbox & Disks ──────────────────────────────────────────────
    let tab2 = GtkBox::new(Orientation::Vertical, 14);
    set_margins(&tab2, 18);

    let card_account = make_card("Conta Isolada, Disco Linux e Epic Games AppImage");
    let form_grid = Grid::new();
    form_grid.set_row_spacing(10);
    form_grid.set_column_spacing(12);

    let entry_user = Entry::new();
    entry_user.set_text(&initial_cfg.sandbox_user);
    entry_user.set_hexpand(true);
    let label_user_valid = Label::new(None);
    label_user_valid.set_halign(Align::Start);
    label_user_valid.add_css_class("eac-section-hint");

    let entry_pass = PasswordEntry::new();
    entry_pass.set_show_peek_icon(true);
    entry_pass.set_hexpand(true);
    entry_pass.set_placeholder_text(Some(if initial_probe.existing_sandbox.is_some() {
        "Opcional — deixe vazio para manter a senha atual"
    } else {
        "Defina uma senha simples para login no greeter"
    }));

    let dd_disk = DropDown::from_strings(&["/var/lib/soberano-eac"]);
    dd_disk.set_hexpand(true);
    let disk_parents = Rc::new(RefCell::new(Vec::<String>::new()));

    let app_row = GtkBox::new(Orientation::Horizontal, 8);
    let entry_appimage = Entry::new();
    entry_appimage.set_text(&initial_cfg.appimage_source);
    entry_appimage.set_hexpand(true);
    entry_appimage.set_placeholder_text(Some(
        "Caminho para EpicGamesLauncher-x86_64.AppImage (ou vazio se já instalado na sandbox)",
    ));
    let btn_pick_appimage = Button::with_label("Escolher .AppImage");
    btn_pick_appimage.add_css_class("eac-secondary");
    app_row.append(&entry_appimage);
    app_row.append(&btn_pick_appimage);

    let label_appimage_hint = Label::new(None);
    label_appimage_hint.set_halign(Align::Start);
    label_appimage_hint.add_css_class("eac-section-hint");

    attach_form_row(&form_grid, 0, "Usuário isolado:", &entry_user);
    form_grid.attach(&label_user_valid, 1, 1, 1, 1);
    attach_form_row(&form_grid, 2, "Senha de login:", &entry_pass);
    attach_form_row(&form_grid, 3, "Disco Linux (ext4/btrfs):", &dd_disk);
    attach_form_row(&form_grid, 4, "Epic AppImage:", &app_row);
    form_grid.attach(&label_appimage_hint, 1, 5, 1, 1);
    card_account.append(&form_grid);
    tab2.append(&card_account);

    let card_protect = make_card("Blindagem de Pastas & Discos (Invisíveis para Epic / EAC)");
    let prot_hint = Label::new(Some(
        "Sua pasta /home pessoal é sempre travada em 0700. Marque os demais discos/pastas que o usuário isolado NÃO pode ver:",
    ));
    prot_hint.set_wrap(true);
    prot_hint.set_xalign(0.0);
    prot_hint.add_css_class("eac-section-hint");
    card_protect.append(&prot_hint);

    let protected_box = GtkBox::new(Orientation::Vertical, 6);
    card_protect.append(&protected_box);
    tab2.append(&card_protect);

    let tab2_actions = GtkBox::new(Orientation::Horizontal, 10);
    let btn_apply = Button::with_label("Aplicar / Atualizar Sandbox");
    btn_apply.add_css_class("eac-primary");
    let btn_rollback = Button::with_label("Reverter Sandbox (Rollback)");
    btn_rollback.add_css_class("eac-danger");
    tab2_actions.append(&btn_apply);
    tab2_actions.append(&btn_rollback);
    tab2.append(&tab2_actions);

    let sc2 = ScrolledWindow::builder().child(&tab2).build();
    stack.add_named(&sc2, Some("sandbox"));

    // ── Tab 3: Session & Hardware ───────────────────────────────────────────
    let tab3 = GtkBox::new(Orientation::Vertical, 14);
    set_margins(&tab3, 18);

    let card_hw = make_card("Hardware & Sessão Hyprland Mínima (Latência Zero)");
    let hw_grid = Grid::new();
    hw_grid.set_row_spacing(10);
    hw_grid.set_column_spacing(12);

    let label_gpu_info = Label::new(None);
    label_gpu_info.set_halign(Align::Start);
    label_gpu_info.set_wrap(true);

    let dd_monitor = DropDown::from_strings(&["Automático (preferred)"]);
    dd_monitor.set_hexpand(true);
    let monitor_list = Rc::new(RefCell::new(Vec::<MonitorInfo>::new()));

    let entry_kb = Entry::new();
    entry_kb.set_text(&initial_cfg.kb_layout);
    entry_kb.set_width_chars(12);

    let dd_dialect = DropDown::from_strings(&[
        "Automático (Lua para Hyprland 0.55+, .conf para anteriores)",
        "Hyprland Native Lua (hyprland.lua)",
        "Hyprland Legado (hyprland.conf)",
    ]);
    dd_dialect.set_selected(0);

    let sw_tearing = Switch::new();
    sw_tearing.set_active(initial_cfg.allow_tearing);
    sw_tearing.set_halign(Align::Start);

    let sw_vrr = Switch::new();
    sw_vrr.set_active(initial_cfg.enable_vrr);
    sw_vrr.set_halign(Align::Start);

    attach_form_row(&hw_grid, 0, "GPU detectada:", &label_gpu_info);
    attach_form_row(&hw_grid, 1, "Monitor primário:", &dd_monitor);
    attach_form_row(&hw_grid, 2, "Layout do teclado:", &entry_kb);
    attach_form_row(&hw_grid, 3, "Sintaxe Hyprland:", &dd_dialect);
    attach_form_row(&hw_grid, 4, "Allow Tearing:", &sw_tearing);
    attach_form_row(&hw_grid, 5, "VRR / Adaptive Sync:", &sw_vrr);
    card_hw.append(&hw_grid);
    tab3.append(&card_hw);

    let card_comp = make_card("Utilitários dentro da Sessão Isolada");
    let cb_gamemode = CheckButton::with_label("GameMode (prioridade CPU/GPU via gamemoderun)");
    cb_gamemode.set_active(initial_cfg.enable_gamemode);
    let cb_mangohud = CheckButton::with_label("MangoHud (overlay de FPS/frametime)");
    cb_mangohud.set_active(initial_cfg.enable_mangohud);
    let cb_polkit = CheckButton::with_label(
        "Agente Polkit gráfico (necessário na 1ª autorização do socket EAC v2)",
    );
    cb_polkit.set_active(initial_cfg.enable_polkit_agent);
    let cb_audio = CheckButton::with_label("Gestor de Áudio (Super+O — Áudio Soberano ou pavucontrol)");
    cb_audio.set_active(initial_cfg.enable_audio_manager);
    let cb_discord = CheckButton::with_label("Discord Isolado (Super+D — config separada na sandbox)");
    cb_discord.set_active(initial_cfg.enable_discord);

    for cb in [&cb_gamemode, &cb_mangohud, &cb_polkit, &cb_audio, &cb_discord] {
        card_comp.append(cb);
    }
    tab3.append(&card_comp);

    let card_keys = make_card("Atalhos & Saída Automática da Sessão Isolada");
    let keys_note = Label::new(Some(
        "Paridade mecânica: ao fechar a Epic Games e o jogo, o runner aguarda ~3s e devolve você automaticamente para o Greeter. A qualquer momento pressione Super + K para abrir o HUD flutuante de atalhos e ações rápidas.",
    ));
    keys_note.set_wrap(true);
    keys_note.set_xalign(0.0);
    keys_note.add_css_class("eac-section-hint");
    card_keys.append(&keys_note);

    let keys_grid = Grid::new();
    keys_grid.set_row_spacing(6);
    keys_grid.set_column_spacing(14);
    let shortcuts = [
        ("Super + K / H / F1", "Abrir HUD flutuante de atalhos e ações rápidas"),
        ("Super + Enter", "Abrir terminal isolado"),
        ("Super + E", "Reabrir Epic Games Launcher"),
        ("Super + D", "Abrir Discord isolado"),
        ("Super + O", "Abrir Gestor de Áudio (Áudio Soberano / pavucontrol)"),
        ("Super + 1..4", "Trocar workspace (1=Jogo, 2=Discord, 3=Áudio, 4=Terminal)"),
        ("Super + Space / F", "Alternar flutuante / Tela cheia"),
        ("Super + Q", "Fechar janela ativa"),
        ("Super + Shift + Q", "Encerrar sessão isolada imediatamente (volta pro login)"),
        ("Super + Ctrl + R", "Reiniciar PC (volta para o kernel Linux normal)"),
    ];
    for (idx, (kbd, desc)) in shortcuts.iter().enumerate() {
        let k = Label::new(Some(kbd));
        k.add_css_class("eac-kbd");
        k.set_halign(Align::Start);
        let d = Label::new(Some(desc));
        d.set_halign(Align::Start);
        d.add_css_class("eac-section-hint");
        keys_grid.attach(&k, 0, idx as i32, 1, 1);
        keys_grid.attach(&d, 1, idx as i32, 1, 1);
    }
    card_keys.append(&keys_grid);

    let btn_preview_hud = Button::with_label("Pré-visualizar HUD de Atalhos (Super+K)");
    btn_preview_hud.add_css_class("eac-secondary");
    btn_preview_hud.set_halign(Align::Start);
    btn_preview_hud.connect_clicked(|_| {
        if let Ok(exe) = env::current_exe() {
            let _ = Command::new(exe).arg("--hud-keys").spawn();
        }
    });
    card_keys.append(&btn_preview_hud);
    tab3.append(&card_keys);

    let sc3 = ScrolledWindow::builder().child(&tab3).build();
    stack.add_named(&sc3, Some("session"));

    // ── Tab 4: Audit & Logs ─────────────────────────────────────────────────
    let tab4 = GtkBox::new(Orientation::Vertical, 12);
    set_margins(&tab4, 18);

    let card_audit = make_card("Resultado da Última Auditoria de Isolamento");
    let audit_results_box = GtkBox::new(Orientation::Vertical, 6);
    let empty_audit = Label::new(Some(
        "Clique em 'Auditar Isolamento Agora' no Painel para testar cada diretório como o usuário isolado.",
    ));
    empty_audit.add_css_class("eac-section-hint");
    empty_audit.set_halign(Align::Start);
    audit_results_box.append(&empty_audit);
    card_audit.append(&audit_results_box);
    tab4.append(&card_audit);

    let card_log = make_card("Log de Execução ao Vivo");
    let log_toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let btn_copy_log = Button::with_label("Copiar Log");
    btn_copy_log.add_css_class("eac-secondary");
    let btn_clear_log = Button::with_label("Limpar");
    btn_clear_log.add_css_class("eac-secondary");
    log_toolbar.append(&btn_copy_log);
    log_toolbar.append(&btn_clear_log);
    card_log.append(&log_toolbar);

    let log_view = TextView::new();
    log_view.set_editable(false);
    log_view.set_cursor_visible(false);
    log_view.set_wrap_mode(WrapMode::WordChar);
    log_view.add_css_class("eac-log");
    let log_scroll = ScrolledWindow::builder()
        .child(&log_view)
        .min_content_height(260)
        .vexpand(true)
        .build();
    card_log.append(&log_scroll);
    card_log.set_vexpand(true);
    tab4.append(&card_log);

    stack.add_named(&tab4, Some("logs"));
    root.append(&stack);

    // ── Bottom Status Strip ─────────────────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.add_css_class("eac-footer");
    let spinner = Spinner::new();
    let status_label = Label::new(Some("Pronto."));
    status_label.set_halign(Align::Start);
    status_label.set_hexpand(true);
    status_label.add_css_class("eac-subtitle");
    let helper_hint = Label::new(Some(&format!(
        "Helper: {}",
        resolve_helper_path().display()
    )));
    helper_hint.add_css_class("eac-subtitle");
    footer.append(&spinner);
    footer.append(&status_label);
    footer.append(&helper_hint);
    root.append(&footer);

    window.set_child(Some(&root));

    // ── Wire state & channels ───────────────────────────────────────────────
    let (tx, rx) = mpsc::channel::<WorkerMsg>();
    let ui = Rc::new(UiRefs {
        window: window.clone(),
        stack,
        nav_buttons,
        probe: Rc::new(RefCell::new(initial_probe)),
        pill_kernel,
        pill_sandbox,
        pill_hw,
        preflight_grid,
        sandbox_summary_box,
        btn_boot_eac,
        btn_setup_eac,
        btn_eac_status,
        btn_fix_nvidia,
        btn_audit_now,
        entry_user,
        label_user_valid,
        entry_pass,
        dd_disk,
        disk_parents,
        entry_appimage,
        label_appimage_hint,
        protected_box,
        protected_checks: Rc::new(RefCell::new(Vec::new())),
        btn_apply,
        btn_rollback,
        label_gpu_info,
        dd_monitor,
        monitor_list,
        entry_kb,
        dd_dialect,
        sw_tearing,
        sw_vrr,
        cb_gamemode,
        cb_mangohud,
        cb_polkit,
        cb_audio,
        cb_discord,
        audit_results_box,
        log_view,
        spinner,
        status_label,
        busy: Rc::new(RefCell::new(false)),
        tx,
    });

    populate_from_probe(&ui);
    update_user_validation(&ui);

    // Navigation button handlers
    for (id, btn) in &ui.nav_buttons {
        let ui_c = Rc::clone(&ui);
        let target_id = id.clone();
        btn.connect_clicked(move |_| switch_tab(&ui_c, &target_id));
    }

    {
        let ui_c = Rc::clone(&ui);
        btn_go_config.connect_clicked(move |_| switch_tab(&ui_c, "sandbox"));
    }

    // Theme selector live hot-swap + persistence
    {
        let preset_ref = Rc::clone(&active_preset);
        let prov_ref = Rc::clone(&css_provider);
        let fp_ref = Rc::clone(&last_theme_fp);
        let st = ui.status_label.clone();
        dd_theme.connect_selected_notify(move |dd| {
            let preset = theme::ThemePreset::from_index(dd.selected());
            *preset_ref.borrow_mut() = preset;
            theme::save_preset(preset);
            let prov = prov_ref.borrow();
            theme::apply_theme(preset, Some(&prov));
            *fp_ref.borrow_mut() = theme::system_theme_fingerprint();
            st.set_text(&format!("Tema aplicado: {}", preset.label()));
        });
    }

    // Live-reload when Soberano desktop theme or wallpaper changes (in System mode)
    {
        let preset_ref = Rc::clone(&active_preset);
        let prov_ref = Rc::clone(&css_provider);
        let fp_ref = Rc::clone(&last_theme_fp);
        glib::timeout_add_local(Duration::from_millis(1500), move || {
            if *preset_ref.borrow() == theme::ThemePreset::System {
                let fp = theme::system_theme_fingerprint();
                if fp != *fp_ref.borrow() {
                    *fp_ref.borrow_mut() = fp;
                    let prov = prov_ref.borrow();
                    theme::apply_theme(theme::ThemePreset::System, Some(&prov));
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Refresh host probe
    {
        let ui_c = Rc::clone(&ui);
        let preset_ref = Rc::clone(&active_preset);
        let prov_ref = Rc::clone(&css_provider);
        btn_refresh.connect_clicked(move |_| {
            let fresh = probe_host();
            *ui_c.probe.borrow_mut() = fresh;
            populate_from_probe(&ui_c);
            let prov = prov_ref.borrow();
            theme::apply_theme(*preset_ref.borrow(), Some(&prov));
            ui_c.status_label.set_text("Diagnóstico e tema atualizados.");
        });
    }

    // Live username validation
    {
        let ui_c = Rc::clone(&ui);
        ui.entry_user.connect_changed(move |_| update_user_validation(&ui_c));
    }

    // Native GTK4 AppImage file picker
    {
        let ui_c = Rc::clone(&ui);
        btn_pick_appimage.connect_clicked(move |_| {
            let dialog = FileDialog::builder()
                .title("Selecionar EpicGamesLauncher.AppImage")
                .modal(true)
                .build();
            let filter = FileFilter::new();
            filter.set_name(Some("AppImage (*.AppImage)"));
            filter.add_pattern("*.AppImage");
            filter.add_pattern("*.appimage");
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));

            let entry = ui_c.entry_appimage.clone();
            let hint = ui_c.label_appimage_hint.clone();
            dialog.open(Some(&ui_c.window), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        entry.set_text(&path.to_string_lossy());
                        hint.set_text("AppImage selecionado — será copiado em 0700 para a sandbox.");
                    }
                }
            });
        });
    }

    // Copy & clear log
    {
        let lv = ui.log_view.clone();
        let st = ui.status_label.clone();
        btn_copy_log.connect_clicked(move |_| {
            let buf = lv.buffer();
            let txt = buf.text(&buf.start_iter(), &buf.end_iter(), false);
            if let Some(display) = gtk4::gdk::Display::default() {
                display.clipboard().set_text(&txt);
                st.set_text("Log copiado para a área de transferência.");
            }
        });
    }
    {
        let lv = ui.log_view.clone();
        btn_clear_log.connect_clicked(move |_| {
            lv.buffer().set_text("");
        });
    }

    // Action: Auditar EAC (eac-status)
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_eac_status.connect_clicked(move |_| {
            run_helper_streaming(&ui_c, vec!["eac-status".into()], None, "Executando eac-status...", false);
        });
    }

    // Action: Trocar driver NVIDIA 620 open pela série proprietária 580xx (Xid 109)
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_fix_nvidia.connect_clicked(move |_| {
            show_nvidia_580xx_confirm(&ui_c);
        });
    }

    // Action: Configurar Kernel EAC in interactive terminal
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_setup_eac.connect_clicked(move |_| {
            let term = ui_c
                .probe
                .borrow()
                .companions
                .terminal_bin
                .clone()
                .unwrap_or_else(|| "kitty".into());
            append_log(&ui_c.log_view, &format!(":: Abrindo '{term}' para executar 'sudo eac-setup'...\n"));
            let cmd = "sudo eac-setup; echo; read -rp 'Pressione Enter para fechar...'";
            let res = match term.as_str() {
                "kitty" => Command::new("kitty").args(["bash", "-c", cmd]).spawn(),
                "alacritty" => Command::new("alacritty").args(["-e", "bash", "-c", cmd]).spawn(),
                "foot" => Command::new("foot").args(["bash", "-c", cmd]).spawn(),
                "ghostty" => Command::new("ghostty").args(["-e", "bash", "-c", cmd]).spawn(),
                "wezterm" => Command::new("wezterm").args(["start", "--", "bash", "-c", cmd]).spawn(),
                other => Command::new(other).args(["-e", "bash", "-c", cmd]).spawn(),
            };
            match res {
                Ok(_) => ui_c.status_label.set_text("Terminal aberto com sudo eac-setup."),
                Err(e) => {
                    append_log(&ui_c.log_view, &format!("✗ Falha ao abrir terminal '{term}': {e}\n"));
                    switch_tab(&ui_c, "logs");
                }
            }
        });
    }

    // Action: Boot EAC (with confirmation modal)
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_boot_eac.connect_clicked(move |_| {
            show_boot_eac_confirm(&ui_c);
        });
    }

    // Action: Audit Isolation now
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_audit_now.connect_clicked(move |_| {
            let user = ui_c.entry_user.text().trim().to_string();
            let admin = ui_c.probe.borrow().admin_user.clone();
            if user.is_empty() {
                ui_c.status_label.set_text("Informe o usuário isolado antes de auditar.");
                return;
            }
            run_audit_json(&ui_c, user, admin);
        });
    }

    // Action: Apply / Update Sandbox
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_apply.connect_clicked(move |_| {
            match collect_config_from_ui(&ui_c) {
                Ok((cfg, password)) => apply_sandbox_config(&ui_c, cfg, password),
                Err(err) => {
                    ui_c.status_label.set_text(&format!("Configuração inválida: {err}"));
                    append_log(&ui_c.log_view, &format!("✗ Validação bloqueou aplicação: {err}\n"));
                    switch_tab(&ui_c, "logs");
                }
            }
        });
    }

    // Action: Rollback Sandbox (with confirmation modal)
    {
        let ui_c = Rc::clone(&ui);
        ui.btn_rollback.connect_clicked(move |_| {
            show_rollback_confirm(&ui_c);
        });
    }

    // Background worker -> GTK main thread receiver loop
    let ui_poll = Rc::clone(&ui);
    glib::timeout_add_local(Duration::from_millis(45), move || {
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::Log(line) => append_log(&ui_poll.log_view, &line),
                WorkerMsg::AuditResult(report) => render_audit_report(&ui_poll, &report),
                WorkerMsg::Finished { ok, summary, refresh } => {
                    set_busy(&ui_poll, false, &summary);
                    if !ok {
                        append_log(&ui_poll.log_view, &format!("✗ {summary}\n"));
                    }
                    if refresh {
                        let fresh = probe_host();
                        *ui_poll.probe.borrow_mut() = fresh;
                        populate_from_probe(&ui_poll);
                    }
                }
            }
        }
        glib::ControlFlow::Continue
    });

    window.present();
}

fn switch_tab(ui: &UiRefs, target: &str) {
    ui.stack.set_visible_child_name(target);
    for (id, btn) in &ui.nav_buttons {
        if id == target {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }
}

fn populate_from_probe(ui: &UiRefs) {
    let probe = ui.probe.borrow().clone();
    let cfg = default_config_from_probe(&probe);

    // Header pills
    if probe.running_eac_kernel {
        update_pill(&ui.pill_kernel, "KERNEL EAC ATIVO", CheckStatus::Pass);
    } else if probe.has_eac_setup {
        update_pill(&ui.pill_kernel, "KERNEL NORMAL", CheckStatus::Info);
    } else {
        update_pill(&ui.pill_kernel, "SEM EAC-SETUP", CheckStatus::Warn);
    }

    if let Some(ref sb) = probe.existing_sandbox {
        update_pill(
            &ui.pill_sandbox,
            &format!("SANDBOX: {}", sb.sandbox_user),
            CheckStatus::Pass,
        );
    } else {
        update_pill(&ui.pill_sandbox, "SEM SANDBOX", CheckStatus::Warn);
    }

    let mon_short = probe
        .monitors
        .first()
        .map(|m| format!("{} {}Hz", m.name, m.refresh_hz / 100))
        .unwrap_or_else(|| "Wayland".into());
    update_pill(
        &ui.pill_hw,
        &format!("{} • {}", probe.gpu_vendor.label(), mon_short),
        CheckStatus::Info,
    );

    // Tab 1: Pre-flight grid
    clear_grid(&ui.preflight_grid);
    for (idx, chk) in probe.eac_checks.iter().enumerate() {
        let row = GtkBox::new(Orientation::Vertical, 3);
        row.add_css_class("eac-check-row");
        let top = GtkBox::new(Orientation::Horizontal, 8);
        let title = Label::new(Some(&chk.title));
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        title.add_css_class("eac-card-title");
        let pill = make_pill(chk.status.tag(), chk.status);
        top.append(&title);
        top.append(&pill);
        let det = Label::new(Some(&chk.detail));
        det.set_halign(Align::Start);
        det.set_wrap(true);
        det.set_xalign(0.0);
        det.add_css_class("eac-section-hint");
        row.append(&top);
        row.append(&det);
        ui.preflight_grid
            .attach(&row, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
    }

    ui.btn_eac_status.set_sensitive(probe.has_eac_status);
    ui.btn_fix_nvidia
        .set_visible(probe.gpu_vendor == GpuVendor::Nvidia);
    ui.btn_fix_nvidia.set_sensitive(nvidia_driver_needs_fix(&probe));
    ui.btn_setup_eac.set_sensitive(probe.has_eac_setup);
    ui.btn_boot_eac.set_sensitive(probe.has_eac_setup);

    // Tab 1: Sandbox summary
    clear_box(&ui.sandbox_summary_box);
    match &probe.existing_sandbox {
        Some(sb) => {
            let l1 = Label::new(Some(&format!(
                "Usuário isolado: {}   |   HOME dedicado: {}",
                sb.sandbox_user, sb.sandbox_home
            )));
            l1.set_halign(Align::Start);
            let l2 = Label::new(Some(if sb.from_state_file {
                "Gerenciado por soberano-eac-sandbox (rollback de permissões e fstab pronto)."
            } else {
                "Sandbox detectada no sistema (clique em 'Aplicar / Atualizar Sandbox' na aba 2 para registrar o estado completo de rollback se desejar)."
            }));
            l2.set_halign(Align::Start);
            l2.set_wrap(true);
            l2.add_css_class("eac-section-hint");
            ui.sandbox_summary_box.append(&l1);
            ui.sandbox_summary_box.append(&l2);
            ui.btn_audit_now.set_sensitive(true);
        }
        None => {
            let l1 = Label::new(Some(
                "Nenhuma sandbox isolada detectada ainda. Vá na aba '2. Isolamento & Discos' para configurar em 1 clique.",
            ));
            l1.set_halign(Align::Start);
            l1.set_wrap(true);
            l1.add_css_class("eac-section-hint");
            ui.sandbox_summary_box.append(&l1);
            ui.btn_audit_now.set_sensitive(false);
        }
    }

    // Tab 2: Linux disk choices
    let mut labels = Vec::new();
    let mut parents = Vec::new();
    let mut selected_idx = 0u32;
    for m in &probe.mounts {
        if m.is_linux_native && !m.is_system_root {
            if m.mountpoint == cfg.sandbox_parent {
                selected_idx = parents.len() as u32;
            }
            labels.push(m.display_label());
            parents.push(m.mountpoint.clone());
        }
    }
    if cfg.sandbox_parent == "/var/lib/soberano-eac" {
        selected_idx = parents.len() as u32;
    }
    labels.push("/var/lib/soberano-eac — Disco do sistema (/)".to_string());
    parents.push("/var/lib/soberano-eac".to_string());

    let str_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let model = gtk4::StringList::new(&str_refs);
    ui.dd_disk.set_model(Some(&model));
    ui.dd_disk.set_selected(selected_idx);
    *ui.disk_parents.borrow_mut() = parents;

    if probe
        .existing_sandbox
        .as_ref()
        .map(|s| s.has_appimage)
        .unwrap_or(false)
        && ui.entry_appimage.text().is_empty()
    {
        ui.label_appimage_hint.set_text(
            "AppImage já instalado na sandbox será preservado automaticamente (selecione outro apenas se quiser substituir).",
        );
    } else if !ui.entry_appimage.text().is_empty() {
        ui.label_appimage_hint.set_text("AppImage encontrado em Downloads — será instalado em 0700.");
    } else {
        ui.label_appimage_hint
            .set_text("Selecione o arquivo EpicGamesLauncher-x86_64.AppImage baixado.");
    }

    // Tab 2: Protected paths checkboxes
    clear_box(&ui.protected_box);
    ui.protected_checks.borrow_mut().clear();

    let fixed_home = Label::new(Some(&format!(
        "✓ {} — Sempre bloqueado em 0700 (obrigatório)",
        probe.admin_home
    )));
    fixed_home.set_halign(Align::Start);
    fixed_home.add_css_class("eac-section-hint");
    ui.protected_box.append(&fixed_home);

    for target in &cfg.protected_targets {
        let tag = if target.lock_ntfs_fstab {
            format!("{} ({} — trava fmask=0077,dmask=0077 no /etc/fstab)", target.path, target.fstype)
        } else {
            format!("{} ({} — trava em 0700)", target.path, target.fstype)
        };
        let cb = CheckButton::with_label(&tag);
        cb.set_active(true);
        ui.protected_box.append(&cb);
        ui.protected_checks.borrow_mut().push(ProtectedCheckbox {
            target: target.clone(),
            check: cb,
        });
    }

    // Tab 3: Hardware details
    let env_preview = match probe.gpu_vendor {
        GpuVendor::Nvidia => "NVIDIA DX12 anti-hang (no_upload_hvv, sem VK_NV_low_latency2, cache 4 GiB) · Dica: use DirectX 12 no Fortnite (evite Modo Desempenho/DX11 no Linux)",
        GpuVendor::Amd => "LIBVA_DRIVER_NAME=radeonsi, AMD_VULKAN_ICD=RADV",
        GpuVendor::Intel => "LIBVA_DRIVER_NAME=iHD",
        GpuVendor::Unknown => "Mesa padrão",
    };
    ui.label_gpu_info.set_text(&format!(
        "{} (driver: {}) — env: {}",
        probe.gpu_vendor.label(),
        probe.gpu_driver,
        env_preview
    ));

    let mut mon_labels: Vec<String> = probe.monitors.iter().map(|m| m.display_label()).collect();
    mon_labels.push("Automático (preferred)".to_string());
    let mon_refs: Vec<&str> = mon_labels.iter().map(String::as_str).collect();
    ui.dd_monitor
        .set_model(Some(&gtk4::StringList::new(&mon_refs)));
    let focused_idx = probe
        .monitors
        .iter()
        .position(|m| m.focused)
        .unwrap_or(0) as u32;
    ui.dd_monitor.set_selected(focused_idx);
    *ui.monitor_list.borrow_mut() = probe.monitors.clone();

    ui.cb_gamemode.set_label(Some(if probe.companions.has_gamemode {
        "GameMode (opcional — desativado por padrão na sandbox sem sudo)"
    } else {
        "GameMode (não instalado no sistema)"
    }));
    ui.cb_mangohud.set_label(Some(if probe.companions.has_mangohud {
        "MangoHud (mangohud detectado)"
    } else {
        "MangoHud (não instalado no sistema)"
    }));
    let polkit_lbl = if probe.companions.soberano_polkit_dir.is_some() {
        "Agente Polkit (Soberano Polkit 128 detectado)"
    } else if let Some(ref sys) = probe.companions.system_polkit_agent {
        &format!("Agente Polkit ({sys})")
    } else {
        "Agente Polkit (nenhum agente gráfico detectado)"
    };
    ui.cb_polkit.set_label(Some(polkit_lbl));

    let audio_lbl = if probe.companions.soberano_audio_dir.is_some() {
        "Gestor de Áudio (Super+O — Áudio Soberano detectado)"
    } else if let Some(ref app) = probe.companions.system_audio_app {
        &format!("Gestor de Áudio (Super+O — {app})")
    } else {
        "Gestor de Áudio (Super+O — nenhum mixer detectado)"
    };
    ui.cb_audio.set_label(Some(audio_lbl));

    let discord_lbl = match &probe.companions.discord_bin {
        Some(bin) => format!("Discord Isolado (Super+D — {bin} detectado)"),
        None => "Discord Isolado (Super+D — nenhum cliente detectado)".to_string(),
    };
    ui.cb_discord.set_label(Some(&discord_lbl));
}

fn update_user_validation(ui: &UiRefs) {
    let name = ui.entry_user.text().trim().to_string();
    let admin = ui.probe.borrow().admin_user.clone();
    match validate_username(&name, &admin) {
        Ok(()) => ui
            .label_user_valid
            .set_text("✓ Nome válido (sem privilégios / isolado da conta principal)"),
        Err(msg) => ui.label_user_valid.set_text(&format!("✗ {msg}")),
    }
}

fn collect_config_from_ui(ui: &UiRefs) -> Result<(SandboxConfig, Option<String>), String> {
    let probe = ui.probe.borrow().clone();
    let sandbox_user = ui.entry_user.text().trim().to_string();
    let disk_idx = ui.dd_disk.selected() as usize;
    let parents = ui.disk_parents.borrow();
    let sandbox_parent = parents
        .get(disk_idx)
        .cloned()
        .unwrap_or_else(|| "/var/lib/soberano-eac".to_string());

    let appimage_source = ui.entry_appimage.text().trim().to_string();
    let protected_targets: Vec<ProtectedTarget> = ui
        .protected_checks
        .borrow()
        .iter()
        .filter(|pc| pc.check.is_active())
        .map(|pc| pc.target.clone())
        .collect();

    let mon_idx = ui.dd_monitor.selected() as usize;
    let monitors = ui.monitor_list.borrow();
    let (monitor_name, monitor_mode, monitor_scale) = match monitors.get(mon_idx) {
        Some(m) => (m.name.clone(), m.mode_string(), m.scale_string()),
        None => (String::new(), "preferred".into(), "1".into()),
    };

    let hyprland_dialect = match ui.dd_dialect.selected() {
        1 => HyprlandDialect::Lua,
        2 => HyprlandDialect::LegacyConf,
        _ => HyprlandDialect::Auto,
    };

    let soberano_scripts_dir = probe
        .companions
        .soberano_polkit_dir
        .clone()
        .or_else(|| probe.companions.soberano_audio_dir.clone())
        .unwrap_or_else(|| format!("{}/dotfiles/scripts", probe.admin_home));

    let cfg = SandboxConfig {
        admin_user: probe.admin_user.clone(),
        sandbox_user,
        sandbox_parent,
        appimage_source,
        protected_targets,
        gpu_vendor: probe.gpu_vendor,
        monitor_name,
        monitor_mode,
        monitor_scale,
        allow_tearing: ui.sw_tearing.is_active(),
        enable_vrr: ui.sw_vrr.is_active(),
        kb_layout: ui.entry_kb.text().trim().to_string(),
        hyprland_dialect,
        enable_gamemode: ui.cb_gamemode.is_active(),
        enable_mangohud: ui.cb_mangohud.is_active(),
        enable_audio_manager: ui.cb_audio.is_active(),
        enable_discord: ui.cb_discord.is_active(),
        enable_polkit_agent: ui.cb_polkit.is_active(),
        soberano_scripts_dir,
    };

    validate_config(&cfg)?;
    let pw_raw = ui.entry_pass.text().to_string();
    let password = if pw_raw.is_empty() {
        None
    } else {
        Some(pw_raw)
    };
    Ok((cfg, password))
}

struct TempConfigGuard(PathBuf);

impl Drop for TempConfigGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn create_secure_temp_config(toml_str: &str) -> Result<TempConfigGuard, String> {
    let euid = unsafe { libc::geteuid() };
    let base_dir = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/soberano-eac-rt-{euid}")));

    match fs::symlink_metadata(&base_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != euid {
                return Err(format!(
                    "Diretório temporário privado '{}' inválido ou pertence a outro usuário.",
                    base_dir.display()
                ));
            }
        }
        Err(_) => {
            let mut b = DirBuilder::new();
            b.recursive(true).mode(0o700);
            b.create(&base_dir)
                .map_err(|e| format!("Falha ao criar '{}': {e}", base_dir.display()))?;
            let _ = fs::set_permissions(&base_dir, fs::Permissions::from_mode(0o700));
        }
    }

    let pid = std::process::id();
    for attempt in 0u32..16 {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = base_dir.join(format!("soberano-eac-cfg-{pid}-{nonce}-{attempt}.toml"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
        {
            Ok(mut f) => {
                if let Err(e) = f.write_all(toml_str.as_bytes()).and_then(|_| f.sync_all()) {
                    let _ = fs::remove_file(&path);
                    return Err(format!("Falha ao gravar config temporária: {e}"));
                }
                return Ok(TempConfigGuard(path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Falha ao criar config temporária segura: {e}")),
        }
    }
    Err("Não foi possível reservar arquivo temporário exclusivo para a configuração.".into())
}

fn apply_sandbox_config(ui: &Rc<UiRefs>, cfg: SandboxConfig, password: Option<String>) {
    if *ui.busy.borrow() {
        return;
    }
    let toml_str = match toml::to_string_pretty(&cfg) {
        Ok(s) => s,
        Err(e) => {
            append_log(&ui.log_view, &format!("✗ Falha ao serializar config: {e}\n"));
            return;
        }
    };
    let tmp_guard = match create_secure_temp_config(&toml_str) {
        Ok(g) => g,
        Err(e) => {
            append_log(&ui.log_view, &format!("✗ {e}\n"));
            return;
        }
    };

    let mut args = vec![
        "apply".to_string(),
        "--config".to_string(),
        tmp_guard.0.to_string_lossy().to_string(),
    ];
    if password.is_some() {
        args.push("--password-stdin".to_string());
    }
    ui.entry_pass.set_text("");

    set_busy(ui, true, "Aplicando sandbox via Polkit...");
    switch_tab(ui, "logs");

    let tx = ui.tx.clone();
    let helper = resolve_helper_path();
    thread::spawn(move || {
        let _guard = tmp_guard;
        let _ = tx.send(WorkerMsg::Log(format!(
            "\n:: pkexec {} {}\n",
            helper.display(),
            args.join(" ")
        )));
        let res = run_pkexec_streaming(&helper, &args, password.as_deref(), &tx);
        drop(_guard);
        match res {
            Ok(()) => {
                let _ = tx.send(WorkerMsg::Finished {
                    ok: true,
                    summary: "Sandbox aplicada e auditada com sucesso.".into(),
                    refresh: true,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerMsg::Finished {
                    ok: false,
                    summary: e,
                    refresh: true,
                });
            }
        }
    });
}

fn run_helper_streaming(
    ui: &Rc<UiRefs>,
    args: Vec<String>,
    stdin_data: Option<String>,
    banner: &str,
    refresh: bool,
) {
    if *ui.busy.borrow() {
        return;
    }
    set_busy(ui, true, banner);
    switch_tab(ui, "logs");
    let tx = ui.tx.clone();
    let helper = resolve_helper_path();
    thread::spawn(move || {
        let _ = tx.send(WorkerMsg::Log(format!(
            "\n:: pkexec {} {}\n",
            helper.display(),
            args.join(" ")
        )));
        match run_pkexec_streaming(&helper, &args, stdin_data.as_deref(), &tx) {
            Ok(()) => {
                let _ = tx.send(WorkerMsg::Finished {
                    ok: true,
                    summary: "Operação concluída com sucesso.".into(),
                    refresh,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerMsg::Finished {
                    ok: false,
                    summary: e,
                    refresh,
                });
            }
        }
    });
}

fn run_audit_json(ui: &Rc<UiRefs>, sandbox_user: String, admin_user: String) {
    if *ui.busy.borrow() {
        return;
    }
    set_busy(ui, true, "Executando auditoria real de isolamento...");
    switch_tab(ui, "logs");
    let tx = ui.tx.clone();
    let helper = resolve_helper_path();
    thread::spawn(move || {
        let args = vec![
            "audit".to_string(),
            "--user".to_string(),
            sandbox_user,
            "--admin".to_string(),
            admin_user,
            "--json".to_string(),
        ];
        let _ = tx.send(WorkerMsg::Log(format!(
            "\n:: pkexec {} {}\n",
            helper.display(),
            args.join(" ")
        )));
        let output = Command::new("pkexec")
            .arg(&helper)
            .args(&args)
            .output();
        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                if !stderr.trim().is_empty() {
                    let _ = tx.send(WorkerMsg::Log(format!("{stderr}\n")));
                }
                if let Ok(report) = serde_json::from_str::<AuditReport>(&stdout) {
                    let ok = report.all_passed;
                    let summary = if ok {
                        format!("Isolamento 100% validado para '{}'.", report.sandbox_user)
                    } else {
                        "Auditoria detectou vazamento — veja o painel acima.".to_string()
                    };
                    let _ = tx.send(WorkerMsg::Log(format!(
                        "Auditoria finalizada: {} itens verificados, espaço: {}\n",
                        report.items.len(),
                        report.free_space
                    )));
                    let _ = tx.send(WorkerMsg::AuditResult(report));
                    let _ = tx.send(WorkerMsg::Finished {
                        ok,
                        summary,
                        refresh: false,
                    });
                } else {
                    let _ = tx.send(WorkerMsg::Log(format!("{stdout}\n")));
                    let _ = tx.send(WorkerMsg::Finished {
                        ok: out.status.success(),
                        summary: if out.status.success() {
                            "Auditoria concluída.".into()
                        } else {
                            format!("Auditoria cancelada ou falhou ({:?}).", out.status.code())
                        },
                        refresh: false,
                    });
                }
            }
            Err(e) => {
                let _ = tx.send(WorkerMsg::Finished {
                    ok: false,
                    summary: format!("Falha ao invocar pkexec: {e}"),
                    refresh: false,
                });
            }
        }
    });
}

fn run_pkexec_streaming(
    helper: &PathBuf,
    args: &[String],
    stdin_data: Option<&str>,
    tx: &mpsc::Sender<WorkerMsg>,
) -> Result<(), String> {
    let mut cmd = Command::new("pkexec");
    cmd.arg(helper)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao iniciar pkexec: {e}"))?;

    if let (Some(data), Some(mut stdin)) = (stdin_data, child.stdin.take()) {
        let _ = writeln!(stdin, "{data}");
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_err = tx.clone();
    let err_handle = thread::spawn(move || {
        if let Some(err) = stderr {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_err.send(WorkerMsg::Log(format!("{line}\n")));
            }
        }
    });

    if let Some(out) = stdout {
        let reader = BufReader::new(out);
        for line in reader.lines().map_while(Result::ok) {
            let _ = tx.send(WorkerMsg::Log(format!("{line}\n")));
        }
    }
    let _ = err_handle.join();

    let status = child
        .wait()
        .map_err(|e| format!("Falha ao aguardar pkexec: {e}"))?;
    if status.success() {
        Ok(())
    } else if status.code() == Some(126) || status.code() == Some(127) {
        Err("Autenticação Polkit cancelada ou helper não encontrado.".into())
    } else {
        Err(format!("Helper retornou código {:?}.", status.code()))
    }
}

fn render_audit_report(ui: &UiRefs, report: &AuditReport) {
    clear_box(&ui.audit_results_box);
    let head = GtkBox::new(Orientation::Horizontal, 8);
    let lbl = Label::new(Some(&format!(
        "Usuário: {}   |   Kernel: {}   |   Espaço: {}",
        report.sandbox_user, report.kernel_release, report.free_space
    )));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    let badge = make_pill(
        if report.all_passed {
            "ISOLAMENTO 100% OK"
        } else {
            "FALHA DE ISOLAMENTO"
        },
        if report.all_passed {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
    );
    head.append(&lbl);
    head.append(&badge);
    ui.audit_results_box.append(&head);

    for item in &report.items {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.add_css_class("eac-check-row");
        let p = make_pill(item.status.tag(), item.status);
        let t = Label::new(Some(&item.target));
        t.set_halign(Align::Start);
        t.set_hexpand(true);
        let d = Label::new(Some(&item.detail));
        d.add_css_class("eac-section-hint");
        row.append(&p);
        row.append(&t);
        row.append(&d);
        ui.audit_results_box.append(&row);
    }
}

fn show_nvidia_580xx_confirm(ui: &Rc<UiRefs>) {
    let modal = Window::builder()
        .transient_for(&ui.window)
        .modal(true)
        .title("Instalar driver NVIDIA 580xx (580.196.11)")
        .default_width(480)
        .resizable(false)
        .build();
    modal.add_css_class("eac-window");

    let content = GtkBox::new(Orientation::Vertical, 12);
    set_margins(&content, 18);
    let title = Label::new(Some("Trocar driver NVIDIA pela série proprietária 580xx"));
    title.add_css_class("eac-card-title");
    title.set_halign(Align::Start);
    let body = Label::new(Some(
        "O driver NVIDIA 620 open kernel module tem regressão conhecida (Xid 109 / CTX SWITCH TIMEOUT) em Fortnite e jogos Proton/Vulkan no kernel EAC.\n\n\
O botão instala a série proprietária 580.196.11 (580xx) para os kernels normal e EAC, substituindo automaticamente os pacotes conflitantes da série 620.\n\n\
É necessário reiniciar depois; para jogar, use 'Reiniciar no Kernel EAC (1 Boot)'.",
    ));
    body.set_wrap(true);
    body.set_xalign(0.0);
    body.add_css_class("eac-section-hint");

    let btns = GtkBox::new(Orientation::Horizontal, 8);
    btns.set_halign(Align::End);
    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("eac-secondary");
    let btn_ok = Button::with_label("Instalar driver 580xx");
    btn_ok.add_css_class("eac-primary");
    btns.append(&btn_cancel);
    btns.append(&btn_ok);

    content.append(&title);
    content.append(&body);
    content.append(&btns);
    modal.set_child(Some(&content));

    let m_cancel = modal.clone();
    btn_cancel.connect_clicked(move |_| m_cancel.close());

    let ui_c = Rc::clone(ui);
    let m_ok = modal.clone();
    btn_ok.connect_clicked(move |_| {
        m_ok.close();
        run_helper_streaming(
            &ui_c,
            vec!["nvidia-580xx".into()],
            None,
            "Instalando driver NVIDIA 580.196.11 (580xx)...",
            true,
        );
    });
    modal.present();
}

fn show_boot_eac_confirm(ui: &Rc<UiRefs>) {
    let modal = Window::builder()
        .transient_for(&ui.window)
        .modal(true)
        .title("Reiniciar no Kernel EAC Linux v2")
        .default_width(460)
        .resizable(false)
        .build();
    modal.add_css_class("eac-window");

    let user = ui.entry_user.text().trim().to_string();
    let user_disp = if user.is_empty() { "epicbox".into() } else { user };

    let content = GtkBox::new(Orientation::Vertical, 12);
    set_margins(&content, 18);
    let title = Label::new(Some("Confirmar reinício único no Kernel EAC"));
    title.add_css_class("eac-card-title");
    title.set_halign(Align::Start);
    let body = Label::new(Some(&format!(
        "O PC vai reiniciar imediatamente uma única vez no kernel CachyOS EAC Linux v2.\n\n\
1) Salve qualquer trabalho aberto agora.\n\
2) Na tela de login (greeter), entre com o usuário isolado '{user_disp}'.\n\
3) Quando terminar de jogar e reiniciar (Super+Ctrl+R), o sistema volta automaticamente para o seu kernel normal."
    )));
    body.set_wrap(true);
    body.set_xalign(0.0);
    body.add_css_class("eac-section-hint");

    let btns = GtkBox::new(Orientation::Horizontal, 8);
    btns.set_halign(Align::End);
    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("eac-secondary");
    let btn_ok = Button::with_label("Reiniciar Agora no EAC");
    btn_ok.add_css_class("eac-primary");
    btns.append(&btn_cancel);
    btns.append(&btn_ok);

    content.append(&title);
    content.append(&body);
    content.append(&btns);
    modal.set_child(Some(&content));

    let m_cancel = modal.clone();
    btn_cancel.connect_clicked(move |_| m_cancel.close());

    let ui_c = Rc::clone(ui);
    let m_ok = modal.clone();
    btn_ok.connect_clicked(move |_| {
        m_ok.close();
        run_helper_streaming(
            &ui_c,
            vec!["boot-eac".into()],
            None,
            "Agendando boot único no kernel EAC...",
            false,
        );
    });
    modal.present();
}

fn show_rollback_confirm(ui: &Rc<UiRefs>) {
    let modal = Window::builder()
        .transient_for(&ui.window)
        .modal(true)
        .title("Reverter Sandbox (Rollback)")
        .default_width(470)
        .resizable(false)
        .build();
    modal.add_css_class("eac-window");

    let user = ui.entry_user.text().trim().to_string();
    let content = GtkBox::new(Orientation::Vertical, 12);
    set_margins(&content, 18);
    let title = Label::new(Some("Confirmar reversão da sandbox"));
    title.add_css_class("eac-card-title");
    title.set_halign(Align::Start);
    let body = Label::new(Some(
        "Isto remove o usuário isolado e restaura as permissões originais das pastas e do /etc/fstab salvas antes da criação.",
    ));
    body.set_wrap(true);
    body.set_xalign(0.0);
    body.add_css_class("eac-section-hint");

    let cb_keep = CheckButton::with_label("Manter arquivos dos jogos baixados (recomendado)");
    cb_keep.set_active(true);

    let btns = GtkBox::new(Orientation::Horizontal, 8);
    btns.set_halign(Align::End);
    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("eac-secondary");
    let btn_confirm = Button::with_label("Executar Rollback");
    btn_confirm.add_css_class("eac-danger");
    btns.append(&btn_cancel);
    btns.append(&btn_confirm);

    content.append(&title);
    content.append(&body);
    content.append(&cb_keep);
    content.append(&btns);
    modal.set_child(Some(&content));

    let m_cancel = modal.clone();
    btn_cancel.connect_clicked(move |_| m_cancel.close());

    let ui_c = Rc::clone(ui);
    let m_ok = modal.clone();
    btn_confirm.connect_clicked(move |_| {
        let purge = !cb_keep.is_active();
        m_ok.close();
        let mut args = vec!["rollback".to_string()];
        if !user.is_empty() {
            args.push("--user".to_string());
            args.push(user.clone());
        }
        if purge {
            args.push("--purge-data".to_string());
        }
        run_helper_streaming(&ui_c, args, None, "Revertendo sandbox via Polkit...", true);
    });
    modal.present();
}

fn set_busy(ui: &UiRefs, busy: bool, msg: &str) {
    *ui.busy.borrow_mut() = busy;
    if busy {
        ui.spinner.start();
    } else {
        ui.spinner.stop();
    }
    ui.status_label.set_text(msg);
    ui.btn_apply.set_sensitive(!busy);
    ui.btn_rollback.set_sensitive(!busy);
    ui.btn_audit_now.set_sensitive(!busy);
    ui.btn_eac_status.set_sensitive(!busy && ui.probe.borrow().has_eac_status);
    ui.btn_fix_nvidia.set_sensitive(!busy && nvidia_driver_needs_fix(&ui.probe.borrow()));
    ui.btn_boot_eac.set_sensitive(!busy && ui.probe.borrow().has_eac_setup);
}

fn nvidia_driver_needs_fix(probe: &HostProbe) -> bool {
    if probe.gpu_vendor != GpuVendor::Nvidia {
        return false;
    }
    !probe
        .eac_checks
        .iter()
        .any(|c| c.id == "nvidia_driver" && c.status == CheckStatus::Pass)
}

fn append_log(view: &TextView, text: &str) {
    let buf = view.buffer();
    let mut end = buf.end_iter();
    buf.insert(&mut end, text);
    let mark = buf.create_mark(None, &buf.end_iter(), false);
    view.scroll_mark_onscreen(&mark);
}

fn make_card(title: &str) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("eac-card");
    let lbl = Label::new(Some(title));
    lbl.add_css_class("eac-card-title");
    lbl.set_halign(Align::Start);
    card.append(&lbl);
    card
}

fn make_pill(text: &str, status: CheckStatus) -> Label {
    let lbl = Label::new(Some(text));
    lbl.add_css_class("eac-pill");
    apply_pill_class(&lbl, status);
    lbl
}

fn update_pill(lbl: &Label, text: &str, status: CheckStatus) {
    lbl.set_text(text);
    for c in ["eac-pill-ok", "eac-pill-warn", "eac-pill-fail", "eac-pill-info"] {
        lbl.remove_css_class(c);
    }
    apply_pill_class(lbl, status);
}

fn apply_pill_class(lbl: &Label, status: CheckStatus) {
    match status {
        CheckStatus::Pass => lbl.add_css_class("eac-pill-ok"),
        CheckStatus::Warn => lbl.add_css_class("eac-pill-warn"),
        CheckStatus::Fail => lbl.add_css_class("eac-pill-fail"),
        CheckStatus::Info => lbl.add_css_class("eac-pill-info"),
    }
}

fn attach_form_row<W: IsA<gtk4::Widget>>(grid: &Grid, row: i32, label: &str, widget: &W) {
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::End);
    lbl.add_css_class("eac-subtitle");
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}

fn set_margins(b: &GtkBox, m: i32) {
    b.set_margin_start(m);
    b.set_margin_end(m);
    b.set_margin_top(m);
    b.set_margin_bottom(m);
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn clear_grid(g: &Grid) {
    while let Some(child) = g.first_child() {
        g.remove(&child);
    }
}

/// Lightweight dedicated keybinds & quick-actions HUD (`--hud-keys`) designed to
/// run inside the isolated EAC sandbox session via `Super + K` / `Super + H` / `Super + F1`.
/// Uses only the sandbox's real keybinds and works with zero access to `/home/<admin>`.
fn build_hud_keys_ui(app: &Application) {
    let preset = theme::load_saved_preset();
    let _provider = theme::apply_theme(preset, None);

    let current_user = env::var("USER").unwrap_or_else(|_| "sandbox".into());
    let home = env::var("HOME").unwrap_or_default();
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "linux".into());
    let is_eac_kernel = kernel.ends_with("-cachyos-eac");

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Atalhos — Sessão Isolada EAC")
        .default_width(840)
        .default_height(500)
        .resizable(false)
        .build();
    window.add_css_class("eac-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("eac-root");

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 10);
    header.add_css_class("eac-header");
    let hdr_left = GtkBox::new(Orientation::Vertical, 2);
    hdr_left.set_hexpand(true);
    let title = Label::new(Some("Sessão Isolada Epic / EAC — Atalhos & Ações"));
    title.add_css_class("eac-title");
    title.set_halign(Align::Start);
    let sub = Label::new(Some(
        "Ao fechar a Epic Games e o jogo, a sessão volta sozinha pro login (~3s) · Em GPU NVIDIA prefira DirectX 12.",
    ));
    sub.add_css_class("eac-subtitle");
    sub.set_halign(Align::Start);
    hdr_left.append(&title);
    hdr_left.append(&sub);

    let pill_user = make_pill(&format!("USUÁRIO: {}", current_user.to_uppercase()), CheckStatus::Info);
    pill_user.set_valign(Align::Center);
    let pill_k = make_pill(
        if is_eac_kernel { "KERNEL EAC ATIVO" } else { "KERNEL NORMAL" },
        if is_eac_kernel { CheckStatus::Pass } else { CheckStatus::Info },
    );
    pill_k.set_valign(Align::Center);

    let btn_close = Button::with_label("Fechar [Esc]");
    btn_close.add_css_class("eac-secondary");
    btn_close.set_valign(Align::Center);
    {
        let w = window.clone();
        btn_close.connect_clicked(move |_| w.close());
    }

    header.append(&hdr_left);
    header.append(&pill_user);
    header.append(&pill_k);
    header.append(&btn_close);
    root.append(&header);

    // Body
    let body = GtkBox::new(Orientation::Vertical, 12);
    set_margins(&body, 16);

    let card_keys = make_card("Atalhos Exclusivos desta Sessão Isolada");
    let cols = Grid::new();
    cols.set_column_spacing(18);
    cols.set_row_spacing(8);
    cols.set_column_homogeneous(true);

    let left_keys = [
        ("Super + E", "Reabrir Epic Games Launcher"),
        ("Super + D", "Abrir Discord isolado"),
        ("Super + O", "Abrir Gestor de Áudio Soberano"),
        ("Super + Shift + O", "Reaplicar áudio do monitor / saída padrão"),
        ("Super + = / - / M", "Volume +5% / -5% / Mute (Shift+M mic)"),
        ("Super + Enter", "Abrir terminal isolado"),
    ];
    let right_keys = [
        ("Super + 1..4", "Workspaces (1=Jogo, 2=Discord, 3=Áudio, 4=Term)"),
        ("Super + Space / F", "Alternar janela flutuante / Tela cheia"),
        ("Super + Q", "Fechar janela ativa"),
        ("Super + K / H / F1", "Abrir ou fechar este painel"),
        ("Super + Shift + Q", "Sair da sessão agora (volta pro login)"),
        ("Super + Ctrl + R", "Reiniciar PC (volta pro Linux normal)"),
    ];

    for (col_idx, list) in [left_keys, right_keys].iter().enumerate() {
        let g = Grid::new();
        g.set_row_spacing(7);
        g.set_column_spacing(10);
        for (row_idx, (kbd, desc)) in list.iter().enumerate() {
            let k = Label::new(Some(kbd));
            k.add_css_class("eac-kbd");
            k.set_halign(Align::Start);
            k.set_valign(Align::Center);
            let d = Label::new(Some(desc));
            d.add_css_class("eac-section-hint");
            d.set_halign(Align::Start);
            d.set_wrap(true);
            d.set_xalign(0.0);
            d.set_hexpand(true);
            g.attach(&k, 0, row_idx as i32, 1, 1);
            g.attach(&d, 1, row_idx as i32, 1, 1);
        }
        cols.attach(&g, col_idx as i32, 0, 1, 1);
    }
    card_keys.append(&cols);
    body.append(&card_keys);

    // Quick-Action Buttons
    let card_act = make_card("Ações Rápidas (1 Clique)");
    let act_row = GtkBox::new(Orientation::Horizontal, 8);
    act_row.set_homogeneous(true);

    let btn_audio = Button::with_label("Abrir Áudio");
    btn_audio.add_css_class("eac-secondary");
    let btn_fix_audio = Button::with_label("Áudio Monitor");
    btn_fix_audio.add_css_class("eac-secondary");
    let btn_epic = Button::with_label("Reabrir Epic");
    btn_epic.add_css_class("eac-secondary");
    let btn_discord = Button::with_label("Abrir Discord");
    btn_discord.add_css_class("eac-secondary");
    let btn_exit = Button::with_label("Sair pro Login");
    btn_exit.add_css_class("eac-primary");
    let btn_reboot = Button::with_label("Reiniciar PC");
    btn_reboot.add_css_class("eac-danger");

    let status_lbl = Label::new(Some("Pressione Esc ou Q para fechar este painel."));
    status_lbl.add_css_class("eac-subtitle");
    status_lbl.set_halign(Align::Start);

    {
        let st = status_lbl.clone();
        let w = window.clone();
        btn_audio.connect_clicked(move |_| {
            if spawn_hud_audio() {
                w.close();
            } else {
                st.set_text("Nenhum gestor de áudio encontrado (/usr/local/bin/soberano-audiod-rs ou pavucontrol).");
            }
        });
    }
    {
        let st = status_lbl.clone();
        let h = home.clone();
        btn_fix_audio.connect_clicked(move |_| {
            let script = PathBuf::from(&h).join("init-audio.sh");
            if script.is_file() && Command::new(&script).arg("--reset").spawn().is_ok() {
                st.set_text("Áudio do monitor / saída padrão reaplicado.");
            } else {
                st.set_text("Script init-audio.sh disponível apenas dentro da conta isolada.");
            }
        });
    }
    {
        let st = status_lbl.clone();
        let h = home.clone();
        let w = window.clone();
        btn_epic.connect_clicked(move |_| {
            let script = PathBuf::from(&h).join("launch-epic.sh");
            if script.is_file() && Command::new(&script).spawn().is_ok() {
                w.close();
            } else {
                st.set_text("Script launch-epic.sh disponível apenas dentro da conta isolada.");
            }
        });
    }
    {
        let st = status_lbl.clone();
        let h = home.clone();
        let w = window.clone();
        btn_discord.connect_clicked(move |_| {
            let script = PathBuf::from(&h).join("launch-discord.sh");
            if script.is_file() && Command::new(&script).spawn().is_ok() {
                w.close();
                return;
            }
            for bin in ["discord-phoenix", "discord", "vesktop", "webcord"] {
                if Command::new(bin).spawn().is_ok() {
                    w.close();
                    return;
                }
            }
            st.set_text("Nenhum cliente Discord instalado no sistema.");
        });
    }
    {
        let w = window.clone();
        btn_exit.connect_clicked(move |_| {
            w.close();
            exit_hyprland_session_now();
        });
    }
    {
        let st = status_lbl.clone();
        btn_reboot.connect_clicked(move |_| {
            if Command::new("systemctl").arg("reboot").spawn().is_err() {
                st.set_text("Falha ao solicitar reinício via systemctl.");
            }
        });
    }

    act_row.append(&btn_audio);
    act_row.append(&btn_fix_audio);
    act_row.append(&btn_epic);
    act_row.append(&btn_discord);
    act_row.append(&btn_exit);
    act_row.append(&btn_reboot);
    card_act.append(&act_row);
    body.append(&card_act);
    root.append(&body);

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.add_css_class("eac-footer");
    footer.append(&status_lbl);
    root.append(&footer);

    window.set_child(Some(&root));

    let key_ctl = EventControllerKey::new();
    let w_esc = window.clone();
    key_ctl.connect_key_pressed(move |_, key, _, _| {
        if matches!(
            key,
            gdk::Key::Escape
                | gdk::Key::q
                | gdk::Key::Q
                | gdk::Key::h
                | gdk::Key::H
                | gdk::Key::k
                | gdk::Key::K
        ) {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctl);
    window.present();
}

fn spawn_hud_audio() -> bool {
    for (bin, arg) in [
        ("/usr/local/bin/soberano-audiod-rs", Some("gui")),
        ("soberano-audio", Some("gui")),
        ("pavucontrol", None),
        ("pwvucontrol", None),
    ] {
        let mut cmd = Command::new(bin);
        if let Some(a) = arg {
            cmd.arg(a);
        }
        if cmd.spawn().is_ok() {
            return true;
        }
    }
    false
}

fn exit_hyprland_session_now() {
    let ok = Command::new("hyprctl")
        .args(["dispatch", "hl.dsp.exit()"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        return;
    }
    let legacy_ok = Command::new("hyprctl")
        .args(["dispatch", "exit"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if legacy_ok {
        return;
    }
    if let Ok(sid) = env::var("XDG_SESSION_ID") {
        if !sid.is_empty() {
            let _ = Command::new("loginctl")
                .args(["terminate-session", &sid])
                .status();
        }
    }
}
