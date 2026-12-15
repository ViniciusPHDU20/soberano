mod engine;
mod preview;
mod specs;
mod store;
mod toml_edit;
mod ui;

use std::env;
use std::process;

use crate::engine::{
    apply_external_theme, apply_preset, apply_theme, dotfiles_dir, handle_animations_command,
    handle_scheme_command, handle_shader_command, restore_hud_companion,
};
use crate::specs::{resolve_preset, resolve_theme, PRESETS, THEMES};
use crate::store::{
    fetch_registry, find_installed_external_theme, format_size_mb, install_store_theme,
    list_installed_external_themes, remove_external_theme,
};
use crate::ui::{launch_picker, PickerTab};

fn print_help() {
    println!(
        "soberano-theme-rs {} — Motor nativo Rust de Temas, Barras Wayle, Shaders GLSL e Loja GitHub\n\
         \n\
         Uso:\n\
           soberano-theme-rs                       Abre o Soberano Studio GTK4 (aba Temas)\n\
           soberano-theme-rs <1..23 | nome | ext:slug> Aplica um tema oficial ou instalado da Loja\n\
           soberano-theme-rs preset                Abre o Soberano Studio (aba Barras Wayle)\n\
           soberano-theme-rs preset <1..26 | nome> Aplica um dos 26 presets de barra Wayle\n\
           soberano-theme-rs store                 Abre o Soberano Studio (aba Loja GitHub)\n\
           soberano-theme-rs store list            Lista os temas disponíveis no catálogo remoto\n\
           soberano-theme-rs store install <slug> [--apply] Baixa, valida SHA-256 e instala tema\n\
           soberano-theme-rs store remove <slug>   Remove tema externo instalado\n\
           soberano-theme-rs shader <nome|refresh|off|toggle|toggle-vibrance|toggle-night|menu|status|list>\n\
                                                    Gerencia shaders GLSL adaptativos do Hyprland\n\
           soberano-theme-rs scheme [menu|<esquema>|list]\n\
                                                    Seleciona esquema Matugen e atualiza shaders\n\
           soberano-theme-rs animations [menu|<perfil>|list]\n\
                                                    Seleciona curva de animação Hyprland\n\
           soberano-theme-rs restore-hud           Restaura o HUD secundário do tema/preset ativo\n\
           soberano-theme-rs list [presets]        Lista temas (oficiais + Loja) ou 26 presets\n\
           soberano-theme-rs -h, --help            Exibe esta ajuda\n\
           soberano-theme-rs -V, --version         Exibe a versão",
        env!("CARGO_PKG_VERSION")
    );
}

