mod config;
mod console_mode;
mod gamepad;
mod intro;
mod steam;
mod style;
mod switcher;
mod system;
mod ui;
mod widgets;

use crate::config::{BigPictureConfig, BigPictureLayout};
use crate::ui::{LaunchOptions, StartDrawer};
use std::env;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "soberano-bigpicture-rs {VERSION} — Console 10-foot nativo do Soberano para Steam (Rust + GTK4 + evdev)\n\
\n\
Uso:\n\
  soberano-bigpicture-rs                        Abre em tela cheia com Modo Console Puro (pausa desktop)\n\
  soberano-bigpicture-rs --windowed             Abre em janela sem pausar o desktop (1480x880)\n\
  soberano-bigpicture-rs --no-console-mode      Não pausa barra/HUD/wallpaper ao abrir\n\
  soberano-bigpicture-rs --dedicated-session    Modo sessão Wayland dedicada (0% desktop carregado)\n\
  soberano-bigpicture-rs --intro                Força a vinheta de abertura vetorial Beastie (60 FPS)\n\
  soberano-bigpicture-rs --keys                 Abre o HUD flutuante de atalhos do Console (Super+K)\n\
  soberano-bigpicture-rs --restore-desktop      Restaura serviços do desktop se uma sessão foi interrompida\n\
  soberano-bigpicture-rs --layout <modo>        Layout: cinema | showcase | grid | shelf\n\
  soberano-bigpicture-rs --material <slug>      Material: auto | obsidian-cinema | deck-oled | prism-glass |\n\
                                                aurora-acrylic | cyber-hud | carbon-forge | arcade-wireframe |\n\
                                                ceramic-tactile | editorial-paper | phosphor-crt | matte-studio\n\
  soberano-bigpicture-rs --tab <aba>            Aba inicial: todos | instalados | nuvem | recentes | favoritos | proton | nativos\n\
  soberano-bigpicture-rs --qr-login             Abre direto no modal 10-foot de login Steam Guard QR Code\n\
  soberano-bigpicture-rs --storage              Abre direto no Gestor de Armazenamento Steam (discos, mover jogos, cache)\n\
  soberano-bigpicture-rs --switcher             Abre o Alternador do Console (apps/jogos ativos e espaços, estilo PS5/SteamOS)\n\
  soberano-bigpicture-rs --quick-access         Abre com a gaveta Sistema visível\n\
  soberano-bigpicture-rs --customize            Abre com a gaveta Visual & Materiais visível\n\
  soberano-bigpicture-rs --scan                 Exibe diagnóstico das bibliotecas Steam e artes locais\n\
  soberano-bigpicture-rs -h, --help             Exibe esta ajuda\n\
  soberano-bigpicture-rs -V, --version          Exibe a versão"
    );
}

fn cmd_scan() {
    let cfg = BigPictureConfig::load();
    let snap = steam::scan_steam_library_with_backend(false);
    let installed_count = snap.games.iter().filter(|g| g.installed).count();
    let cloud_count = snap.games.len().saturating_sub(installed_count);
    println!("=== SOBERANO BIG PICTURE {VERSION} — DIAGNÓSTICO ===");
    println!(
        "Steam root      : {}",
        snap.steam_root
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "não encontrado".into())
    );
    println!(
        "Soberano Steam  : {} | Steam CLI: {} | Conta: {}",
        if snap.has_soberano_steam { "sim (headless integrado)" } else { "não" },
        if snap.has_steam_cli { "sim" } else { "não" },
        if snap.logged_in {
            format!("{} ({})", snap.account_name, snap.steam_id)
        } else {
            "não conectado".into()
        }
    );
    println!(
        "Config atual    : layout={} | material={} | console_puro={} | opacidade={}% | escala={}%",
        cfg.layout.slug(),
        cfg.material,
        cfg.console_pure_mode,
        cfg.surface_opacity,
        cfg.ui_scale_pct
    );
    println!("\nBibliotecas ({}):", snap.drives.len());
    for d in &snap.drives {
        println!(
            "  {:<18} | {:>2} jogos | {:>9} livres / {:>9} | {}",
            d.label,
            d.game_count,
            steam::format_bytes(d.free_bytes),
            steam::format_bytes(d.total_bytes),
            d.path.display()
        );
    }
    println!(
        "\nJogos descobertos: {} instalados | {} na nuvem (total {})",
        installed_count,
        cloud_count,
        snap.games.len()
    );
    for g in snap.games.iter().take(25) {
        println!(
            "  {:>7} | {:<32} | {:<9} | {:>9} | {:<12} | cover={} hero={} logo={}",
            g.app_id,
            g.name.chars().take(32).collect::<String>(),
            if g.installed { "INSTALADO" } else { "NUVEM" },
            if g.installed {
                steam::format_bytes(g.size_on_disk)
            } else {
                "-".into()
            },
            g.platform.badge(),
            if g.art.cover.is_some() { "✓" } else { "-" },
            if g.art.hero.is_some() { "✓" } else { "-" },
            if g.art.logo.is_some() { "✓" } else { "-" },
        );
    }
    if snap.games.len() > 25 {
        println!("  ... +{} títulos na biblioteca", snap.games.len() - 25);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut opts = LaunchOptions {
        windowed: false,
        no_console_mode: false,
        dedicated_session: false,
        force_intro: false,
        layout_override: None,
        material_override: None,
        start_tab: None,
        open_qr_login: false,
        open_storage_manager: false,
        open_switcher: false,
        start_drawer: StartDrawer::None,
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("soberano-bigpicture-rs {VERSION}");
                return ExitCode::SUCCESS;
            }
            "--scan" => {
                cmd_scan();
                return ExitCode::SUCCESS;
            }
            "--restore-desktop" => {
                if console_mode::restore_desktop_if_pending() {
                    println!("✓ Serviços do desktop e Hyprland restaurados.");
                } else {
                    println!("Nenhum estado pendente de restauração encontrado.");
                }
                return ExitCode::SUCCESS;
            }
            "--windowed" => {
                opts.windowed = true;
                opts.no_console_mode = true;
            }
            "--no-console-mode" => opts.no_console_mode = true,
            "--dedicated-session" => opts.dedicated_session = true,
            "--intro" => opts.force_intro = true,
            "--keys" | "--hud-keys" => {
                soberano_theme_style::init_fast_gtk_env_preserving_glx();
                let rc = ui::run_keys_hud();
                return ExitCode::from(rc as u8);
            }
            "--quick-access" => opts.start_drawer = StartDrawer::QuickAccess,
            "--customize" => opts.start_drawer = StartDrawer::Customize,
            "--qr-login" => opts.open_qr_login = true,
            "--storage" => opts.open_storage_manager = true,
            "--switcher" => {
                if switcher::try_signal_running_instance("switcher") {
                    return ExitCode::SUCCESS;
                }
                opts.open_switcher = true;
            }
            "--tab" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    opts.start_tab = Some(v.clone());
                }
            }
            "--layout" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    opts.layout_override = Some(BigPictureLayout::from_slug(v));
                }
            }
            "--material" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    opts.material_override = Some(v.clone());
                }
            }
            other => {
                eprintln!("Opção desconhecida: '{other}'. Use --help.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    // Preserve GLX/Vulkan environment so launched Steam games keep full GPU acceleration.
    soberano_theme_style::init_fast_gtk_env_preserving_glx();
    let rc = ui::run_gui(opts);
    ExitCode::from(rc as u8)
}
