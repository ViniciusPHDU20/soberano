//! Soberano Files (`soberano-files-rs`)
//! Lightweight, modular, 100% Matugen-adaptive Linux file manager in Rust + GTK4.

mod archive_trash;
mod config;
mod dialogs;
mod fs_model;
mod fs_ops;
mod item_obj;
mod power_dialogs;
mod power_tools;
mod preview;
mod security_dialogs;
mod style;
mod ui;
mod vault;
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
           soberano-files-rs --layout <slug>          Layout: auto | clean | compact | studio | cyber | commander | gallery | focus | bottom-bar | right-sidebar\n\
           soberano-files-rs --material <slug>        Material: auto | prism-glass | deck-oled | cyber-hud | carbon-forge | blueprint-cad | editorial-paper | phosphor-crt | matte-studio\n\
           soberano-files-rs --properties <CAMINHO>   Abre direto a janela de Propriedades do item\n\
           soberano-files-rs --prefs                  Abre direto a janela de Preferências\n\
           soberano-files-rs --shortcuts              Abre direto o guia de Atalhos\n\
           soberano-files-rs --disk-usage             Abre direto o Analisador de Espaço em Disco\n\
           soberano-files-rs --search                 Abre direto a Busca Avançada e Conteúdo\n\
           soberano-files-rs --vault-new              Abre direto a criação de Cofre Soberano (.svault)\n\
           soberano-files-rs --connect                Abre direto Conectar ao Servidor Remoto\n\
           soberano-files-rs --compress               Abre direto a Compactação Pro (AES-256)\n\
           soberano-files-rs --bulk-rename            Abre direto a Renomeação em Lote\n\
           soberano-files-rs --compare                Abre direto a Comparação de Pastas (A ↔ B)\n\
           soberano-files-rs --inspect-archive <ARQ>  Abre direto o Inspetor de Compactado\n\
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
    println!("  discos e volumes:");
    for m in volumes::list_mounts() {
        let state = if m.is_mounted { "montado" } else { "desmontado" };
        let mp = m
            .root
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "—".to_string());
        let dev = m.device.as_deref().unwrap_or("gvfs");
        let fs = m.fstype.as_deref().unwrap_or("?");
        let sp = m
            .space
            .map(|s| format!(" ({} livres / {})", human_size(s.free_bytes), human_size(s.total_bytes)))
            .or_else(|| m.size_bytes.map(|sz| format!(" ({})", human_size(sz))))
            .unwrap_or_default();
        println!("    - {:18} [{}] {:14} {:6} {}{}", m.name, state, dev, fs, mp, sp);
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
    let mut open_properties = None;
    let mut open_prefs = false;
    let mut open_shortcuts = false;
    let mut open_disk_usage = false;
    let mut open_search = false;
    let mut open_vault_new = false;
    let mut open_connect = false;
    let mut open_compress = false;
    let mut open_bulk_rename = false;
    let mut open_compare = false;
    let mut open_inspect_archive = None;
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
            "--prefs" => {
                open_prefs = true;
            }
            "--shortcuts" => {
                open_shortcuts = true;
            }
            "--disk-usage" => {
                open_disk_usage = true;
            }
            "--search" => {
                open_search = true;
            }
            "--vault-new" => {
                open_vault_new = true;
            }
            "--connect" => {
                open_connect = true;
            }
            "--compress" => {
                open_compress = true;
            }
            "--bulk-rename" => {
                open_bulk_rename = true;
            }
            "--compare" => {
                open_compare = true;
            }
            "--inspect-archive" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    open_inspect_archive = Some(PathBuf::from(p));
                } else {
                    eprintln!("Uso: soberano-files-rs --inspect-archive <caminho>");
                    process::exit(2);
                }
            }
            "--properties" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    open_properties = Some(PathBuf::from(p));
                } else {
                    eprintln!("Uso: soberano-files-rs --properties <caminho>");
                    process::exit(2);
                }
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
        open_properties,
        open_prefs,
        open_shortcuts,
        open_disk_usage,
        open_search,
        open_vault_new,
        open_connect,
        open_compress,
        open_bulk_rename,
        open_compare,
        open_inspect_archive,
        layout_override,
        material_override,
        view_override,
    });
    process::exit(code);
}
