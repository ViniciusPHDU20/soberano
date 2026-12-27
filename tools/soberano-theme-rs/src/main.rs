mod engine;
mod lock_cfg;
mod preview;
mod specs;
mod store;
mod toml_edit;
mod ui;

use std::env;
use std::process;

use crate::engine::{
    apply_external_theme, apply_preset, apply_theme_variant, dotfiles_dir,
    handle_animations_command, handle_scheme_command, handle_shader_command,
    restore_hud_companion,
};
use crate::lock_cfg::{
    load_lock_settings, normalize_lock_theme_value, save_lock_settings, LOCK_PROFILES,
};
use crate::specs::{resolve_preset, resolve_theme, PRESETS, THEMES};
use crate::store::{
    active_variant_dark, fetch_registry, find_installed_external_theme, format_size_mb,
    install_store_theme, is_version_newer, list_installed_external_themes, remove_external_theme,
    upgrade_installed_store_themes,
};
use crate::ui::{launch_picker, launch_picker_with_tool, PickerTab};

fn print_help() {
    println!(
        "soberano-theme-rs {} — Motor nativo Rust de Temas, Barras Wayle, Shaders GLSL e Loja GitHub\n\
         \n\
         Uso:\n\
           soberano-theme-rs                       Abre o Soberano Studio GTK4 (aba Temas)\n\
           soberano-theme-rs <1..23 | nome | ext:slug> [light|dark] Aplica um tema oficial ou instalado da Loja\n\
           soberano-theme-rs variant [toggle|light|dark|status] Alterna a variante claro/escuro do tema ativo\n\
           soberano-theme-rs preset                Abre o Soberano Studio (aba Barras Wayle)\n\
           soberano-theme-rs preset <1..26 | nome> Aplica um dos 26 presets de barra Wayle\n\
           soberano-theme-rs menu                  Abre o Soberano Studio (aba Menu · 20 layouts)\n\
           soberano-theme-rs menu <auto|layout> [auto|material] Define layout e material do launcher\n\
           soberano-theme-rs lock                  Abre o Soberano Studio (aba Bloqueio · 23)\n\
           soberano-theme-rs lock <auto|1..23|slug> Define o tema exclusivo da tela de bloqueio\n\
           soberano-theme-rs steam                 Abre o Soberano Studio (aba Steam · 8 materiais)\n\
           soberano-theme-rs steam <layout> [mat]  Define layout e material do Soberano Steam ao vivo\n\
           soberano-theme-rs ferramentas           Abre o Soberano Studio (aba + Ferramentas · 12)\n\
           soberano-theme-rs ferramentas <slug> [mat] [op] [layout] Define estilo de uma Ferramenta Soberana (ou 'reset')\n\
           soberano-theme-rs store                 Abre o Soberano Studio (aba Loja GitHub)\n\
           soberano-theme-rs store list            Lista os temas disponíveis no catálogo remoto\n\
           soberano-theme-rs store install <slug> [--apply] Baixa, valida SHA-256 e instala tema\n\
           soberano-theme-rs store upgrade [slug] [--quiet] [--no-apply] Atualiza temas instalados\n\
           soberano-theme-rs store remove <slug>   Remove tema externo instalado\n\
           soberano-theme-rs shader <nome|refresh|off|toggle|toggle-vibrance|toggle-night|menu|status|list>\n\
                                                    Gerencia shaders GLSL adaptativos do Hyprland\n\
           soberano-theme-rs scheme [menu|<esquema>|list]\n\
                                                    Seleciona esquema Matugen e atualiza shaders\n\
           soberano-theme-rs animations [menu|<perfil>|list]\n\
                                                    Seleciona curva de animação Hyprland\n\
           soberano-theme-rs restore-hud           Restaura o HUD secundário do tema/preset ativo\n\
           soberano-theme-rs list [presets]        Lista temas (oficiais + Loja) ou 26 presets\n\
           soberano-theme-rs --fullscreen, -f      Abre o Studio em tela cheia (pode combinar com qualquer aba)\n\
           soberano-theme-rs --compact             Abre o Studio em janela compacta centralizada\n\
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
            let dual = if t.has_variant() { " • claro/escuro" } else { "" };
            println!(
                "ext:{:<20} — {:20} (v{} • {}{})",
                t.slug, t.name, t.version, t.author, dual
            );
        }
    }
}

