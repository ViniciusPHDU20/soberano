//! Soberano Files (`soberano-files-rs`)
//! Lightweight, modular, 100% Matugen-adaptive Linux file manager in Rust + GTK4.

mod config;
mod fs_model;
mod fs_ops;
mod item_obj;
mod preview;
mod style;
mod ui;
mod volumes;

use config::{config_path, FilesConfig, FilesLayout, FilesMaterial, ViewMode};
use fs_model::human_size;
use std::env;
use std::path::PathBuf;
use std::process;
use ui::LaunchOptions;

fn print_help() {
    println!(
        "soberano-files-rs {} — Soberano Files (Gerenciador de Arquivos Nativo em Rust + GTK4)\n\
         \n\
         Uso:\n\
           soberano-files-rs [PASTA...]               Abre uma ou mais pastas (cada uma em sua aba)\n\
           soberano-files-rs --select <ARQUIVO>       Abre a pasta pai selecionando o arquivo\n\
           soberano-files-rs --dual                   Inicia com Painel Duplo (F3) ativado\n\
           soberano-files-rs --preview                Inicia com painel Quick Look (Espaço) aberto\n\
           soberano-files-rs --view <modo>            Inicia no modo: list | grid | compact\n\
           soberano-files-rs --layout <slug>          Layout: auto | clean | compact | studio | cyber\n\
           soberano-files-rs --material <slug>        Material: auto | prism-glass | deck-oled | cyber-hud | carbon-forge | blueprint-cad | editorial-paper | phosphor-crt | matte-studio\n\
           soberano-files-rs --probe                  Diagnóstico de locais, volumes, tema e config\n\
           soberano-files-rs -h, --help               Exibe esta ajuda\n\
           soberano-files-rs -V, --version            Exibe a versão",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_probe() {
    let cfg = FilesConfig::load();
    let st = soberano_theme_style::ThemeUiStyle::active();
    println!("soberano-files-rs {}", env!("CARGO_PKG_VERSION"));
    println!("  config: {}", config_path().display());
    println!(
        "  tema ativo: #{} ({}) | light={} | layout={} | material={} | view={}",
        st.theme_id,
        st.display_name,
        soberano_theme_style::is_light_theme_active(),
        cfg.layout.slug(),
        cfg.material.slug(),
        cfg.view_mode.as_str()
    );
    println!("  terminal detectado: {}", volumes::detect_terminal(&cfg.terminal_cmd));
    println!("  locais:");
    for pl in volumes::standard_places() {
        println!("    - {:18} {}", pl.label, pl.path.display());
    }
    println!("  volumes montados:");
    for m in volumes::list_mounts() {
        let sp = m
            .space
            .map(|s| format!(" ({} livres / {})", human_size(s.free_bytes), human_size(s.total_bytes)))
            .unwrap_or_default();
        println!("    - {:20} {}{}", m.name, m.root.display(), sp);
    }
}

fn main() {
    soberano_theme_style::init_fast_gtk_env_preserving_glx();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut paths = Vec::new();
    let mut select_path = None;
    let mut dual_pane = None;
    let mut show_preview = None;
    let mut open_appearance = false;
    let mut layout_override = None;
    let mut material_override = None;
    let mut view_override = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("soberano-files-rs {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--probe" => {
                run_probe();
                return;
            }
            "--dual" => {
                dual_pane = Some(true);
            }
            "--preview" => {
                show_preview = Some(true);
            }
            "--appearance" => {
                open_appearance = true;
            }
            "--select" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    select_path = Some(PathBuf::from(p));
                } else {
                    eprintln!("Uso: soberano-files-rs --select <caminho>");
                    process::exit(2);
                }
            }
            "--view" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| ViewMode::from_str(s)) {
                    view_override = Some(v);
                } else {
                    eprintln!("Modo --view inválido. Use: list | grid | compact");
                    process::exit(2);
                }
            }
            "--layout" => {
                i += 1;
                if let Some(l) = args.get(i).and_then(|s| FilesLayout::from_slug(s)) {
                    layout_override = Some(l);
                } else {
                    eprintln!("Layout inválido. Use: auto | clean | compact | studio | cyber");
                    process::exit(2);
                }
            }
            "--material" => {
                i += 1;
                if let Some(m) = args.get(i).and_then(|s| FilesMaterial::from_slug(s)) {
                    material_override = Some(m);
                } else {
                    eprintln!(
                        "Material inválido. Use: auto | prism-glass | deck-oled | cyber-hud | carbon-forge | blueprint-cad | editorial-paper | phosphor-crt | matte-studio"
                    );
                    process::exit(2);
                }
            }
            other if !other.starts_with('-') => {
                let p = if let Some(rest) = other.strip_prefix("file://") {
                    PathBuf::from(rest)
                } else {
                    PathBuf::from(other)
                };
                paths.push(p);
            }
            unknown => {
                eprintln!("Opção desconhecida: {unknown} (use --help)");
                process::exit(2);
            }
        }
        i += 1;
    }

    let code = ui::run(LaunchOptions {
        paths,
        select_path,
        dual_pane,
        show_preview,
        open_appearance,
        layout_override,
        material_override,
        view_override,
    });
    process::exit(code);
}