fn has_wayland() -> bool {
    env::var("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

fn print_themes_list() {
    for t in THEMES {
        println!("{:2} — {:20} ({})", t.id, t.name, t.tagline);
    }
    let ext = list_installed_external_themes();
    if !ext.is_empty() {
        println!("\nTemas instalados da Loja (~/.local/share/soberano/themes):");
        for t in ext {
            println!("ext:{:<20} — {:20} (v{} • {})", t.slug, t.name, t.version, t.author);
        }
    }
}

fn print_presets_list() {
    for p in PRESETS {
        println!("{:2} — {:28} ({})", p.id, p.title, p.summary);
    }
}

fn handle_store_cli(args: &[String]) {
    let sub = args.get(1).map(String::as_str);
    match sub {
        None => {
            if has_wayland() {
                let code = launch_picker(PickerTab::Store);
                process::exit(code.into());
            } else {
                handle_store_list();
            }
        }
        Some("list") => handle_store_list(),
        Some("install") => {
            let Some(slug) = args.get(2) else {
                eprintln!("Uso: soberano-theme-rs store install <slug> [--apply]");
                process::exit(1);
            };
            let apply_after = args.iter().skip(3).any(|a| a == "--apply");
            let (reg, is_custom) = match fetch_registry(true) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("Erro na Loja: {e}");
                    process::exit(1);
                }
            };
            let Some(entry) = reg.themes.iter().find(|t| t.slug == *slug) else {
                eprintln!("Tema '{slug}' não encontrado no catálogo remoto.");
                process::exit(1);
            };
            println!(
                ":: Baixando '{}' ({}) e validando SHA-256...",
                entry.name,
                format_size_mb(entry.size_bytes)
            );
            match install_store_theme(entry, is_custom) {
                Ok(ext) => {
                    println!(
                        "✓ Tema '{}' instalado em {}",
                        ext.name,
                        ext.dir.display()
                    );
                    if apply_after {
                        if let Err(e) = apply_external_theme(&ext) {
                            eprintln!("Erro ao aplicar tema instalado: {e}");
                            process::exit(1);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Falha na instalação: {e}");
                    process::exit(1);
                }
            }
        }
        Some("remove") | Some("uninstall") => {
            let Some(slug) = args.get(2) else {
                eprintln!("Uso: soberano-theme-rs store remove <slug>");
                process::exit(1);
            };
            match remove_external_theme(slug) {
                Ok(was_active) => {
                    println!("✓ Tema externo '{slug}' removido.");
                    if was_active {
                        println!(":: Tema removido estava ativo — restaurando Nordic Slate (#01)...");
                        let _ = apply_theme(&THEMES[0]);
                    }
                }
                Err(e) => {
                    eprintln!("Erro ao remover tema: {e}");
                    process::exit(1);
                }
            }
        }
        Some(other) => {
            eprintln!("Subcomando de loja desconhecido: '{other}'. Use list | install | remove.");
            process::exit(1);
        }
    }
}

fn handle_store_list() {
    let installed = list_installed_external_themes();
    match fetch_registry(false) {
        Ok((reg, _)) => {
            println!(
                "Catálogo Soberano Store (schema {} • {} temas):",
                reg.schema,
                reg.themes.len()
            );
            for t in &reg.themes {
                let st = if installed.iter().any(|i| i.slug == t.slug) {
                    "INSTALADO"
                } else {
                    "DISPONÍVEL"
                };
                println!(
                    "  [{:<10}] {:<22} {:<24} {:>7}  [{}]",
                    st,
                    t.slug,
                    t.name,
                    format_size_mb(t.size_bytes),
                    t.tags.join(", ")
                );
            }
        }
        Err(e) => {
            eprintln!("Aviso da Loja: {e}");
            if !installed.is_empty() {
                println!("Temas da Loja já instalados localmente:");
                for t in installed {
                    println!("  [INSTALADO ] {:<22} {}", t.slug, t.name);
                }
            } else {
                process::exit(1);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-theme-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "list" => {
                if args.get(1).map(String::as_str) == Some("presets") {
                    print_presets_list();
                } else {
                    print_themes_list();
                }
                return;
            }
            "preset" | "--preset" => {
                if let Some(sel) = args.get(1) {
                    let Some(preset) = resolve_preset(sel) else {
                        eprintln!("Preset de barra inválido: {sel}");
                        process::exit(1);
                    };
                    if let Err(e) = apply_preset(preset, true) {
                        eprintln!("Erro ao aplicar preset {}: {e}", preset.id);
                        process::exit(1);
                    }
                } else if has_wayland() {
                    let code = launch_picker(PickerTab::Presets);
                    process::exit(code.into());
                } else {
                    print_presets_list();
                }
                return;
            }
            "store" | "--store" | "loja" => {
                handle_store_cli(&args);
                return;
            }
            "shader" | "--shader" => {
                let action = args.get(1).map(String::as_str).unwrap_or("menu");
                if let Err(e) = handle_shader_command(action, &dotfiles_dir()) {
                    eprintln!("Erro ao gerenciar shader '{action}': {e}");
                    process::exit(1);
                }
                return;
            }
            "scheme" | "--scheme" => {
                let action = args.get(1).map(String::as_str).unwrap_or("menu");
                if let Err(e) = handle_scheme_command(action, &dotfiles_dir()) {
                    eprintln!("Erro ao gerenciar esquema Matugen '{action}': {e}");
                    process::exit(1);
                }
                return;
            }
            "animations" | "--animations" | "anim" => {
                let action = args.get(1).map(String::as_str).unwrap_or("menu");
                if let Err(e) = handle_animations_command(action, &dotfiles_dir()) {
                    eprintln!("Erro ao selecionar animação '{action}': {e}");
                    process::exit(1);
                }
                return;
            }
            "restore-hud" | "--restore-hud" => {
                if let Err(e) = restore_hud_companion(&dotfiles_dir()) {
                    eprintln!("Erro ao restaurar HUD secundário: {e}");
                    process::exit(1);
                }
                return;
            }
            sel => {
                if sel.trim().to_ascii_lowercase().starts_with("ext:") {
                    if let Some(ext) = find_installed_external_theme(sel) {
                        if let Err(e) = apply_external_theme(&ext) {
                            eprintln!("Erro ao aplicar tema externo '{}': {e}", ext.name);
                            process::exit(1);
                        }
                        return;
                    }
                    eprintln!("Tema externo da Loja não encontrado: {sel}");
                    process::exit(1);
                }
                if let Some(theme) = resolve_theme(sel) {
                    if let Err(e) = apply_theme(theme) {
                        eprintln!("Erro ao aplicar tema '{}': {e}", theme.name);
                        process::exit(1);
                    }
                    return;
                }
                if let Some(ext) = find_installed_external_theme(sel) {
                    if let Err(e) = apply_external_theme(&ext) {
                        eprintln!("Erro ao aplicar tema externo '{}': {e}", ext.name);
                        process::exit(1);
                    }
                    return;
                }
                eprintln!("Opção de tema inválida: {sel}");
                process::exit(1);
            }
        }
    }

    if has_wayland() {
        let code = launch_picker(PickerTab::Themes);
        process::exit(code.into());
    } else {
        print_themes_list();
    }
}