fn print_presets_list() {
    for p in PRESETS {
        println!("{:2} — {:28} ({})", p.id, p.title, p.summary);
    }
}

fn handle_store_cli(args: &[String], fullscreen_override: Option<bool>) {
    let sub = args.get(1).map(String::as_str);
    match sub {
        None => {
            if has_wayland() {
                let code = launch_picker(PickerTab::Store, fullscreen_override);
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
                        if let Err(e) = apply_external_theme(&ext, None) {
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
        Some("upgrade") | Some("update") => handle_store_upgrade(&args[2..]),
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
                        let _ = apply_theme_variant(&THEMES[0], None);
                    }
                }
                Err(e) => {
                    eprintln!("Erro ao remover tema: {e}");
                    process::exit(1);
                }
            }
        }
        Some(other) => {
            eprintln!("Subcomando de loja desconhecido: '{other}'. Use list | install | upgrade | remove.");
            process::exit(1);
        }
    }
}

fn handle_store_upgrade(extra_args: &[String]) {
    let mut quiet = false;
    let mut no_apply = false;
    let mut slug_filter: Option<&str> = None;
    for arg in extra_args {
        match arg.as_str() {
            "--quiet" | "-q" => quiet = true,
            "--no-apply" => no_apply = true,
            other if !other.starts_with('-') && slug_filter.is_none() => slug_filter = Some(other),
            _ => {}
        }
    }

    match upgrade_installed_store_themes(true, slug_filter) {
        Ok(report) => {
            if !quiet {
                if report.checked == 0 {
                    println!("Nenhum tema da Loja instalado localmente.");
                } else if report.updated.is_empty() && report.failed.is_empty() {
                    println!(
                        "✓ {} tema(s) da Loja verificado(s): todos já estão atualizados.",
                        report.checked
                    );
                } else {
                    for (slug, name, ver) in &report.updated {
                        println!("✓ Atualizado: {name} ({slug}) -> v{ver} (SHA-256 OK)");
                    }
                    for (slug, err) in &report.failed {
                        eprintln!("✗ Falha ao atualizar '{slug}': {err}");
                    }
                }
            } else if !report.updated.is_empty() {
                let names: Vec<String> = report
                    .updated
                    .iter()
                    .map(|(slug, _, ver)| format!("{slug}@v{ver}"))
                    .collect();
                println!("Loja Soberano atualizada: {}", names.join(", "));
            }

            if !no_apply {
                if let Some(ref active_slug) = report.active_updated {
                    if let Some(ext) = find_installed_external_theme(active_slug) {
                        if let Err(e) = apply_external_theme(&ext, None) {
                            if !quiet {
                                eprintln!("Aviso: falha ao reaplicar tema ativo '{active_slug}': {e}");
                            }
                        }
                    }
                }
            }

            if !report.failed.is_empty() && !quiet {
                process::exit(1);
            }
        }
        Err(e) => {
            if quiet {
                return;
            }
            eprintln!("Erro ao atualizar Loja: {e}");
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
                let local = installed.iter().find(|i| i.slug == t.slug);
                let st = match local {
                    Some(loc) if is_version_newer(&t.version, &loc.version) => "ATUALIZÁVEL",
                    Some(_) => "INSTALADO",
                    None => "DISPONÍVEL",
                };
                println!(
                    "  [{:<11}] {:<22} {:<24} v{:<7} {:>7}  [{}]",
                    st,
                    t.slug,
                    t.name,
                    t.version,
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

fn parse_variant_arg(extra: Option<&String>) -> Result<Option<bool>, String> {
    match extra.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None => Ok(None),
        Some("dark") | Some("escuro") => Ok(Some(true)),
        Some("light") | Some("claro") => Ok(Some(false)),
        Some(other) => Err(format!(
            "Variante inválida '{other}'. Use: soberano-theme-rs <tema|ext:slug> [light|dark]"
        )),
    }
}

fn handle_variant_cli(extra_args: &[String]) {
    let active_ext = match soberano_theme_style::active_external_slug() {
        Some(slug) => match find_installed_external_theme(&slug) {
            Some(ext) => Some(ext),
            None => {
                eprintln!("Tema externo ativo '{slug}' não encontrado.");
                process::exit(1);
            }
        },
        None => None,
    };
    let active_theme = if active_ext.is_none() {
        let id = soberano_theme_style::active_theme_id();
        Some(THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0]))
    } else {
        None
    };
    let action = extra_args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "toggle".to_string());
    let current = active_variant_dark();
    let target_dark = match action.as_str() {
        "toggle" | "alternar" | "switch" => !current,
        "dark" | "escuro" | "on" => true,
        "light" | "claro" | "off" => false,
        "status" => {
            if let Some(ref ext) = active_ext {
                println!(
                    "{} ({}) — variante ativa: {}",
                    ext.name,
                    ext.slug,
                    if current { "escuro" } else { "claro" }
                );
            } else if let Some(theme) = active_theme {
                println!(
                    "{} (#{:02}) — variante ativa: {}",
                    theme.name,
                    theme.id,
                    if current { "escuro" } else { "claro" }
                );
            }
            return;
        }
        other => {
            eprintln!(
                "Uso: soberano-theme-rs variant [toggle|light|dark|status] (recebido: '{other}')"
            );
            process::exit(1);
        }
    };
    if let Some(ext) = active_ext {
        let base_dark = !ext.matugen_light;
        if target_dark != base_dark && !ext.has_variant() {
            eprintln!(
                "O tema '{}' ({}) não possui variante {} instalada.",
                ext.name,
                ext.slug,
                if target_dark { "escura" } else { "clara" }
            );
            process::exit(1);
        }
        if let Err(e) = apply_external_theme(&ext, Some(target_dark)) {
            eprintln!("Erro ao alternar variante do tema '{}': {e}", ext.name);
            process::exit(1);
        }
    } else if let Some(theme) = active_theme {
        if let Err(e) = apply_theme_variant(theme, Some(target_dark)) {
            eprintln!("Erro ao alternar variante do tema '{}': {e}", theme.name);
            process::exit(1);
        }
    }
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let mut fullscreen_override: Option<bool> = None;
    let mut initial_tool: Option<String> = None;
    let mut args: Vec<String> = Vec::with_capacity(raw_args.len());
    let mut idx = 0usize;
    while idx < raw_args.len() {
        match raw_args[idx].as_str() {
            "--fullscreen" | "-f" => fullscreen_override = Some(true),
            "--compact" | "--windowed" => fullscreen_override = Some(false),
            "--tool" | "--ferramenta" => {
                idx += 1;
                if let Some(slug) = raw_args.get(idx) {
                    initial_tool = Some(slug.clone());
                }
            }
            _ => args.push(raw_args[idx].clone()),
        }
        idx += 1;
    }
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
                    let code = launch_picker(PickerTab::Presets, fullscreen_override);
                    process::exit(code.into());
                } else {
                    print_presets_list();
                }
                return;
            }
            "menu" | "--menu" | "launcher" | "--launcher" => {
                if let Some(sel) = args.get(1) {
                    if let Err(e) = soberano_theme_style::write_launcher_layout_setting(sel) {
                        eprintln!("Erro ao salvar layout do menu: {e}");
                        process::exit(1);
                    }
                    if let Some(mat) = args.get(2) {
                        if let Err(e) = soberano_theme_style::write_launcher_material_setting(mat) {
                            eprintln!("Erro ao salvar material do menu: {e}");
                            process::exit(1);
                        }
                    }
                    let cur_l = soberano_theme_style::read_launcher_layout_setting();
                    let cur_m = soberano_theme_style::read_launcher_material_setting();
                    println!("✓ Menu configurado: layout='{cur_l}' material='{cur_m}'");
                } else if has_wayland() {
                    let code = launch_picker(PickerTab::Menu, fullscreen_override);
                    process::exit(code.into());
                } else {
                    let cur_l = soberano_theme_style::read_launcher_layout_setting();
                    let cur_m = soberano_theme_style::read_launcher_material_setting();
                    println!("Menu atual: layout='{cur_l}' material='{cur_m}'");
                    println!("\nArquiteturas ({}):", soberano_theme_style::LAUNCHER_LAYOUTS.len());
                    for lm in soberano_theme_style::LAUNCHER_LAYOUTS {
                        println!("  {:<16} — {:<20} {}", lm.slug, lm.title, lm.summary);
                    }
                    println!("\nMateriais de superfície ({} + auto):", soberano_theme_style::LAUNCHER_MATERIALS.len());
                    for mm in soberano_theme_style::LAUNCHER_MATERIALS {
                        println!("  {:<16} — {:<18} {}", mm.slug, mm.title, mm.summary);
                    }
                }
                return;
            }
            "lock" | "--lock" | "bloqueio" => {
                if let Some(sel) = args.get(1) {
                    let mut cfg = load_lock_settings();
                    cfg.theme = normalize_lock_theme_value(sel);
                    match save_lock_settings(&cfg) {
                        Ok(path) => {
                            crate::engine::sync_greeter_cache_now();
                            println!(
                                "✓ Tela de bloqueio configurada para '{}' em {}",
                                cfg.theme,
                                path.display()
                            );
                        }
                        Err(e) => {
                            eprintln!("Erro ao salvar config da tela de bloqueio: {e}");
                            process::exit(1);
                        }
                    }
                } else if has_wayland() {
                    let code = launch_picker(PickerTab::Lock, fullscreen_override);
                    process::exit(code.into());
                } else {
                    let cfg = load_lock_settings();
                    println!(
                        "Tela de bloqueio atual: theme='{}' ambient={} fps={} mode='{}'",
                        cfg.theme, cfg.ambient, cfg.fps, cfg.bg_mode
                    );
                    for lp in LOCK_PROFILES {
                        let name = THEMES
                            .iter()
                            .find(|t| t.id == lp.id)
                            .map(|t| t.name)
                            .unwrap_or(lp.style);
                        println!(
                            "{:2} — {:20} [{:<19}] {} ({})",
                            lp.id, name, lp.style, lp.architecture, lp.fx_badge
                        );
                    }
                }
                return;
            }
            "steam" | "--steam" => {
                if let Some(layout_arg) = args.get(1) {
                    let norm_l = soberano_theme_style::normalize_steam_layout_slug(layout_arg);
                    if let Err(e) = soberano_theme_style::write_steam_layout_setting(norm_l) {
                        eprintln!("Erro ao salvar layout do Soberano Steam: {e}");
                        process::exit(1);
                    }
                    if let Some(mat_arg) = args.get(2) {
                        let mat = soberano_theme_style::SteamMaterial::from_slug(mat_arg)
                            .unwrap_or(soberano_theme_style::SteamMaterial::Auto);
                        if let Err(e) = soberano_theme_style::write_steam_material_setting(mat.slug()) {
                            eprintln!("Erro ao salvar material do Soberano Steam: {e}");
                            process::exit(1);
                        }
                        println!(
                            "✓ Soberano Steam configurado: layout='{norm_l}' material='{}' (hot-reload ao vivo)",
                            mat.slug()
                        );
                    } else {
                        println!("✓ Soberano Steam configurado: layout='{norm_l}' (hot-reload ao vivo)");
                    }
                } else if has_wayland() {
                    let code = launch_picker(PickerTab::Steam, fullscreen_override);
                    process::exit(code.into());
                } else {
                    let cur_l = soberano_theme_style::read_steam_layout_setting()
                        .unwrap_or_else(|| "classic".to_string());
                    let cur_m = soberano_theme_style::read_steam_material_setting()
                        .unwrap_or_else(|| "auto".to_string());
                    println!("Soberano Steam atual: layout='{cur_l}' material='{cur_m}'");
                    println!("\nLayouts ({}):", soberano_theme_style::STEAM_LAYOUTS.len());
                    for l in soberano_theme_style::STEAM_LAYOUTS {
                        println!("  {:<12} — {:<22} {}", l.slug, l.title, l.summary);
                    }
                    println!("\nMateriais 100% Matugen ({}):", soberano_theme_style::STEAM_MATERIALS.len());
                    for m in soberano_theme_style::STEAM_MATERIALS {
                        println!("  {:<16} — {:<20} {}", m.slug, m.title, m.summary);
                    }
                }
                return;
            }
            "ferramentas" | "--ferramentas" | "tools" | "--tools" | "apps" | "--apps" => {
                if let Some(arg1) = args.get(1) {
                    if arg1 == "reset" {
                        if let Err(e) = soberano_theme_style::reset_all_app_theme_overrides() {
                            eprintln!("Erro ao resetar estilos das Ferramentas Soberanas: {e}");
                            process::exit(1);
                        }
                        println!("✓ Todas as Ferramentas Soberanas voltaram a seguir o Tema do Sistema.");
                        return;
                    }
                    let Some(meta) = soberano_theme_style::SUITE_APPS
                        .iter()
                        .find(|a| a.slug == arg1.trim().to_ascii_lowercase())
                    else {
                        eprintln!("Ferramenta Soberana desconhecida: '{arg1}'. Disponíveis:");
                        for a in soberano_theme_style::SUITE_APPS {
                            eprintln!("  {:<10} — {}", a.slug, a.title);
                        }
                        process::exit(1);
                    };
                    let mut ov = soberano_theme_style::read_app_theme_override(meta.slug);
                    if let Some(mat_s) = args.get(2) {
                        ov.material = soberano_theme_style::SuiteMaterial::from_slug(mat_s)
                            .unwrap_or(soberano_theme_style::SuiteMaterial::Auto);
                    }
                    if let Some(op_s) = args.get(3) {
                        if op_s.eq_ignore_ascii_case("auto") {
                            ov.opacity = None;
                        } else if let Ok(v) = op_s.parse::<u8>() {
                            ov.opacity = Some(v.clamp(65, 100));
                        }
                    }
                    if let Some(lay_s) = args.get(4) {
                        ov.layout = if lay_s.eq_ignore_ascii_case("auto") {
                            None
                        } else {
                            Some(lay_s.to_ascii_lowercase())
                        };
                    }
                    if let Err(e) = soberano_theme_style::write_app_theme_override(meta.slug, &ov) {
                        eprintln!("Erro ao salvar override de '{}': {e}", meta.slug);
                        process::exit(1);
                    }
                    println!(
                        "✓ {} atualizado: material='{}' opacity={:?} layout={:?}",
                        meta.title,
                        ov.material.slug(),
                        ov.opacity,
                        ov.layout
                    );
                } else if has_wayland() {
                    let code = launch_picker_with_tool(
                        PickerTab::Apps,
                        fullscreen_override,
                        initial_tool,
                    );
                    process::exit(code.into());
                } else {
                    println!("Ferramentas Soberanas personalizáveis (Tema do Sistema por padrão + estilo próprio opcional):");
                    for a in soberano_theme_style::SUITE_APPS {
                        let ov = soberano_theme_style::read_app_theme_override(a.slug);
                        let state = if ov.is_default() {
                            "Tema do Sistema".to_string()
                        } else {
                            format!("material={} opacity={:?}", ov.material.slug(), ov.opacity)
                        };
                        println!("  {:<10} — {:<22} [{}]", a.slug, a.title, state);
                    }
                }
                return;
            }
            "store" | "--store" | "loja" => {
                handle_store_cli(&args, fullscreen_override);
                return;
            }
            "variant" | "--variant" => {
                handle_variant_cli(&args[1..]);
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
                let variant = match parse_variant_arg(args.get(1)) {
                    Ok(v) => v,
                    Err(msg) => {
                        eprintln!("{msg}");
                        process::exit(1);
                    }
                };
                if sel.trim().to_ascii_lowercase().starts_with("ext:") {
                    if let Some(ext) = find_installed_external_theme(sel) {
                        if let Err(e) = apply_external_theme(&ext, variant) {
                            eprintln!("Erro ao aplicar tema externo '{}': {e}", ext.name);
                            process::exit(1);
                        }
                        return;
                    }
                    eprintln!("Tema externo da Loja não encontrado: {sel}");
                    process::exit(1);
                }
                if let Some(theme) = resolve_theme(sel) {
                    if let Err(e) = apply_theme_variant(theme, variant) {
                        eprintln!("Erro ao aplicar tema '{}': {e}", theme.name);
                        process::exit(1);
                    }
                    return;
                }
                if let Some(ext) = find_installed_external_theme(sel) {
                    if let Err(e) = apply_external_theme(&ext, variant) {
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
        let code = launch_picker(PickerTab::Themes, fullscreen_override);
        process::exit(code.into());
    } else {
        print_themes_list();
    }
}
