mod cm;
mod depot;
mod headless;
mod library;
mod proto;
mod runner;
mod storage;
mod store_api;
mod style;
mod ui;
mod ui_customize;
mod ui_store;
mod vdf;

use std::env;
use std::process;

fn print_help() {
    println!(
        "soberano-steam-rs {} — Soberano Steam (Cliente Linux Nativo em Rust + GTK4, 0% CEF)\n\
         \n\
         Uso:\n\
           soberano-steam-rs                        Abre a interface GTK4 adaptativa ao tema Soberano\n\
           soberano-steam-rs --store                Abre direto na Loja Steam Nativa (144k+ jogos)\n\
           soberano-steam-rs --store-app <appid>    Abre direto na página nativa do jogo na Loja\n\
           soberano-steam-rs --customize            Abre direto na aba Personalizar & Layouts\n\
           soberano-steam-rs --layout <modo>        Abre usando layout: classic | showcase | compact | shelf\n\
           soberano-steam-rs --material <slug>      Abre usando material: auto | deck-oled | prism-glass | cyber-hud | carbon-forge | editorial-paper | phosphor-crt | matte-studio\n\
           soberano-steam-rs --scan                 Exibe diagnóstico das bibliotecas, Protons, Runtimes e ABI\n\
           soberano-steam-rs --launch <appid>       Inicia um jogo instalado usando a estratégia híbrida\n\
           soberano-steam-rs --verify <appid>       Verifica integridade SHA-1 local dos arquivos do jogo\n\
           soberano-steam-rs --verify-json <appid>  Verifica SHA-1 em modo headless JSON (para Big Picture)\n\
           soberano-steam-rs --auth-status-json     Exibe status da sessão Steam salva em JSON\n\
           soberano-steam-rs --auth-qr-json         Fluxo headless NDJSON de login por QR Code Steam Guard\n\
           soberano-steam-rs --auth-logout-json     Encerra a sessão Steam salva em JSON\n\
           soberano-steam-rs --library-json [--online] Lista drives + jogos instalados e da conta em JSON\n\
           soberano-steam-rs --install <id> [--drive <dir>] --progress-json Baixa/instala via CDN em NDJSON\n\
           soberano-steam-rs --uninstall <id> --json Desinstala jogo confinado à biblioteca Steam em JSON\n\
           soberano-steam-rs --fetch-art-json <ids..> Pré-baixa capas/heroes CDN da Steam em NDJSON\n\
           soberano-steam-rs --storage-json         Diagnóstico completo de discos, jogos, cache e partições em JSON\n\
           soberano-steam-rs --storage-add-library <dir> Cria e registra biblioteca Steam em libraryfolders.vdf\n\
           soberano-steam-rs --storage-remove-library <dir> Remove biblioteca vazia de libraryfolders.vdf\n\
           soberano-steam-rs --storage-mount <dev>  Monta partição desmontada via udisksctl em JSON\n\
           soberano-steam-rs --storage-clean-cache <dir> Limpa downloading/temp/shadercache de uma biblioteca\n\
           soberano-steam-rs --storage-move <id> --to <dir> --progress-json Move jogo entre discos com rollback\n\
           soberano-steam-rs --watch-bridge <id>    Monitor headless (/proc, 0 GTK) para auto-shutdown da Steam\n\
           soberano-steam-rs -h, --help             Exibe esta ajuda\n\
           soberano-steam-rs -V, --version          Exibe a versão",
        env!("CARGO_PKG_VERSION")
    );
}

fn cmd_scan() {
    let cfg = library::SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let probe = runner::probe_steamclient_so(env.steam_root.as_deref());

    println!("=== SOBERANO STEAM — DIAGNÓSTICO LINUX ===");
    println!(
        "Steam root: {}",
        env.steam_root
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "não encontrado".to_string())
    );
    println!(
        "steamclient.so: {} | loaded={} | {}",
        probe
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "ausente".to_string()),
        probe.loaded,
        probe.detail
    );
    println!("\nBibliotecas ({}):", env.libraries.len());
    for l in &env.libraries {
        println!(
            "  {}  |  {} apps  |  {} livres / {}",
            l.root.display(),
            l.game_count,
            library::format_bytes(l.free_bytes),
            library::format_bytes(l.total_bytes)
        );
    }
    println!("\nProtons ({}):", env.protons.len());
    for p in &env.protons {
        println!(
            "  [{}] {} -> {}",
            if p.is_custom { "custom" } else { "steam " },
            p.name,
            p.proton_script.display()
        );
    }
    println!("\nSteam Linux Runtimes ({}):", env.runtimes.len());
    for r in &env.runtimes {
        println!("  {} -> {}", r.name, r.entry_point.display());
    }
    let installed_games: Vec<_> = env
        .games
        .iter()
        .filter(|g| g.installed && !g.is_runtime_tool)
        .collect();
    let owned_uninstalled = env
        .games
        .iter()
        .filter(|g| !g.installed && !g.is_runtime_tool)
        .count();
    println!(
        "\nJogos na biblioteca: {} instalados · {} na conta (cache local appinfo={} / pkg={}):",
        installed_games.len(),
        owned_uninstalled,
        env.app_catalog.len(),
        env.package_apps.len()
    );
    for g in installed_games {
        let gcfg = cfg.game_cfg(g.app_id);
        println!(
            "  {:>7} | {:<32} | {:>10} | {:?} | ac={:?} | drm={} | api={} | mode={:?}",
            g.app_id,
            g.name.chars().take(32).collect::<String>(),
            library::format_bytes(g.size_on_disk),
            g.platform,
            g.anti_cheat,
            g.has_steam_drm,
            g.has_steam_api,
            g.effective_mode(&gcfg)
        );
    }
}

fn cmd_verify(app_id: u32) {
    let cfg = library::SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(g) = env.games.iter().find(|g| g.app_id == app_id) else {
        eprintln!("AppID {app_id} não encontrado nas bibliotecas locais.");
        process::exit(1);
    };
    let (Some(lr), Some(id)) = (g.library_root.as_deref(), g.install_dir.as_deref()) else {
        eprintln!("AppID {app_id} não está instalado localmente.");
        process::exit(1);
    };
    match depot::verify_installed_game(lr, id, &g.installed_depots) {
        Ok(rep) => {
            println!(
                "✓ {} ({}): {}/{} arquivos OK | {} ausentes | {} corrompidos",
                g.name,
                app_id,
                rep.ok_files,
                rep.checked_files,
                rep.missing_files.len(),
                rep.corrupt_files.len()
            );
            if !rep.missing_files.is_empty() || !rep.corrupt_files.is_empty() {
                process::exit(2);
            }
        }
        Err(e) => {
            eprintln!("Erro verificando {app_id}: {e}");
            process::exit(1);
        }
    }
}

fn cmd_launch(app_id: u32) {
    let cfg = library::SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(g) = env.games.iter().find(|g| g.app_id == app_id) else {
        eprintln!("AppID {app_id} não encontrado nas bibliotecas locais.");
        process::exit(1);
    };
    let gcfg = cfg.game_cfg(app_id);
    match runner::launch_game(
        g,
        &env,
        &gcfg,
        &cfg.default_proton_id,
        cfg.auto_shutdown_steam_bridge,
    ) {
        Ok(rg) => {
            if rg.mode == library::LaunchModePref::SteamSilentBridge
                && rg.started_steam_ourselves
                && rg.auto_shutdown_steam
            {
                let _ = runner::spawn_detached_bridge_watcher(
                    rg.app_id,
                    rg.exe_basename.as_deref(),
                    false,
                );
            }
            println!(
                "▶ {} ({}) iniciado (PID {} · modo {:?})",
                rg.name,
                rg.app_id,
                rg.pid(),
                rg.mode
            );
        }
        Err(e) => {
            eprintln!("Erro ao iniciar {app_id}: {e}");
            process::exit(1);
        }
    }
}

fn main() {
    soberano_theme_style::init_fast_gtk_env_preserving_glx();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut start_page = ui::StartPage::Library;
    let mut start_layout: Option<library::SteamLayoutMode> = None;
    let mut start_material: Option<String> = None;
    let mut idx = 0usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-steam-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--scan" => {
                cmd_scan();
                return;
            }
            "--verify" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --verify <appid>");
                        process::exit(2);
                    });
                cmd_verify(id);
                return;
            }
            "--verify-json" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --verify-json <appid>");
                        process::exit(2);
                    });
                process::exit(headless::cmd_verify_json(id));
            }
            "--auth-status-json" => {
                process::exit(headless::cmd_auth_status_json());
            }
            "--auth-logout-json" => {
                process::exit(headless::cmd_auth_logout_json());
            }
            "--auth-qr-json" => {
                process::exit(headless::cmd_auth_qr_json());
            }
            "--library-json" => {
                let online = args.iter().skip(idx + 1).any(|a| a == "--online");
                process::exit(headless::cmd_library_json(online));
            }
            "--install" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --install <appid> [--drive <path>] [--progress-json]");
                        process::exit(2);
                    });
                let mut drive: Option<std::path::PathBuf> = None;
                let mut cancel_on_stdin = false;
                let mut j = idx + 2;
                while j < args.len() {
                    if args[j] == "--drive" {
                        drive = args.get(j + 1).map(std::path::PathBuf::from);
                        j += 2;
                    } else if args[j] == "--cancel-on-stdin" {
                        cancel_on_stdin = true;
                        j += 1;
                    } else {
                        j += 1;
                    }
                }
                process::exit(headless::cmd_install_json(id, drive, cancel_on_stdin));
            }
            "--uninstall" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --uninstall <appid> [--json]");
                        process::exit(2);
                    });
                process::exit(headless::cmd_uninstall_json(id));
            }
            "--fetch-art-json" => {
                let ids: Vec<u32> = args
                    .iter()
                    .skip(idx + 1)
                    .filter_map(|s| s.parse::<u32>().ok())
                    .collect();
                process::exit(headless::cmd_fetch_art_json(&ids));
            }
            "--storage-json" => {
                process::exit(storage::cmd_storage_json());
            }
            "--storage-add-library" => {
                let Some(p) = args.get(idx + 1) else {
                    eprintln!("Uso: soberano-steam-rs --storage-add-library <dir> [--json]");
                    process::exit(2);
                };
                process::exit(storage::cmd_storage_add_library(std::path::Path::new(p)));
            }
            "--storage-remove-library" => {
                let Some(p) = args.get(idx + 1) else {
                    eprintln!("Uso: soberano-steam-rs --storage-remove-library <dir> [--json]");
                    process::exit(2);
                };
                process::exit(storage::cmd_storage_remove_library(std::path::Path::new(p)));
            }
            "--storage-mount" => {
                let Some(dev) = args.get(idx + 1) else {
                    eprintln!("Uso: soberano-steam-rs --storage-mount </dev/part> [--json]");
                    process::exit(2);
                };
                process::exit(storage::cmd_storage_mount(dev));
            }
            "--storage-clean-cache" => {
                let Some(p) = args.get(idx + 1) else {
                    eprintln!("Uso: soberano-steam-rs --storage-clean-cache <library_dir> [--json]");
                    process::exit(2);
                };
                process::exit(storage::cmd_storage_clean_cache(std::path::Path::new(p)));
            }
            "--storage-move" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --storage-move <appid> --to <library_dir> [--progress-json]");
                        process::exit(2);
                    });
                let mut dest: Option<std::path::PathBuf> = None;
                let mut cancel_on_stdin = false;
                let mut j = idx + 2;
                while j < args.len() {
                    if args[j] == "--to" {
                        dest = args.get(j + 1).map(std::path::PathBuf::from);
                        j += 2;
                    } else if args[j] == "--cancel-on-stdin" {
                        cancel_on_stdin = true;
                        j += 1;
                    } else {
                        j += 1;
                    }
                }
                let Some(dst) = dest else {
                    eprintln!("Uso: soberano-steam-rs --storage-move <appid> --to <library_dir> [--progress-json]");
                    process::exit(2);
                };
                process::exit(storage::cmd_storage_move_json(id, &dst, cancel_on_stdin));
            }
            "--launch" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --launch <appid>");
                        process::exit(2);
                    });
                cmd_launch(id);
                return;
            }
            "--watch-bridge" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --watch-bridge <appid> [--seen] [--exe <nome>]");
                        process::exit(2);
                    });
                let mut seen = false;
                let mut exe: Option<String> = None;
                let mut j = idx + 2;
                while j < args.len() {
                    match args[j].as_str() {
                        "--seen" => {
                            seen = true;
                            j += 1;
                        }
                        "--exe" => {
                            exe = args.get(j + 1).cloned();
                            j += 2;
                        }
                        _ => j += 1,
                    }
                }
                runner::run_headless_bridge_watcher(id, exe.as_deref(), seen);
                return;
            }
            "--store" => {
                start_page = ui::StartPage::Store;
                idx += 1;
            }
            "--store-app" => {
                let id = args
                    .get(idx + 1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| {
                        eprintln!("Uso: soberano-steam-rs --store-app <appid>");
                        process::exit(2);
                    });
                start_page = ui::StartPage::StoreApp(id);
                idx += 2;
            }
            "--customize" => {
                start_page = ui::StartPage::Customize;
                idx += 1;
            }
            "--layout" => {
                let val = args.get(idx + 1).map(String::as_str).unwrap_or("");
                start_layout = Some(library::SteamLayoutMode::from_slug(val));
                idx += 2;
            }
            "--material" => {
                let val = args.get(idx + 1).map(String::as_str).unwrap_or("auto");
                start_material = Some(
                    soberano_theme_style::SteamMaterial::from_slug(val)
                        .unwrap_or(soberano_theme_style::SteamMaterial::Auto)
                        .slug()
                        .to_string(),
                );
                idx += 2;
            }
            other => {
                eprintln!("Opção desconhecida: {other}");
                print_help();
                process::exit(2);
            }
        }
    }

    let code = ui::run_gui(start_page, start_layout, start_material);
    process::exit(code.into());
}
