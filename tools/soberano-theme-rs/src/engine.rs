//! Pure-Rust theme bundle, Wayle bar preset, Hyprland gap/blur, HUD companion,
//! icon theme, and adaptive GLSL shader execution engine.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::specs::{
    resolve_preset, HudCompanion, PresetSpec, ThemeSpec, BAR_DEFAULTS, PRESETS,
};
use crate::store::{write_active_variant, ExternalTheme, ACTIVE_VARIANT_FILE};
use crate::toml_edit::{replace_bar_layout, update_kitty_opacity, update_toml_table, upsert_ini_key};

pub fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn cache_dir() -> PathBuf {
    env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".cache"))
}

pub fn runtime_dir() -> PathBuf {
    env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn data_dir() -> PathBuf {
    env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".local/share"))
}

pub fn config_dir() -> PathBuf {
    env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".config"))
}

pub fn dotfiles_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe().and_then(fs::canonicalize) {
        if let Some(root) = exe.parent().and_then(|d| d.parent()) {
            if root.join("config/wayle/config.toml").is_file() {
                return root.to_path_buf();
            }
        }
    }
    home_dir().join("dotfiles")
}

pub fn read_active_theme_id() -> u8 {
    fs::read_to_string(cache_dir().join("soberano_active_theme.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .filter(|&id| (1..=23).contains(&id))
        .unwrap_or(1)
}

pub fn read_active_preset_id() -> u8 {
    fs::read_to_string(cache_dir().join("soberano_wayle_preset.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .filter(|&id| (1..=26).contains(&id))
        .unwrap_or(2)
}

fn has_wayland() -> bool {
    env::var("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

fn has_hyprland() -> bool {
    env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn write_file_ensuring_dir(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório {}: {e}", parent.display()))?;
    }
    fs::write(path, content).map_err(|e| format!("Falha ao gravar {}: {e}", path.display()))
}

pub fn apply_matugen_scheme(scheme: &str, dotfiles: &Path) -> Result<(), String> {
    let scheme = scheme.trim();
    const SCHEMES: &[(&str, &str)] = &[
        ("tonal-spot", "Equilibrado (Material You Default)"),
        ("vibrant", "Alta saturação e destaque"),
        ("expressive", "Contraste ousado e dramático"),
        ("fidelity", "Fiel às cores exatas do wallpaper"),
        ("content", "Adaptativo à cor dominante"),
        ("fruit-salad", "Multi-colorido dinâmico"),
        ("rainbow", "Espectro cromático amplo"),
        ("neutral", "Sóbrio e minimalista"),
        ("monochrome", "Monocromático puro"),
    ];
    if !SCHEMES.iter().any(|(k, _)| *k == scheme) {
        return Err(format!("Esquema Matugen inválido: '{scheme}'"));
    }

    let cache = cache_dir();
    write_file_ensuring_dir(&cache.join("soberano_matugen_scheme.txt"), &format!("{scheme}\n"))?;

    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(cur) = fs::read_to_string(&wayle_cfg) {
        let scheme_val = format!("\"{scheme}\"");
        let next = update_toml_table(&cur, "styling", &[("matugen-scheme", &scheme_val)]);
        let _ = fs::write(&wayle_cfg, next);
    }

    let fallback_wp = dotfiles.join("wallpapers/Anime-City-Night.webp");
    let mut img = fs::read_to_string(cache.join("soberano_wallpaper.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| fallback_wp.clone());
    if !img.is_file() {
        let webp = img.with_extension("webp");
        if webp.is_file() {
            img = webp;
        }
    }
    if !img.is_file() {
        img = fallback_wp;
    }

    let contrast = fs::read_to_string(cache.join("soberano_matugen_contrast.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.0".to_string());

    if img.is_file() {
        let img_s = img.to_string_lossy().into_owned();
        let scheme_arg = format!("scheme-{scheme}");
        let is_light = fs::read_to_string(cache.join("soberano_matugen_light.txt"))
            .ok()
            .map(|s| s.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let mode_arg = if is_light { "light" } else { "dark" };
        if let Ok(out) = Command::new("matugen")
            .args([
                "image",
                &img_s,
                "--source-color-index",
                "0",
                "-t",
                &scheme_arg,
                "-m",
                mode_arg,
                "--prefer",
                "saturation",
                "--contrast",
                &contrast,
                "-j",
                "hex",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() && !out.stdout.is_empty() {
                let json_str = String::from_utf8_lossy(&out.stdout);
                let _ = write_file_ensuring_dir(&cache.join("wayle/matugen-colors.json"), &json_str);
            }
        }
        // Reload Soberano Bar live with updated Matugen palette (<5 ms)
        let bar_bin = dotfiles.join("scripts/soberano-bar-rs");
        if bar_bin.is_file() {
            run_quiet(&bar_bin.to_string_lossy(), &["reload"]);
        }
        // Re-tint active adaptive GLSL screen shader to the updated Matugen palette
        let _ = apply_shader("refresh", dotfiles);
    }

    run_quiet(
        "notify-send",
        &[
            "-u",
            "low",
            "-a",
            "Soberano",
            "󰏘 Esquema Matugen",
            &format!("Ativado: {scheme}"),
        ],
    );
    Ok(())
}

pub fn handle_scheme_command(action: &str, dotfiles: &Path) -> Result<(), String> {
    const SCHEMES: &[(&str, &str)] = &[
        ("tonal-spot", "Equilibrado (Material You Default)"),
        ("vibrant", "Alta saturação e destaque"),
        ("expressive", "Contraste ousado e dramático"),
        ("fidelity", "Fiel às cores exatas do wallpaper"),
        ("content", "Adaptativo à cor dominante"),
        ("fruit-salad", "Multi-colorido dinâmico"),
        ("rainbow", "Espectro cromático amplo"),
        ("neutral", "Sóbrio e minimalista"),
        ("monochrome", "Monocromático puro"),
    ];

    let act = action.trim();
    if act == "list" {
        for (k, d) in SCHEMES {
            println!("{k:<12} — {d}");
        }
        return Ok(());
    }
    if act.is_empty() || act == "menu" {
        let current = fs::read_to_string(cache_dir().join("soberano_matugen_scheme.txt"))
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "vibrant".to_string());
        let mut payload = String::new();
        for (k, d) in SCHEMES {
            let mark = if *k == current { "👉" } else { "  " };
            payload.push_str(&format!("{mark} {k:<12} — {d}\n"));
        }
        let launcher = dotfiles.join("scripts/soberano-launcher-rs");
        let dmenu_bin = if launcher.is_file() {
            launcher.to_string_lossy().into_owned()
        } else {
            "fuzzel".to_string()
        };
        let mut child = Command::new(&dmenu_bin)
            .args(["--dmenu", "-p", "󰏘 Matugen Scheme ❯ ", "-w", "54", "-l", "9"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao abrir seletor dmenu: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload.as_bytes());
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("Falha ao ler seleção do fuzzel: {e}"))?;
        if !out.status.success() {
            return Ok(());
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        let clean = raw
            .trim()
            .strip_prefix("👉 ")
            .or_else(|| raw.trim().strip_prefix("   "))
            .unwrap_or(raw.trim());
        let Some(chosen) = clean.split_whitespace().next() else {
            return Ok(());
        };
        return apply_matugen_scheme(chosen, dotfiles);
    }
    apply_matugen_scheme(act, dotfiles)
}

pub(crate) fn sort_animation_profiles(stems: &mut [String]) {
    stems.sort_by(|a, b| {
        let na = a
            .split_once('.')
            .and_then(|(p, _)| p.trim().parse::<u32>().ok())
            .unwrap_or(999);
        let nb = b
            .split_once('.')
            .and_then(|(p, _)| p.trim().parse::<u32>().ok())
            .unwrap_or(999);
        na.cmp(&nb).then_with(|| a.cmp(b))
    });
}

pub fn handle_animations_command(action: &str, dotfiles: &Path) -> Result<(), String> {
    let anims_dir = dotfiles.join("config/hypr/animations");
    let target_lua = dotfiles.join("config/hypr/config/animations.lua");
    let state_file = cache_dir().join("soberano_animation.txt");

    let mut stems: Vec<String> = fs::read_dir(&anims_dir)
        .map_err(|e| format!("Falha ao ler {}: {e}", anims_dir.display()))?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("lua") {
                p.file_stem().and_then(|s| s.to_str()).map(str::to_string)
            } else {
                None
            }
        })
        .collect();
    sort_animation_profiles(&mut stems);

    let clean_label = |stem: &str| -> String {
        stem.split_once(". ")
            .map(|(_, rest)| rest.to_string())
            .unwrap_or_else(|| stem.to_string())
    };

    let act = action.trim();
    if act == "list" {
        for s in &stems {
            println!("{s}");
        }
        return Ok(());
    }

    let selected_stem = if act.is_empty() || act == "menu" {
        let current = fs::read_to_string(&state_file)
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "2. Smooth-Fluid".to_string());
        let mut payload = String::new();
        for s in &stems {
            let lbl = clean_label(s);
            let mark = if *s == current || lbl == current {
                "👉"
            } else {
                "  "
            };
            payload.push_str(&format!("{mark} {lbl}\n"));
        }
        let lines_arg = stems.len().clamp(4, 16).to_string();
        let launcher = dotfiles.join("scripts/soberano-launcher-rs");
        let dmenu_bin = if launcher.is_file() {
            launcher.to_string_lossy().into_owned()
        } else {
            "fuzzel".to_string()
        };
        let mut child = Command::new(&dmenu_bin)
            .args([
                "--dmenu",
                "--index",
                "-p",
                "󰑮 Animações ❯ ",
                "-w",
                "42",
                "-l",
                &lines_arg,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao abrir seletor dmenu: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload.as_bytes());
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("Falha ao ler seleção do fuzzel: {e}"))?;
        if !out.status.success() {
            return Ok(());
        }
        let idx = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<usize>()
            .ok();
        let Some(chosen) = idx.and_then(|i| stems.get(i)) else {
            return Ok(());
        };
        chosen.clone()
    } else {
        stems
            .iter()
            .find(|s| s.eq_ignore_ascii_case(act) || clean_label(s).eq_ignore_ascii_case(act))
            .cloned()
            .ok_or_else(|| format!("Perfil de animação inválido: '{act}'"))?
    };

    let src = anims_dir.join(format!("{selected_stem}.lua"));
    fs::copy(&src, &target_lua)
        .map_err(|e| format!("Falha ao copiar {}: {e}", src.display()))?;
    write_file_ensuring_dir(&state_file, &format!("{selected_stem}\n"))?;
    if has_hyprland() {
        run_quiet("hyprctl", &["reload"]);
    }
    let lbl = clean_label(&selected_stem);
    run_quiet(
        "notify-send",
        &[
            "-u",
            "low",
            "-a",
            "Soberano",
            "󰑮 Animações Hyprland",
            &format!("Perfil: {lbl}"),
        ],
    );
    Ok(())
}

// ============================================================================
// Adaptive GLSL Shader Engine (pure Rust replacement for awk/sed in shader-manager.sh)
// ============================================================================

pub fn parse_matugen_hex_colors(colors_css: &str) -> Option<([f64; 3], [f64; 3])> {
    let mut acc_hex: Option<&str> = None;
    let mut fg_hex: Option<&str> = None;
    for line in colors_css.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("@define-color accent_color ") {
            acc_hex = Some(rest.trim_end_matches(';').trim().trim_start_matches('#'));
        } else if let Some(rest) = t.strip_prefix("@define-color window_fg_color ") {
            fg_hex = Some(rest.trim_end_matches(';').trim().trim_start_matches('#'));
        }
    }
    let acc = parse_rgb_hex(acc_hex?)?;
    let fg = fg_hex.and_then(parse_rgb_hex).unwrap_or([0.910, 0.925, 0.949]);
    Some((acc, fg))
}

fn parse_rgb_hex(hex: &str) -> Option<[f64; 3]> {
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f64 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f64 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f64 / 255.0;
    Some([r, g, b])
}

pub fn render_adaptive_shader_source(src: &str, acc: [f64; 3], fg: [f64; 3]) -> Option<String> {
    let adaptive = src.contains("ALCHEMY_GOLD")
        || src.contains("PORTAL_LIME")
        || src.contains("SOBERANO_ACCENT")
        || src.contains("const vec3  INK")
        || src.contains("const vec3 INK");
    if !adaptive {
        return None;
    }
    let hi = [
        acc[0] * 0.58 + fg[0] * 0.42,
        acc[1] * 0.58 + fg[1] * 0.42,
        acc[2] * 0.58 + fg[2] * 0.42,
    ];
    let acc_vec = format!("vec3({:.4}, {:.4}, {:.4})", acc[0], acc[1], acc[2]);
    let hi_vec = format!("vec3({:.4}, {:.4}, {:.4})", hi[0], hi[1], hi[2]);

    let mut out: Vec<String> = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with("const vec3 ALCHEMY_GOLD = ") {
            out.push(format!("const vec3 ALCHEMY_GOLD = {hi_vec};"));
        } else if t.starts_with("const vec3 EMBER_CRIMSON = ") {
            out.push(format!("const vec3 EMBER_CRIMSON = {acc_vec};"));
        } else if t.starts_with("const vec3 PORTAL_LIME = ") {
            out.push(format!("const vec3 PORTAL_LIME = {acc_vec};"));
        } else if t.starts_with("const vec3 PORTAL_CYAN = ") {
            out.push(format!("const vec3 PORTAL_CYAN = {hi_vec};"));
        } else if t.starts_with("const vec3 SOBERANO_ACCENT = ") {
            out.push(format!("const vec3 SOBERANO_ACCENT = {acc_vec};"));
        } else if t.starts_with("const vec3 SOBERANO_HIGHLIGHT = ") {
            out.push(format!("const vec3 SOBERANO_HIGHLIGHT = {hi_vec};"));
        } else if t.starts_with("const vec3") && t.contains("INK") && t.contains('=') {
            out.push(format!("const vec3  INK          = {hi_vec};"));
        } else {
            out.push(line.to_string());
        }
    }
    let mut joined = out.join("\n");
    joined.push('\n');
    Some(joined)
}

pub struct ShaderEntry {
    pub slug: &'static str,
    pub label: &'static str,
    pub title: &'static str,
}

pub const SHADER_CATALOG: &[ShaderEntry] = &[
    ShaderEntry { slug: "off", label: "󰌪 Desativar (Off)", title: "Shaders Desativados" },
    ShaderEntry { slug: "vibrance", label: "󰏘 Vibrance Pop (Cores Vivas & Contraste)", title: "Vibrance & Contrast Pop" },
    ShaderEntry { slug: "night-warm", label: "󰖔 Modo Noturno (Filtro Luz Azul 3600K)", title: "Modo Noturno (Filtro Azul)" },
    ShaderEntry { slug: "cyberpunk", label: "󰢩 Cyberpunk Neon (Chroma & Retícula)", title: "Cyberpunk Neon Chroma" },
    ShaderEntry { slug: "crt-retro", label: "󰑋 Retro CRT (Scanlines & Distorção)", title: "Retro CRT Scanlines" },
    ShaderEntry { slug: "monochrome", label: "󰄄 Cinema Monocromático (Black & White)", title: "Cinema Monocromático" },
    ShaderEntry { slug: "soft-bloom", label: "󰔎 Soft Dream Glow (Bloom Suave)", title: "Soft Dream Bloom" },
    ShaderEntry { slug: "blueprint", label: "󰕮 Blueprint (Moldura Técnica de Prancha)", title: "Blueprint Prancha Técnica" },
    ShaderEntry { slug: "washi-zen", label: "󱗿 Washi Zen (Fibra & Borda Sumi)", title: "Washi Zen (Papel & Moldura Sumi)" },
    ShaderEntry { slug: "frost-lens", label: "󰜗 Frost Lens (Lente Glacial)", title: "Frost Lens (Borda Glacial)" },
    ShaderEntry { slug: "eclipse-corona", label: "󰃜 Eclipse Corona (Retícula Carmesim)", title: "Eclipse Corona (Retícula Carmesim)" },
    ShaderEntry { slug: "swiss-grid", label: "󰗆 Swiss Grid (Marcas de Corte Editorial)", title: "Swiss Grid (Marcas de Corte)" },
    ShaderEntry { slug: "stealth-noir", label: "󰯈 Stealth Noir (Noir Tático)", title: "Stealth Noir (Noir Tático)" },
    ShaderEntry { slug: "portal-c137", label: "🌀 Portal C-137 (Lente Interdimensional)", title: "Portal C-137 (Lente Interdimensional)" },
    ShaderEntry { slug: "baphomet-sigil", label: "⛧ Baphomet Sigil (Grimório & Ouro Alquímico)", title: "Baphomet Sigil (Grimório & Ouro Alquímico)" },
    ShaderEntry { slug: "chronos-astrolabe", label: "󰥔 Chronos Astrolabe (Arcos Celestes)", title: "Chronos Astrolabe (Arcos Celestes & Meridianos)" },
    ShaderEntry { slug: "radar-sonar", label: "󰐷 Radar Sonar (Retícula Abissal)", title: "Radar Sonar (Retícula & Escala Abissal)" },
    ShaderEntry { slug: "origami-paper", label: "󰈙 Origami Paper (Dobras & Washi)", title: "Origami Paper (Dobras de Canto & Fibra Washi)" },
    ShaderEntry { slug: "synthwave-tape", label: "󰀥 Synthwave Tape (Rack Hi-Fi)", title: "Synthwave Tape (Rack Analógico & Tracking)" },
    ShaderEntry { slug: "biolum-reef", label: "󰖌 Biolum Reef (Cáusticas Abissais)", title: "Biolum Reef (Cáusticas Abissais Bioluminescentes)" },
];

pub fn shader_title(slug: &str) -> &str {
    SHADER_CATALOG
        .iter()
        .find(|e| e.slug == slug)
        .map(|e| e.title)
        .unwrap_or(slug)
}

pub fn read_current_shader() -> String {
    let state_file = home_dir().join(".config/hypr/.current_shader");
    fs::read_to_string(state_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "off".to_string())
}

fn shader_exists(name: &str, dotfiles: &Path) -> bool {
    if name.is_empty() || name == "off" {
        return false;
    }
    if Path::new(name).is_absolute() {
        return Path::new(name).is_file();
    }
    home_dir()
        .join(".config/hypr/shaders")
        .join(format!("{name}.frag"))
        .is_file()
        || dotfiles
            .join("config/hypr/shaders")
            .join(format!("{name}.frag"))
            .is_file()
}

pub fn compute_toggle_target(current: &str, last: Option<&str>, last_exists: bool) -> String {
    if !current.is_empty() && current != "off" {
        return "off".to_string();
    }
    match last.map(str::trim) {
        Some(l) if !l.is_empty() && l != "off" && last_exists => l.to_string(),
        _ => "vibrance".to_string(),
    }
}

fn notify_shader(summary: &str, body: &str, timeout_ms: &str, critical: bool) {
    let mut args = vec!["-a", "Hyprland Shaders", "-i", "video-display"];
    if critical {
        args.extend_from_slice(&["-u", "critical"]);
    }
    args.extend_from_slice(&[summary, body, "-t", timeout_ms]);
    run_quiet("notify-send", &args);
}

pub fn handle_shader_command(action: &str, dotfiles: &Path) -> Result<(), String> {
    let action = action.trim();
    match action {
        "refresh" => apply_shader("refresh", dotfiles),
        "status" => {
            println!("{}", read_current_shader());
            Ok(())
        }
        "list" => {
            for entry in SHADER_CATALOG {
                println!("{:<20} — {}", entry.slug, entry.title);
            }
            Ok(())
        }
        "off" | "" => {
            apply_shader("off", dotfiles)?;
            notify_shader("Shaders Desativados", "Pós-processamento desativado.", "2000", false);
            Ok(())
        }
        "toggle" | "toggle-last" => {
            let current = read_current_shader();
            let last = fs::read_to_string(home_dir().join(".config/hypr/.last_shader")).ok();
            let last_valid = last
                .as_deref()
                .map(|s| shader_exists(s.trim(), dotfiles))
                .unwrap_or(false);
            let target = compute_toggle_target(&current, last.as_deref(), last_valid);
            apply_shader(&target, dotfiles)?;
            if target == "off" {
                notify_shader("Shaders Desativados", "Pós-processamento desativado.", "2000", false);
            } else {
                notify_shader("Shader Reativado", &format!("Shader ativo: {target}"), "1800", false);
            }
            Ok(())
        }
        "toggle-vibrance" => {
            let target = if read_current_shader() == "vibrance" {
                "off"
            } else {
                "vibrance"
            };
            handle_shader_command(target, dotfiles)
        }
        "toggle-night" => {
            let target = if read_current_shader() == "night-warm" {
                "off"
            } else {
                "night-warm"
            };
            handle_shader_command(target, dotfiles)
        }
        "menu" => {
            let current = read_current_shader();
            let prompt = format!("󰌪 Shaders GLSL [{current}] ❯ ");
            let launcher = dotfiles.join("scripts/soberano-launcher-rs");
            let dmenu_bin = if launcher.is_file() {
                launcher.to_string_lossy().into_owned()
            } else {
                "fuzzel".to_string()
            };
            let mut child = Command::new(&dmenu_bin)
                .args(["--dmenu", "--index", "-p", &prompt, "-w", "58", "-l", "20"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Falha ao abrir seletor dmenu: {e}"))?;

            if let Some(mut stdin) = child.stdin.take() {
                let mut payload = String::new();
                for entry in SHADER_CATALOG {
                    payload.push_str(entry.label);
                    payload.push('\n');
                }
                let _ = stdin.write_all(payload.as_bytes());
            }
            let out = child
                .wait_with_output()
                .map_err(|e| format!("Falha ao ler seleção do fuzzel: {e}"))?;
            if !out.status.success() {
                return Ok(());
            }
            let raw_idx = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Ok(idx) = raw_idx.parse::<usize>() {
                if let Some(entry) = SHADER_CATALOG.get(idx) {
                    return handle_shader_command(entry.slug, dotfiles);
                }
            }
            Ok(())
        }
        other => match apply_shader(other, dotfiles) {
            Ok(()) => {
                let _ = shader_title(other);
                Ok(())
            }
            Err(e) => {
                notify_shader(
                    "Erro de Shader",
                    &format!("Arquivo não encontrado: {other}"),
                    "3000",
                    true,
                );
                Err(e)
            }
        },
    }
}

pub fn apply_shader(shader_name: &str, dotfiles: &Path) -> Result<(), String> {
    apply_shader_inner(shader_name, dotfiles, true)
}

fn apply_shader_inner(shader_name: &str, dotfiles: &Path, live_eval: bool) -> Result<(), String> {
    let hypr_cfg = home_dir().join(".config/hypr");
    let state_file = hypr_cfg.join(".current_shader");
    let last_file = hypr_cfg.join(".last_shader");
    let shader_name = shader_name.trim();

    if shader_name.is_empty() || shader_name == "off" {
        if let Ok(prev) = fs::read_to_string(&state_file) {
            let p = prev.trim();
            if !p.is_empty() && p != "off" {
                let _ = write_file_ensuring_dir(&last_file, &format!("{p}\n"));
            }
        }
        let _ = fs::remove_file(cache_dir().join("soberano_active_shader.frag"));
        if live_eval && has_hyprland() {
            run_quiet("hyprctl", &["eval", r#"hl.config({ decoration = { screen_shader = "" } })"#]);
        }
        let _ = write_file_ensuring_dir(&state_file, "off\n");
        return Ok(());
    }

    if shader_name == "refresh" {
        let cur = fs::read_to_string(&state_file).unwrap_or_default();
        let cur = cur.trim();
        if !cur.is_empty() && cur != "off" {
            return apply_shader_inner(cur, dotfiles, live_eval);
        }
        return Ok(());
    }

    let src_path = if Path::new(shader_name).is_absolute() && Path::new(shader_name).is_file() {
        PathBuf::from(shader_name)
    } else {
        let candidate_user = hypr_cfg.join("shaders").join(format!("{shader_name}.frag"));
        let candidate_repo = dotfiles.join("config/hypr/shaders").join(format!("{shader_name}.frag"));
        if candidate_user.is_file() {
            candidate_user
        } else if candidate_repo.is_file() {
            candidate_repo
        } else {
            return Err(format!("Shader não encontrado: {shader_name}.frag"));
        }
    };

    let mut effective_path = src_path.clone();
    let rendered_dst = cache_dir().join("soberano_active_shader.frag");
    let mut wrote_adaptive = false;
    let colors_css_path = home_dir().join(".config/gtk-4.0/colors.css");
    if let (Ok(frag_src), Ok(css_src)) = (fs::read_to_string(&src_path), fs::read_to_string(&colors_css_path)) {
        if let Some((acc, fg)) = parse_matugen_hex_colors(&css_src) {
            if let Some(rendered) = render_adaptive_shader_source(&frag_src, acc, fg) {
                if write_file_ensuring_dir(&rendered_dst, &rendered).is_ok() {
                    effective_path = rendered_dst.clone();
                    wrote_adaptive = true;
                }
            }
        }
    }
    if !wrote_adaptive {
        let _ = fs::remove_file(&rendered_dst);
    }

    if live_eval && has_hyprland() {
        let eval_lua = format!(
            r#"hl.config({{ decoration = {{ screen_shader = "{}" }} }})"#,
            effective_path.display()
        );
        run_quiet("hyprctl", &["eval", &eval_lua]);
    }
    let _ = write_file_ensuring_dir(&state_file, &format!("{shader_name}\n"));
    let _ = write_file_ensuring_dir(&last_file, &format!("{shader_name}\n"));
    Ok(())
}

// ============================================================================
// Icon Theme Synchronization
// ============================================================================

fn resolve_gtk_theme_name(is_light: bool) -> &'static str {
    let want_light = is_light
        && (Path::new("/usr/share/themes/adw-gtk3").is_dir()
            || home_dir().join(".local/share/themes/adw-gtk3").is_dir());
    if is_light {
        if want_light {
            "adw-gtk3"
        } else {
            "Adwaita"
        }
    } else if Path::new("/usr/share/themes/adw-gtk3-dark").is_dir()
        || home_dir().join(".local/share/themes/adw-gtk3-dark").is_dir()
    {
        "adw-gtk3-dark"
    } else {
        "Adwaita-dark"
    }
}

fn ensure_gtk_palette_files(is_light: bool) -> (&'static str, &'static str) {
    let gtk_theme = resolve_gtk_theme_name(is_light);
    let prefer_dark_val = if is_light { "0" } else { "1" };
    let color_scheme_val = if is_light { "prefer-light" } else { "prefer-dark" };

    for gver in [".config/gtk-3.0", ".config/gtk-4.0"] {
        let dir = home_dir().join(gver);
        let css_path = dir.join("gtk.css");
        let cur_css = fs::read_to_string(&css_path).unwrap_or_default();
        let mut next_css = cur_css.clone();
        if !next_css.contains("colors.css") {
            next_css = if next_css.trim().is_empty() {
                "@import url(\"colors.css\");\n".to_string()
            } else {
                format!("@import url(\"colors.css\");\n{next_css}")
            };
        }
        if !next_css.contains("soberano-theme.css") {
            if !next_css.ends_with('\n') && !next_css.is_empty() {
                next_css.push('\n');
            }
            next_css.push_str("@import url(\"soberano-theme.css\");\n");
        }
        if next_css != cur_css || !css_path.is_file() {
            let _ = write_file_ensuring_dir(&css_path, &next_css);
        }

        let ini_path = dir.join("settings.ini");
        let cur_ini = fs::read_to_string(&ini_path).unwrap_or_default();
        let next_ini = upsert_ini_key(
            &cur_ini,
            "gtk-application-prefer-dark-theme",
            prefer_dark_val,
            "=",
            Some("[Settings]"),
        );
        let next_ini = upsert_ini_key(
            &next_ini,
            "gtk-theme-name",
            gtk_theme,
            "=",
            Some("[Settings]"),
        );
        if next_ini != cur_ini || !ini_path.is_file() {
            let _ = write_file_ensuring_dir(&ini_path, &next_ini);
        }
    }
    (gtk_theme, color_scheme_val)
}

/// Applies GTK/icon/Qt settings files without blocking on dconf/gsettings,
/// returning the resolved icon theme name so gsettings can run once in parallel.
fn apply_icon_theme_files(requested: &str, dotfiles: &Path, is_light: bool) -> String {
    let mut theme = requested.to_string();
    let exists = |name: &str| {
        Path::new("/usr/share/icons").join(name).is_dir()
            || home_dir().join(".local/share/icons").join(name).is_dir()
    };
    if !exists(&theme) {
        let fallback_list = if is_light {
            ["Papirus-Light", "Papirus", "Adwaita", "hicolor", "Papirus-Dark"]
        } else {
            ["Papirus-Dark", "Papirus", "breeze-dark", "Adwaita", "hicolor"]
        };
        for cand in fallback_list {
            if exists(cand) {
                theme = cand.to_string();
                break;
            }
        }
    }

    ensure_gtk_palette_files(is_light);

    for gtk_dir in [".config/gtk-3.0/settings.ini", ".config/gtk-4.0/settings.ini"] {
        let p = home_dir().join(gtk_dir);
        let cur = fs::read_to_string(&p).unwrap_or_default();
        let next = upsert_ini_key(&cur, "gtk-icon-theme-name", &theme, "=", Some("[Settings]"));
        if next != cur || !p.is_file() {
            let _ = write_file_ensuring_dir(&p, &next);
        }
    }

    let fuzzel_cfg = dotfiles.join("config/fuzzel/fuzzel.ini");
    if let Ok(cur) = fs::read_to_string(&fuzzel_cfg) {
        let next = upsert_ini_key(&cur, "icon-theme", &theme, "=", None);
        if next != cur {
            let _ = fs::write(&fuzzel_cfg, next);
        }
    }

    for qt_rel in [".config/qt5ct/qt5ct.conf", ".config/qt6ct/qt6ct.conf"] {
        let p = home_dir().join(qt_rel);
        if let Ok(cur) = fs::read_to_string(&p) {
            let next = upsert_ini_key(&cur, "icon_theme", &theme, "=", None);
            if next != cur {
                let _ = fs::write(&p, next);
            }
        }
    }
    theme
}

/// Applies all dconf/gsettings interface keys once (plus the GTK3 theme bounce
/// so already-open GTK3 windows re-parse fresh Matugen `colors.css`).
fn sync_gsettings_bundle(icon_theme: &str, is_light: bool) {
    let target = resolve_gtk_theme_name(is_light);
    let color_scheme_val = if is_light { "prefer-light" } else { "prefer-dark" };
    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "color-scheme", color_scheme_val],
    );
    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "icon-theme", icon_theme],
    );
    if has_wayland() {
        let bounce = if is_light { "Adwaita" } else { "Adwaita-dark" };
        if target != bounce {
            run_quiet("gsettings", &["set", "org.gnome.desktop.interface", "gtk-theme", bounce]);
        }
    }
    run_quiet(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "gtk-theme", target],
    );
}

// ============================================================================
// Wayle Bar Preset Engine (replaces 1,880-line WayleBarPresetSelect.sh + Python)
// ============================================================================

fn query_hud_unit_states(units: &[&str]) -> Vec<(String, bool, bool)> {
    let mut args = vec!["--user", "show", "--property=Id,ActiveState,LoadState"];
    args.extend_from_slice(units);
    let Ok(out) = Command::new("systemctl")
        .args(&args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut res = Vec::new();
    for block in text.split("\n\n") {
        let mut id = String::new();
        let mut active = String::new();
        let mut load = String::new();
        for line in block.lines() {
            if let Some(v) = line.strip_prefix("Id=") {
                id = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("ActiveState=") {
                active = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("LoadState=") {
                load = v.trim().to_string();
            }
        }
        if !id.is_empty() {
            let is_active = !matches!(active.as_str(), "inactive" | "failed" | "");
            let is_loaded = load != "not-found" && !load.is_empty();
            let is_failed = active == "failed";
            res.push((id, is_active || is_loaded, is_failed));
        }
    }
    res
}

fn stop_hud_companions() {
    let units = ["soberano-cockpit-bar", "soberano-draft-ruler", "soberano-theme-hud"];
    let states = query_hud_unit_states(&units);
    let active_units: Vec<String> = states
        .iter()
        .filter(|(_, loaded_or_active, _)| *loaded_or_active)
        .map(|(id, _, _)| id.clone())
        .collect();
    let failed_units: Vec<String> = states
        .iter()
        .filter(|(_, _, failed)| *failed)
        .map(|(id, _, _)| id.clone())
        .collect();

    for u in &active_units {
        run_quiet("systemctl", &["--user", "stop", u]);
    }

    // Kill any stray non-watch HUD processes directly via /proc
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            let cmd_path = entry.path().join("cmdline");
            let Ok(bytes) = fs::read(&cmd_path) else {
                continue;
            };
            let cmdline = String::from_utf8_lossy(&bytes).replace('\0', " ");
            let is_target = cmdline.contains("soberano-cockpit-bar")
                || (cmdline.contains("soberano-draft-ruler") && !cmdline.contains("--watch"))
                || (cmdline.contains("soberano-theme-hud") && cmdline.contains("--hud"));
            if is_target {
                run_quiet("kill", &[&pid.to_string()]);
            }
        }
    }

    // Only poll if at least one transient unit was actually loaded/active
    if !active_units.is_empty() {
        let refs: Vec<&str> = active_units.iter().map(String::as_str).collect();
        for _ in 0..20 {
            let cur = query_hud_unit_states(&refs);
            if cur.iter().all(|(_, busy, _)| !*busy) {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
    }

    for u in failed_units.iter().chain(active_units.iter()) {
        run_quiet("systemctl", &["--user", "reset-failed", u]);
    }
}

fn start_hud_companion(companion: HudCompanion, dotfiles: &Path) {
    if !has_wayland() {
        return;
    }
    match companion {
        HudCompanion::None => {}
        HudCompanion::CockpitBar => {
            let bin = dotfiles.join("scripts/soberano-cockpit-bar-rs");
            if bin.is_file() {
                let b = bin.to_string_lossy().to_string();
                run_quiet(
                    "systemd-run",
                    &[
                        "--user",
                        "--collect",
                        "--property=StartLimitIntervalSec=0",
                        "--setenv=__GLX_VENDOR_LIBRARY_NAME=",
                        "--setenv=GDK_BACKEND=wayland",
                        "--setenv=GSK_RENDERER=cairo",
                        "--setenv=GDK_DISABLE=vulkan,gl,dmabuf",
                        "--unit=soberano-cockpit-bar",
                        &b,
                    ],
                );
            }
        }
        HudCompanion::DraftRuler => {
            let bin = dotfiles.join("scripts/soberano-draft-ruler-rs");
            if bin.is_file() {
                let b = bin.to_string_lossy().to_string();
                run_quiet(
                    "systemd-run",
                    &[
                        "--user",
                        "--collect",
                        "--property=StartLimitIntervalSec=0",
                        "--setenv=__GLX_VENDOR_LIBRARY_NAME=",
                        "--setenv=GDK_BACKEND=wayland",
                        "--setenv=GSK_RENDERER=cairo",
                        "--setenv=GDK_DISABLE=vulkan,gl,dmabuf",
                        "--unit=soberano-draft-ruler",
                        &b,
                    ],
                );
            }
        }
        HudCompanion::ThemeHud(mode) => start_theme_hud_by_slug(mode, dotfiles),
    }
}

fn start_theme_hud_by_slug(mode: &str, dotfiles: &Path) {
    if !has_wayland() {
        return;
    }
    let bin = dotfiles.join("scripts/soberano-theme-hud-rs");
    if bin.is_file() {
        let b = bin.to_string_lossy().to_string();
        run_quiet(
            "systemd-run",
            &[
                "--user",
                "--collect",
                "--property=StartLimitIntervalSec=0",
                "--setenv=__GLX_VENDOR_LIBRARY_NAME=",
                "--setenv=GDK_BACKEND=wayland",
                "--setenv=GSK_RENDERER=cairo",
                "--setenv=GDK_DISABLE=vulkan,gl,dmabuf",
                "--unit=soberano-theme-hud",
                &b,
                "--hud",
                mode,
            ],
        );
    }
}

fn start_hud_by_slug(slug: &str, dotfiles: &Path) {
    match slug {
        "none" | "off" => {}
        "cockpit" => start_hud_companion(HudCompanion::CockpitBar, dotfiles),
        "ruler" => start_hud_companion(HudCompanion::DraftRuler, dotfiles),
        other => start_theme_hud_by_slug(other, dotfiles),
    }
}

fn resolve_hud_slug(ext_hud: Option<&str>, preset_text: Option<&str>) -> Option<String> {
    if let Some(raw) = ext_hud {
        let s = raw.trim().to_ascii_lowercase();
        if matches!(s.as_str(), "none" | "off") {
            return None;
        }
        if !s.is_empty() {
            return Some(s);
        }
    }
    let preset = resolve_preset(preset_text?.trim())?;
    match preset.hud_companion {
        HudCompanion::None => None,
        HudCompanion::CockpitBar => Some("cockpit".to_string()),
        HudCompanion::DraftRuler => Some("ruler".to_string()),
        HudCompanion::ThemeHud(mode) => Some(mode.to_string()),
    }
}

/// Restores the active theme/preset secondary HUD companion cleanly at session boot
/// without duplicating preset -> HUD mappings in shell scripts.
pub fn restore_hud_companion(dotfiles: &Path) -> Result<(), String> {
    if !has_wayland() {
        return Ok(());
    }
    let cache = cache_dir();
    let ext_hud = fs::read_to_string(cache.join("soberano_active_ext_theme.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .and_then(|slug| crate::store::find_installed_external_theme(&slug))
        .and_then(|ext| ext.hud_mode);
    let preset_txt = fs::read_to_string(cache.join("soberano_wayle_preset.txt")).ok();

    stop_hud_companions();
    if let Some(slug) = resolve_hud_slug(ext_hud.as_deref(), preset_txt.as_deref()) {
        start_hud_by_slug(&slug, dotfiles);
    }
    Ok(())
}

pub fn apply_preset(preset: &PresetSpec, notify: bool) -> Result<(), String> {
    apply_preset_inner(preset, notify, true, true, true)
}

fn apply_preset_inner(
    preset: &PresetSpec,
    notify: bool,
    manage_hud: bool,
    reload_bar: bool,
    live_eval: bool,
) -> Result<(), String> {
    let dotfiles = dotfiles_dir();
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    let wayle_runtime = dotfiles.join("config/wayle/runtime.toml");

    write_file_ensuring_dir(
        &cache_dir().join("soberano_wayle_preset.txt"),
        &format!("{}\n", preset.id),
    )?;

    // Clear stale runtime overrides so config.toml is authoritative
    let _ = fs::write(&wayle_runtime, "\n");

    let cfg_src = fs::read_to_string(&wayle_cfg)
        .map_err(|e| format!("Falha ao ler {}: {e}", wayle_cfg.display()))?;

    // Merge BAR_DEFAULTS + typed enum fields + preset overrides
    let mut bar_kvs: Vec<(&str, &str)> = Vec::with_capacity(BAR_DEFAULTS.len() + preset.bar_overrides.len() + 4);
    for &(k, v) in BAR_DEFAULTS {
        bar_kvs.push((k, v));
    }
    let mut upsert_bar = |k: &'static str, v: &'static str| {
        if let Some(slot) = bar_kvs.iter_mut().find(|(ek, _)| *ek == k) {
            slot.1 = v;
        } else {
            bar_kvs.push((k, v));
        }
    };
    upsert_bar("location", preset.location.as_toml());
    upsert_bar("rounding", preset.rounding.as_toml());
    upsert_bar("button-rounding", preset.button_rounding.as_toml());
    upsert_bar("button-group-rounding", preset.button_group_rounding.as_toml());
    for &(k, v) in preset.bar_overrides {
        upsert_bar(k, v);
    }

    let mut cfg = update_toml_table(&cfg_src, "bar", &bar_kvs);
    cfg = replace_bar_layout(&cfg, preset.layout);

    for &(mod_name, kvs) in preset.modules {
        let tbl = format!("modules.{mod_name}");
        cfg = update_toml_table(&cfg, &tbl, kvs);
    }

    // Bind native Rust dashboard to both primary & secondary clicks on dashboard module
    cfg = update_toml_table(
        &cfg,
        "modules.dashboard",
        &[
            ("left-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'\""),
            ("right-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'\""),
            ("middle-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-overview.sh'\""),
        ],
    );

    // Sync Wayle popover rounding (never "full" which clips tall menus in GTK4)
    cfg = update_toml_table(
        &cfg,
        "styling",
        &[("rounding", preset.hypr.styling_rounding().as_toml())],
    );

    if !cfg.ends_with('\n') {
        cfg.push('\n');
    }
    fs::write(&wayle_cfg, cfg)
        .map_err(|e| format!("Falha ao gravar {}: {e}", wayle_cfg.display()))?;

    // Sync Hyprland gaps, rounding, border, and blur
    let h = preset.hypr;
    let gaps_lua = format!(
        "-- Dynamic Hyprland Visuals (Auto-adapted to Wayle Preset {})\n\
         DYNAMIC_GAPS_IN = {}\n\
         DYNAMIC_GAPS_OUT = {}\n\
         DYNAMIC_ROUNDING = {}\n\
         DYNAMIC_BORDER_SIZE = {}\n\
         DYNAMIC_BORDER_ANGLE = {}\n\
         DYNAMIC_INACTIVE_OPACITY = {}\n\
         DYNAMIC_BLUR_ENABLED = {}\n\
         DYNAMIC_BLUR_SIZE = {}\n\
         DYNAMIC_BLUR_PASSES = {}\n\
         DYNAMIC_BLUR_XRAY = {}\n",
        preset.id,
        h.gaps_in,
        h.gaps_out,
        h.rounding,
        h.border_size,
        h.border_angle,
        h.inactive_opacity,
        if h.blur_enabled { "true" } else { "false" },
        h.blur_size,
        h.blur_passes,
        if h.blur_xray { "true" } else { "false" },
    );
    write_file_ensuring_dir(&dotfiles.join("config/hypr/config/gaps_dynamic.lua"), &gaps_lua)?;

    if live_eval && has_hyprland() {
        let eval_str = format!(
            "hl.config({{ general = {{ gaps_in = {}, gaps_out = {}, border_size = {} }}, decoration = {{ rounding = {}, inactive_opacity = {}, blur = {{ enabled = {}, size = {}, passes = {}, xray = {} }} }} }})",
            h.gaps_in,
            h.gaps_out,
            h.border_size,
            h.rounding,
            h.inactive_opacity,
            if h.blur_enabled { "true" } else { "false" },
            h.blur_size,
            h.blur_passes,
            if h.blur_xray { "true" } else { "false" },
        );
        run_quiet("hyprctl", &["eval", &eval_str]);
    }

    // Sync Wayle custom SCSS partial (+ per-theme typography override when present)
    let styles_dir = dotfiles.join("config/wayle/styles");
    let partial_file = styles_dir.join(format!("_{}.scss", preset.scss_partial));
    let has_font_partial = styles_dir.join("_theme_font.scss").is_file();
    let mut index_scss = String::from(
        "// Custom Wayle styles. Anything here overrides the built-in styling.\n\
         @import \"icons_depth\";\n",
    );
    if !preset.scss_partial.is_empty() && partial_file.is_file() {
        index_scss.push_str(&format!("@import \"{}\";\n", preset.scss_partial));
    }
    if has_font_partial {
        index_scss.push_str("@import \"theme_font\";\n");
    }
    let _ = write_file_ensuring_dir(&styles_dir.join("index.scss"), &index_scss);

    // Manage secondary Cairo/GTK4 HUD companions (skipped when caller launches after Matugen)
    if manage_hud {
        stop_hud_companions();
        start_hud_companion(preset.hud_companion, &dotfiles);
    }

    // Reload Soberano Shell bar live (<5 ms, zero restart) or start soberano-bar.service in Wayland
    if reload_bar {
        let bar_bin = dotfiles.join("scripts/soberano-bar-rs");
        let bar_bin_s = bar_bin.to_string_lossy().to_string();
        let bar_reloaded = bar_bin.is_file() && run_quiet(&bar_bin_s, &["reload"]);
        if !bar_reloaded {
            let bar_active = run_quiet("systemctl", &["--user", "is-active", "--quiet", "soberano-bar.service"]);
            let wayle_active = run_quiet("systemctl", &["--user", "is-active", "--quiet", "wayle.service"]);
            if bar_active || has_wayland() {
                if wayle_active {
                    run_quiet("systemctl", &["--user", "stop", "wayle.service"]);
                }
                run_quiet("systemctl", &["--user", "reset-failed", "soberano-bar.service"]);
                run_quiet("systemctl", &["--user", "restart", "soberano-bar.service"]);
            } else if wayle_active {
                run_quiet("systemctl", &["--user", "reset-failed", "wayle.service"]);
                run_quiet("systemctl", &["--user", "restart", "wayle.service"]);
            }
        }
    }

    if notify {
        // Track whether user explicitly mixed a different bar layout onto the current theme
        let active_theme_id = fs::read_to_string(cache_dir().join("soberano_active_theme.txt"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok());
        let custom_flag = cache_dir().join("soberano_theme_custom.txt");
        let custom_note = active_theme_id
            .and_then(|tid| crate::specs::THEMES.iter().find(|t| t.id == tid))
            .filter(|t| t.wayle_preset != preset.id)
            .map(|t| t.name);
        let msg = if let Some(tname) = custom_note {
            let _ = write_file_ensuring_dir(
                &custom_flag,
                &format!("theme={tname}\npreset={}\n", preset.id),
            );
            format!("Layout {} — {} (custom sobre {tname})", preset.id, preset.title)
        } else {
            let _ = fs::remove_file(&custom_flag);
            format!("Layout {} — {} sincronizado", preset.id, preset.title)
        };
        run_quiet(
            "notify-send",
            &["-u", "low", "-a", "Soberano", "󰕮 Wayle & Hyprland", &msg],
        );
    }

    Ok(())
}

// ============================================================================
// Unified Soberano Theme Bundle Apply (replaces soberano-theme.sh)
// ============================================================================

fn sync_wayle_icons(_dotfiles: &Path, _dash_icon: &str) {
    // soberano-bar-rs resolves SVG icons directly from dotfiles/config/wayle/icons/
    // and ~/.local/share/wayle/icons/ without spawning external icon-cache daemons.
}

/// Synchronizes the active theme's unique typography across Cairo HUDs, Wayle SCSS,
/// Fuzzel launcher, Kitty (strictly monospace), and scoped file manager CSS (Nemo/Nautilus).
fn sync_theme_typography(font_stack: &str, card_radius: u16, dotfiles: &Path) {
    let primary = soberano_theme_style::primary_font_name(font_stack);
    let _ = write_file_ensuring_dir(
        &cache_dir().join(soberano_theme_style::ACTIVE_FONT_FILE),
        &format!("{primary}\n"),
    );

    let radius = card_radius.min(8);
    let gtk3_override = format!(
        "/* Managed automatically by soberano-theme-rs — Nemo / GTK3 theme sync */\n\
         window.nemo-window,\n\
         window.nemo-window treeview,\n\
         window.nemo-window iconview,\n\
         window.nemo-window .nemo-pathbar-button,\n\
         window.nemo-window statusbar {{\n\
             font-family: {font_stack};\n\
         }}\n\
         window.nemo-window .nemo-pathbar-button,\n\
         window.nemo-window .primary-toolbar button,\n\
         window.nemo-window .view:selected {{\n\
             border-radius: {radius}px;\n\
         }}\n\
         window.nemo-window .rubberband,\n\
         window.nemo-window rubberband,\n\
         rubberband,\n\
         .rubberband {{\n\
             border: 1px solid @accent_color;\n\
             background-color: alpha(@accent_color, 0.18);\n\
             background-image: none;\n\
             border-radius: 3px;\n\
             outline: none;\n\
             box-shadow: none;\n\
         }}\n"
    );
    let _ = write_file_ensuring_dir(
        &home_dir().join(".config/gtk-3.0/soberano-theme.css"),
        &gtk3_override,
    );

    let gtk4_override = format!(
        "/* Managed automatically by soberano-theme-rs — Nautilus / GTK4 file manager sync */\n\
         window.nautilus-window {{\n\
             font-family: {font_stack};\n\
         }}\n\
         window.nautilus-window rubberband,\n\
         filechooser rubberband {{\n\
             border: 1px solid @accent_color;\n\
             background-color: alpha(@accent_color, 0.18);\n\
             border-radius: 3px;\n\
         }}\n"
    );
    let _ = write_file_ensuring_dir(
        &home_dir().join(".config/gtk-4.0/soberano-theme.css"),
        &gtk4_override,
    );

    // Wayle SCSS typography partial (zero hardcoded hex colors, preserves Nerd icon fallback)
    let font_scss = format!(
        "// Managed automatically by soberano-theme-rs — per-theme typography\n\
         :root {{\n\
           --font-sans: {font_stack};\n\
           --font-mono: {font_stack};\n\
         }}\n\
         .bar, .bar .module, .bar label, .bar button {{\n\
           font-family: {font_stack};\n\
         }}\n"
    );
    let _ = write_file_ensuring_dir(
        &dotfiles.join("config/wayle/styles/_theme_font.scss"),
        &font_scss,
    );

    // Fuzzel launcher font
    let fuzzel_cfg = dotfiles.join("config/fuzzel/fuzzel.ini");
    if let Ok(cur) = fs::read_to_string(&fuzzel_cfg) {
        let fuzzel_font = format!("{primary}:size=11:weight=medium");
        let next = upsert_ini_key(&cur, "font", &fuzzel_font, "=", None);
        let _ = fs::write(&fuzzel_cfg, next);
    }

    // Kitty terminal font (monospace-only so terminal grid stays razor-sharp)
    let is_mono = font_stack.contains("monospace");
    let kitty_font = if is_mono {
        primary
    } else {
        "JetBrainsMono Nerd Font"
    };
    let kitty_cfg = dotfiles.join("config/kitty/kitty.conf");
    if let Ok(cur) = fs::read_to_string(&kitty_cfg) {
        let mut replaced = false;
        let mut out: Vec<String> = Vec::new();
        for line in cur.lines() {
            if !replaced && line.trim_start().starts_with("font_family") {
                out.push(format!("font_family                 {kitty_font}"));
                replaced = true;
            } else {
                out.push(line.to_string());
            }
        }
        let mut joined = out.join("\n");
        joined.push('\n');
        let _ = fs::write(&kitty_cfg, joined);
    }
}

fn import_store_svg_emblem(slug: &str, svg_path: &Path) -> Option<String> {
    let body = fs::read_to_string(svg_path).ok()?;
    let low = body.to_ascii_lowercase();
    if !low.contains("<svg") || low.contains("<script") || body.len() > 65_536 {
        return None;
    }
    let icon_name = format!("cm-store-{slug}-symbolic");
    let dst = data_dir()
        .join("wayle/icons/hicolor/scalable/actions")
        .join(format!("{icon_name}.svg"));
    write_file_ensuring_dir(&dst, &body).ok()?;
    Some(icon_name)
}

/// Maps a dark icon theme to its light counterpart (`Tela-red-dark` →
/// `Tela-red-light`, `Fluent-dark` → `Fluent-light`, `Papirus-Dark` →
/// `Papirus-Light`, `breeze-dark` → `breeze`).
fn light_variant_icon_theme(icon: &str) -> String {
    if icon.eq_ignore_ascii_case("Papirus-Dark") {
        return "Papirus-Light".to_string();
    }
    if icon.eq_ignore_ascii_case("Adwaita-dark") {
        return "Adwaita".to_string();
    }
    let lower = icon.to_ascii_lowercase();
    if let Some(base) = lower.strip_suffix("-dark") {
        if base == "breeze" {
            return "breeze".to_string();
        }
        let suffix_len = "-dark".len();
        return format!("{}-light", &icon[..icon.len() - suffix_len]);
    }
    icon.to_string()
}

/// Official themes are dark-first; their `[light]` variant uses a pre-rendered
/// `<stem>-light.webp` wallpaper when present in `wallpapers/`.
fn official_wallpaper_path(dotfiles: &Path, theme: &ThemeSpec, dark: bool) -> PathBuf {
    let base = dotfiles.join("wallpapers").join(theme.wallpaper_file);
    if dark {
        return base;
    }
    let stem = Path::new(theme.wallpaper_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let light = dotfiles
        .join("wallpapers")
        .join(format!("{stem}-light.webp"));
    if light.is_file() {
        light
    } else {
        base
    }
}

/// Applies an official theme. `variant` is `Some(true)` for dark, `Some(false)`
/// for light, or `None` (base dark, preserving the active polarity when
/// re-applying the already-active theme).
pub fn apply_theme_variant(theme: &ThemeSpec, variant: Option<bool>) -> Result<(), String> {
    let dotfiles = dotfiles_dir();
    let cache = cache_dir();
    let same_active = soberano_theme_style::active_external_slug().is_none()
        && read_active_theme_id() == theme.id;
    let dark = match variant {
        Some(force) => force,
        None => {
            if same_active {
                !soberano_theme_style::is_light_theme_active()
            } else {
                true
            }
        }
    };
    let effective_light = !dark;
    let effective_icon = if effective_light {
        light_variant_icon_theme(theme.icon_theme)
    } else {
        theme.icon_theme.to_string()
    };
    write_active_variant(dark)?;

    // Clear any previously active external Store theme overrides
    let _ = fs::remove_file(cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE));
    let _ = fs::remove_file(cache.join(soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE));
    let _ = fs::remove_file(dotfiles.join("config/wayle/styles/_external_theme.scss"));

    write_file_ensuring_dir(&cache.join("soberano_active_theme.txt"), &format!("{}\n", theme.id))?;
    write_file_ensuring_dir(&cache.join("soberano_matugen_scheme.txt"), &format!("{}\n", theme.matugen_scheme))?;
    write_file_ensuring_dir(&cache.join("soberano_matugen_contrast.txt"), &format!("{}\n", theme.matugen_contrast))?;
    write_file_ensuring_dir(
        &cache.join("soberano_matugen_light.txt"),
        if effective_light { "true\n" } else { "false\n" },
    )?;
    write_file_ensuring_dir(&cache.join("soberano_active_sound.txt"), &format!("{}\n", theme.sound_slug))?;

    let ui_style = soberano_theme_style::ThemeUiStyle::for_theme(theme.id);
    sync_theme_typography(ui_style.font_family, ui_style.card_radius, &dotfiles);

    let _ = fs::remove_file(cache.join("soberano_theme_custom.txt"));
    println!(":: Aplicando Tema Soberano: {}", theme.name);

    // 0. Sound chime + icon theme + dual Hyprcursor/Xcursor pack
    let soundd_bin = dotfiles.join("scripts/soberano-soundd-rs");
    if soundd_bin.is_file() {
        let _ = Command::new(&soundd_bin)
            .args(["--play", "theme"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let sound_sh = dotfiles.join("scripts/soberano-sound.sh");
        if sound_sh.is_file() {
            let _ = Command::new(&sound_sh)
                .arg("theme")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
    let resolved_icon = apply_icon_theme_files(&effective_icon, &dotfiles, effective_light);

    // 1. Sync Matugen scheme/contrast + Dashboard SVG emblem in Wayle config.toml
    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(cur) = fs::read_to_string(&wayle_cfg) {
        let scheme_val = format!("\"{}\"", theme.matugen_scheme);
        let icon_val = format!("\"{}\"", theme.dash_icon);
        let mut next = update_toml_table(
            &cur,
            "styling",
            &[
                ("matugen-scheme", &scheme_val),
                ("matugen-contrast", theme.matugen_contrast),
                ("matugen-light", if effective_light { "true" } else { "false" }),
            ],
        );
        next = update_toml_table(&next, "modules.dashboard", &[("icon-override", &icon_val)]);
        let _ = fs::write(&wayle_cfg, next);
    }
    sync_wayle_icons(&dotfiles, theme.dash_icon);

    // 2. Apply Bar Preset + Hyprland gaps/blur + SCSS (skip redundant hyprctl eval: full reload runs once below)
    let preset = resolve_preset(&theme.wayle_preset.to_string())
        .or_else(|| PRESETS.get(1))
        .ok_or_else(|| format!("Preset {} não encontrado", theme.wayle_preset))?;
    apply_preset_inner(preset, false, false, false, false)?;

    // 3. Sync Hyprland animation curve profile
    let anim_src = dotfiles
        .join("config/hypr/animations")
        .join(format!("{}.lua", theme.anim_profile));
    let anim_dst = dotfiles.join("config/hypr/config/animations.lua");
    if anim_src.is_file() {
        let _ = fs::copy(&anim_src, &anim_dst);
        let _ = write_file_ensuring_dir(&cache.join("soberano_animation.txt"), &format!("{}\n", theme.anim_profile));
    }

    // 4. Sync Kitty opacity
    let kitty_cfg = dotfiles.join("config/kitty/kitty.conf");
    if let Ok(cur) = fs::read_to_string(&kitty_cfg) {
        let next = update_kitty_opacity(&cur, theme.kitty_opacity);
        let _ = fs::write(&kitty_cfg, next);
    }

    // 5. Parallel Stage 1: run HUD teardown & cursor pack concurrently with wallpaper + Matugen
    let stop_hud_handle = thread::spawn(stop_hud_companions);
    let cursor_bin = dotfiles.join("scripts/soberano-cursors-gen-rs");
    let theme_id_str = theme.id.to_string();
    let cursor_handle = thread::spawn(move || {
        if cursor_bin.is_file() {
            run_quiet(
                &cursor_bin.to_string_lossy(),
                &["--theme", &theme_id_str, "--apply", "--quiet"],
            );
        }
    });

    let wp_path = official_wallpaper_path(&dotfiles, theme, dark);
    let wp_bin = dotfiles.join("scripts/wallpaper-picker-rs");
    let wp_script = dotfiles.join("scripts/WallpaperSelect.sh");
    if wp_path.is_file() {
        let launcher = if wp_bin.is_file() {
            Some(wp_bin)
        } else if wp_script.is_file() {
            Some(wp_script)
        } else {
            None
        };
        if let Some(cmd) = launcher {
            let _ = Command::new(&cmd)
                .args(["--apply", &wp_path.to_string_lossy()])
                .env("SOBERANO_BUNDLE_APPLY", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = stop_hud_handle.join();
    let _ = cursor_handle.join();

    // 6. Write adaptive GLSL shader + clear external launcher defaults (loaded atomically by hyprctl reload)
    let _ = apply_shader_inner(theme.shader, &dotfiles, false);
    soberano_theme_style::write_external_launcher_defaults(None, None);

    // 7. Parallel Stage 2: launch fresh HUD + sync greeter/gsettings concurrently with single hyprctl reload
    let hud_companion = preset.hud_companion;
    let hud_dotfiles = dotfiles.clone();
    let need_bar_reload = !wp_path.is_file();
    let hud_handle = thread::spawn(move || {
        start_hud_companion(hud_companion, &hud_dotfiles);
        if need_bar_reload {
            let bar_bin = hud_dotfiles.join("scripts/soberano-bar-rs");
            if bar_bin.is_file() {
                run_quiet(&bar_bin.to_string_lossy(), &["reload"]);
            }
        }
    });
    let greeter_cache = cache.clone();
    let greeter_wp = wp_path.clone();
    let gset_icon = resolved_icon.clone();
    let aux_handle = thread::spawn(move || {
        sync_gsettings_bundle(&gset_icon, effective_light);
        sync_greeter_cache(&greeter_cache, Some(&greeter_wp));
    });

    if has_hyprland() {
        run_quiet("hyprctl", &["reload"]);
    }
    let _ = Command::new("killall")
        .args(["-SIGUSR1", "kitty"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    let _ = hud_handle.join();
    let _ = aux_handle.join();

    // 9. Notification & summary line (detached so UI returns immediately)
    let anim_short = theme
        .anim_profile
        .split_once(". ")
        .map(|(_, s)| s)
        .unwrap_or(theme.anim_profile);
    let title = format!("󰏘 {}", theme.name);
    let body = format!(
        "Barra: {} • {} ({})\nÍcones: {} • Cursor: {}\nAnimação: {} • {} • Shader: {}",
        preset.short_name,
        theme.matugen_scheme,
        theme.matugen_contrast,
        effective_icon,
        theme.cursor_theme,
        anim_short,
        if dark { "Modo Escuro" } else { "Modo Claro" },
        theme.shader
    );
    let _ = Command::new("notify-send")
        .args(["-u", "normal", "-a", "Soberano", &title, &body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    println!(
        "✓ Tema {} aplicado (Bar: {} • Ícones: {} • Cursor: {} • {} • {}{})",
        theme.name,
        preset.short_name,
        effective_icon,
        theme.cursor_theme,
        theme.matugen_scheme,
        anim_short,
        if dark { " • Escuro" } else { " • Claro" }
    );
    Ok(())
}

/// Applies an installed external Store theme (`~/.local/share/soberano/themes/<slug>/`)
/// using the exact same Wayle/Matugen/Hyprland/Shader/GTK4 pipeline with zero Rust recompile.
pub fn apply_external_theme(ext: &ExternalTheme, variant: Option<bool>) -> Result<(), String> {
    let dotfiles = dotfiles_dir();
    let cache = cache_dir();

    let base_dark = !ext.matugen_light;
    let has_variant = ext.has_variant();
    if let Some(force) = variant {
        if force != base_dark && !has_variant {
            return Err(format!(
                "O tema '{}' ({}) não possui variante {} instalada.",
                ext.name,
                ext.slug,
                if force { "escura" } else { "clara" }
            ));
        }
    }
    let same_active =
        soberano_theme_style::active_external_slug().as_deref() == Some(ext.slug.as_str());
    let dark = match variant {
        Some(force) => force,
        None => {
            if same_active {
                !soberano_theme_style::is_light_theme_active()
            } else {
                base_dark
            }
        }
    };
    let effective_light = !dark;
    write_active_variant(dark)?;

    write_file_ensuring_dir(
        &cache.join(soberano_theme_style::ACTIVE_THEME_FILE),
        &format!("{}\n", ext.base_theme_id),
    )?;
    write_file_ensuring_dir(
        &cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE),
        &format!("{}\n", ext.slug),
    )?;
    let ui_override_path = cache.join(soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE);
    if ext.ui_toml.trim().is_empty() {
        let _ = fs::remove_file(&ui_override_path);
    } else {
        write_file_ensuring_dir(&ui_override_path, &ext.ui_toml)?;
    }

    write_file_ensuring_dir(
        &cache.join("soberano_matugen_scheme.txt"),
        &format!("{}\n", ext.matugen_scheme),
    )?;
    write_file_ensuring_dir(
        &cache.join("soberano_matugen_contrast.txt"),
        &format!("{}\n", ext.matugen_contrast),
    )?;
    write_file_ensuring_dir(
        &cache.join("soberano_matugen_light.txt"),
        if effective_light { "true\n" } else { "false\n" },
    )?;
    write_file_ensuring_dir(
        &cache.join("soberano_active_sound.txt"),
        &format!("{}\n", ext.sound_slug),
    )?;

    println!(
        ":: Aplicando Tema da Loja: {} ({}){}",
        ext.name,
        ext.slug,
        if dark != base_dark {
            if dark {
                " — variante escura"
            } else {
                " — variante clara"
            }
        } else {
            ""
        }
    );

    // Sync unique Store typography (Cairo HUD, Wayle SCSS, Fuzzel, Kitty, File Manager)
    let active_ui = soberano_theme_style::ThemeUiStyle::active();
    sync_theme_typography(active_ui.font_family, active_ui.card_radius, &dotfiles);

    // 0. Sound chime + icon theme + dual Hyprcursor/Xcursor pack (custom Store cursor or base fallback)
    let soundd_bin = dotfiles.join("scripts/soberano-soundd-rs");
    if soundd_bin.is_file() {
        let _ = Command::new(&soundd_bin)
            .args(["--play", "theme"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let sound_sh = dotfiles.join("scripts/soberano-sound.sh");
        if sound_sh.is_file() {
            let _ = Command::new(&sound_sh)
                .arg("theme")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
    let resolved_icon = apply_icon_theme_files(ext.icon_theme_for(dark), &dotfiles, effective_light);

    // 1. Sync Matugen scheme/contrast + Dashboard SVG emblem (supports bundled .svg in Store archive!)
    let effective_dash_icon = if ext.dash_icon.ends_with(".svg") {
        let svg_src = ext.dir.join(&ext.dash_icon);
        import_store_svg_emblem(&ext.slug, &svg_src)
            .unwrap_or_else(|| "soberano-beastie-symbolic".to_string())
    } else {
        sync_wayle_icons(&dotfiles, &ext.dash_icon);
        ext.dash_icon.clone()
    };

    let wayle_cfg = dotfiles.join("config/wayle/config.toml");
    if let Ok(cur) = fs::read_to_string(&wayle_cfg) {
        let scheme_val = format!("\"{}\"", ext.matugen_scheme);
        let icon_val = format!("\"{effective_dash_icon}\"");
        let mut next = update_toml_table(
            &cur,
            "styling",
            &[
                ("matugen-scheme", &scheme_val),
                ("matugen-contrast", &ext.matugen_contrast),
                ("matugen-light", if effective_light { "true" } else { "false" }),
            ],
        );
        next = update_toml_table(&next, "modules.dashboard", &[("icon-override", &icon_val)]);
        let _ = fs::write(&wayle_cfg, next);
    }

    // 2. Apply base preset config/SCSS (skip redundant hyprctl eval: single reload runs below)
    let preset = resolve_preset(&ext.base_preset.to_string())
        .or_else(|| PRESETS.get(1))
        .ok_or_else(|| format!("Preset base {} não encontrado", ext.base_preset))?;
    apply_preset_inner(preset, false, false, false, false)?;

    if ext.wayle_location.is_some()
        || ext.wayle_layout.is_some()
        || !ext.wayle_bar_overrides.is_empty()
        || !ext.wayle_module_overrides.is_empty()
    {
        if let Ok(mut cfg) = fs::read_to_string(&wayle_cfg) {
            if let Some(ref loc) = ext.wayle_location {
                let loc_val = format!("\"{loc}\"");
                cfg = update_toml_table(&cfg, "bar", &[("location", &loc_val)]);
            }
            if !ext.wayle_bar_overrides.is_empty() {
                let pairs: Vec<(&str, &str)> = ext
                    .wayle_bar_overrides
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                cfg = update_toml_table(&cfg, "bar", &pairs);
            }
            if let Some(ref layout) = ext.wayle_layout {
                cfg = replace_bar_layout(&cfg, layout);
            }
            for (mod_name, kvs) in &ext.wayle_module_overrides {
                let tbl = format!("modules.{mod_name}");
                let pairs: Vec<(&str, &str)> = kvs
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                cfg = update_toml_table(&cfg, &tbl, &pairs);
            }
            // Always preserve native Rust dashboard click handlers
            cfg = update_toml_table(
                &cfg,
                "modules.dashboard",
                &[
                    ("left-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'\""),
                    ("right-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-dashboard-rs'\""),
                    ("middle-click", "\"bash -c '$HOME/dotfiles/scripts/soberano-overview.sh'\""),
                ],
            );
            let _ = fs::write(&wayle_cfg, cfg);
        }
    }

    let styles_dir = dotfiles.join("config/wayle/styles");
    let ext_scss_dst = styles_dir.join("_external_theme.scss");
    if let Some(ref scss_rel) = ext.bar_scss_rel {
        let scss_src = ext.dir.join(scss_rel);
        if let Ok(scss_body) = fs::read_to_string(&scss_src) {
            let _ = write_file_ensuring_dir(&ext_scss_dst, &scss_body);
            if ext.replace_base_scss {
                let standalone = format!(
                    "// Custom Wayle styles (Standalone Store Theme: {}).\n\
                     @import \"icons_depth\";\n\
                     @import \"external_theme\";\n\
                     @import \"theme_font\";\n",
                    ext.slug
                );
                let _ = fs::write(styles_dir.join("index.scss"), standalone);
            } else if let Ok(mut idx) = fs::read_to_string(styles_dir.join("index.scss")) {
                if !idx.contains("@import \"external_theme\";") {
                    idx.push_str("@import \"external_theme\";\n");
                }
                if !idx.contains("@import \"theme_font\";") {
                    idx.push_str("@import \"theme_font\";\n");
                }
                let _ = fs::write(styles_dir.join("index.scss"), idx);
            }
        }
    } else {
        let _ = fs::remove_file(&ext_scss_dst);
    }

    if ext.gaps_in.is_some()
        || ext.gaps_out.is_some()
        || ext.rounding.is_some()
        || ext.border_size.is_some()
        || ext.blur.is_some()
    {
        let h = preset.hypr;
        let gaps_in = ext.gaps_in.map(u32::from).unwrap_or(h.gaps_in);
        let gaps_out = ext
            .gaps_out
            .map(|v| v.to_string())
            .unwrap_or_else(|| h.gaps_out.to_string());
        let rounding = ext.rounding.map(u32::from).unwrap_or(h.rounding);
        let border_size = ext.border_size.map(u32::from).unwrap_or(h.border_size);
        let blur_enabled = ext.blur.unwrap_or(h.blur_enabled);
        let gaps_lua = format!(
            "-- Dynamic Hyprland Visuals (External Store Theme: {})\n\
             DYNAMIC_GAPS_IN = {gaps_in}\n\
             DYNAMIC_GAPS_OUT = {gaps_out}\n\
             DYNAMIC_ROUNDING = {rounding}\n\
             DYNAMIC_BORDER_SIZE = {border_size}\n\
             DYNAMIC_BORDER_ANGLE = {}\n\
             DYNAMIC_INACTIVE_OPACITY = {}\n\
             DYNAMIC_BLUR_ENABLED = {}\n\
             DYNAMIC_BLUR_SIZE = {}\n\
             DYNAMIC_BLUR_PASSES = {}\n\
             DYNAMIC_BLUR_XRAY = {}\n",
            ext.slug,
            h.border_angle,
            h.inactive_opacity,
            if blur_enabled { "true" } else { "false" },
            h.blur_size,
            h.blur_passes,
            if h.blur_xray { "true" } else { "false" },
        );
        let _ = write_file_ensuring_dir(&dotfiles.join("config/hypr/config/gaps_dynamic.lua"), &gaps_lua);
    }

    // 3. Animation profile (declarative [animation] table OR built-in profile) + Kitty opacity
    if let Some([x1, y1, x2, y2]) = ext.anim_bezier {
        let sp = ext.anim_speed.unwrap_or(3.2);
        let sp_out = (sp * 0.85).max(1.0);
        let sp_ws = (sp * 1.15).min(12.0);
        let sp_fade = (sp * 0.65).max(1.0);
        let win_st = ext.anim_win_style.as_deref().unwrap_or("popin 84%");
        let ws_st = ext.anim_ws_style.as_deref().unwrap_or("slide");
        let anim_lua = format!(
            "-- Declarative Store Animation Curve ({})\n\
             hl.curve(\"storeMain\", {{ type = \"bezier\", points = {{ {{{x1:.3}, {y1:.3}}}, {{{x2:.3}, {y2:.3}}} }} }})\n\
             hl.animation({{ leaf = \"global\",              enabled = true, speed = {sp:.2}, bezier = \"storeMain\" }})\n\
             hl.animation({{ leaf = \"windows\",             enabled = true, speed = {sp:.2}, bezier = \"storeMain\", style = \"{win_st}\" }})\n\
             hl.animation({{ leaf = \"windowsOut\",          enabled = true, speed = {sp_out:.2}, bezier = \"storeMain\", style = \"{win_st}\" }})\n\
             hl.animation({{ leaf = \"workspaces\",          enabled = true, speed = {sp_ws:.2}, bezier = \"storeMain\", style = \"{ws_st}\" }})\n\
             hl.animation({{ leaf = \"specialWorkspaceIn\",  enabled = true, speed = {sp:.2}, bezier = \"storeMain\", style = \"slide top\" }})\n\
             hl.animation({{ leaf = \"specialWorkspaceOut\", enabled = true, speed = {sp_out:.2}, bezier = \"storeMain\", style = \"slide bottom\" }})\n\
             hl.animation({{ leaf = \"fadeIn\",              enabled = true, speed = {sp_fade:.2}, bezier = \"storeMain\" }})\n\
             hl.animation({{ leaf = \"fadeOut\",             enabled = true, speed = {sp_fade:.2}, bezier = \"storeMain\" }})\n",
            ext.slug
        );
        let _ = write_file_ensuring_dir(&dotfiles.join("config/hypr/config/animations.lua"), &anim_lua);
        let _ = write_file_ensuring_dir(&cache.join("soberano_animation.txt"), &format!("Store:{}\n", ext.slug));
    } else {
        let anim_src = dotfiles
            .join("config/hypr/animations")
            .join(format!("{}.lua", ext.anim_profile));
        if anim_src.is_file() {
            let _ = fs::copy(&anim_src, dotfiles.join("config/hypr/config/animations.lua"));
            let _ = write_file_ensuring_dir(
                &cache.join("soberano_animation.txt"),
                &format!("{}\n", ext.anim_profile),
            );
        }
    }
    let kitty_cfg = dotfiles.join("config/kitty/kitty.conf");
    if let Ok(cur) = fs::read_to_string(&kitty_cfg) {
        let next = update_kitty_opacity(&cur, &ext.kitty_opacity);
        let _ = fs::write(&kitty_cfg, next);
    }

    // 4. Parallel Stage 1: run HUD teardown & cursor pack concurrently with wallpaper + Matugen
    let stop_hud_handle = thread::spawn(stop_hud_companions);
    let cursor_bin = dotfiles.join("scripts/soberano-cursors-gen-rs");
    let ext_cursor = ext.cursor_theme.clone();
    let ext_base_id_str = ext.base_theme_id.to_string();
    let cursor_handle = thread::spawn(move || {
        if cursor_bin.is_file() {
            let bin_s = cursor_bin.to_string_lossy().to_string();
            let custom_ok = !ext_cursor.is_empty()
                && run_quiet(&bin_s, &["--theme", &ext_cursor, "--apply", "--quiet"]);
            if !custom_ok {
                run_quiet(&bin_s, &["--theme", &ext_base_id_str, "--apply", "--quiet"]);
            }
        }
    });

    let wp_path = ext.wallpaper_path_for(dark);
    let wp_bin = dotfiles.join("scripts/wallpaper-picker-rs");
    let wp_script = dotfiles.join("scripts/WallpaperSelect.sh");
    if wp_path.is_file() {
        let launcher = if wp_bin.is_file() {
            Some(wp_bin)
        } else if wp_script.is_file() {
            Some(wp_script)
        } else {
            None
        };
        if let Some(cmd) = launcher {
            let _ = Command::new(&cmd)
                .args(["--apply", &wp_path.to_string_lossy()])
                .env("SOBERANO_BUNDLE_APPLY", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = stop_hud_handle.join();
    let _ = cursor_handle.join();

    // 5. Write adaptive GLSL shader + external launcher defaults (loaded atomically by hyprctl reload)
    let shader_name = ext.shader_for(dark);
    if shader_name.ends_with(".glsl") {
        let sh_abs = ext.dir.join(shader_name);
        if sh_abs.is_file() {
            let _ = apply_shader_inner(&sh_abs.to_string_lossy(), &dotfiles, false);
        } else {
            let _ = apply_shader_inner("off", &dotfiles, false);
        }
    } else {
        let _ = apply_shader_inner(shader_name, &dotfiles, false);
    }
    soberano_theme_style::write_external_launcher_defaults(
        ext.launcher_layout.as_deref(),
        ext.launcher_material.as_deref(),
    );

    // 6. Parallel Stage 2: launch fresh HUD + sync greeter/gsettings concurrently with single hyprctl reload
    let ext_hud = ext.hud_mode.clone();
    let hud_companion = preset.hud_companion;
    let hud_dotfiles = dotfiles.clone();
    let need_bar_reload = !wp_path.is_file();
    let hud_handle = thread::spawn(move || {
        if let Some(ref hud_req) = ext_hud {
            start_hud_by_slug(hud_req, &hud_dotfiles);
        } else {
            start_hud_companion(hud_companion, &hud_dotfiles);
        }
        if need_bar_reload {
            let bar_bin = hud_dotfiles.join("scripts/soberano-bar-rs");
            if bar_bin.is_file() {
                run_quiet(&bar_bin.to_string_lossy(), &["reload"]);
            }
        }
    });
    let greeter_cache = cache.clone();
    let greeter_wp = wp_path.clone();
    let gset_icon = resolved_icon.clone();
    let aux_handle = thread::spawn(move || {
        sync_gsettings_bundle(&gset_icon, effective_light);
        sync_greeter_cache(&greeter_cache, Some(&greeter_wp));
    });

    if has_hyprland() {
        run_quiet("hyprctl", &["reload"]);
    }
    let _ = Command::new("killall")
        .args(["-SIGUSR1", "kitty"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    let _ = hud_handle.join();
    let _ = aux_handle.join();

    let title = format!("󰏘 {} (Loja)", ext.name);
    let body = format!(
        "Autor: {} • v{}{}\nBase: Preset #{} • Cursor: {} • {}",
        ext.author,
        ext.version,
        if dark { " • Modo Escuro" } else { " • Modo Claro" },
        ext.base_preset,
        ext.cursor_theme,
        ext.matugen_scheme
    );
    let _ = Command::new("notify-send")
        .args(["-u", "normal", "-a", "Soberano Store", &title, &body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    println!(
        "✓ Tema externo '{}' ({}) aplicado com sucesso{}",
        ext.name,
        ext.slug,
        if dark { " (modo escuro)" } else { " (modo claro)" }
    );
    Ok(())
}

/// Public wrapper so Lockscreen tab changes immediately mirror into `/var/cache/soberano-greeter`.
pub fn sync_greeter_cache_now() {
    let cache = cache_dir();
    let wp = fs::read_to_string(cache.join("soberano_wallpaper.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_file());
    sync_greeter_cache(&cache, wp.as_deref());
}

/// Best-effort sync of the active Soberano theme, Lockscreen config, Matugen palette and wallpaper into
/// `/var/cache/soberano-greeter` when that directory exists and is writable by the user.
fn sync_greeter_cache(cache: &Path, wallpaper: Option<&Path>) {
    let dst = Path::new("/var/cache/soberano-greeter");
    if !dst.is_dir() {
        return;
    }
    let test_probe = dst.join(".write-probe");
    if fs::write(&test_probe, b"").is_err() {
        return;
    }
    let _ = fs::remove_file(&test_probe);

    for rel in [
        soberano_theme_style::ACTIVE_THEME_FILE,
        soberano_theme_style::ACTIVE_EXT_SLUG_FILE,
        soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE,
        soberano_theme_style::ACTIVE_FONT_FILE,
        soberano_theme_style::MATUGEN_LIGHT_FILE,
        ACTIVE_VARIANT_FILE,
    ] {
        let src = cache.join(rel);
        let target = dst.join(rel);
        if src.is_file() {
            let _ = fs::copy(&src, &target);
        } else {
            let _ = fs::remove_file(&target);
        }
    }
    let matugen_src = cache.join("wayle/matugen-colors.json");
    if matugen_src.is_file() {
        let _ = fs::create_dir_all(dst.join("wayle"));
        let _ = fs::copy(&matugen_src, dst.join("wayle/matugen-colors.json"));
    }
    // Mirror independent lockscreen config (`~/.config/soberano-lock/config.toml`)
    let lock_cfg_src = config_dir().join("soberano-lock/config.toml");
    if lock_cfg_src.is_file() {
        let lock_cfg_dst_dir = dst.join("soberano-lock");
        let _ = fs::create_dir_all(&lock_cfg_dst_dir);
        let _ = fs::copy(&lock_cfg_src, lock_cfg_dst_dir.join("config.toml"));
    }
    // Mirror active external Store theme `lock.toml` if present
    let ext_slugs = [
        fs::read_to_string(cache.join(soberano_theme_style::ACTIVE_EXT_SLUG_FILE))
            .ok()
            .map(|s| s.trim().to_string()),
        Some(crate::lock_cfg::load_lock_settings().theme),
    ];
    for slug_opt in ext_slugs.into_iter().flatten() {
        if slug_opt.is_empty() || slug_opt == "auto" || slug_opt.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let src_dir = data_dir().join("soberano/themes").join(&slug_opt);
        if src_dir.is_dir() {
            let dst_dir = dst.join("soberano/themes").join(&slug_opt);
            let _ = fs::create_dir_all(&dst_dir);
            for fname in ["lock.toml", "theme.toml"] {
                let fsrc = src_dir.join(fname);
                if fsrc.is_file() {
                    let _ = fs::copy(&fsrc, dst_dir.join(fname));
                }
            }
        }
    }
    if let Some(wp) = wallpaper.filter(|p| p.is_file()) {
        let ext = wp
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or("webp");
        let wp_dst = dst.join(format!("wallpaper.{ext}"));
        if fs::copy(wp, &wp_dst).is_ok() {
            let _ = fs::write(
                dst.join("soberano_wallpaper.txt"),
                format!("{}\n", wp_dst.display()),
            );
        }
    }
}

/// Spawn `soberano-theme-rs` detached inside its own systemd user scope so `wayle.service`
/// restarts can never terminate an in-flight theme or preset switch launched from the UI.
pub fn spawn_self_detached(args: &[String]) {
    let exe = env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| dotfiles_dir().join("scripts/soberano-theme-rs").to_string_lossy().to_string());

    let mut cmd = Command::new("systemd-run");
    cmd.args(["--user", "--scope", "--quiet", "--", &exe]);
    cmd.args(args);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if cmd.spawn().is_err() {
        let mut fallback = Command::new("setsid");
        fallback.arg("-f").arg(&exe).args(args);
        let _ = fallback
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_themes_declare_existing_shaders() {
        let shaders_dir = dotfiles_dir().join("config/hypr/shaders");
        for t in crate::specs::THEMES {
            if t.shader != "off" {
                let p = shaders_dir.join(format!("{}.frag", t.shader));
                assert!(p.is_file(), "missing shader {} for theme {}", p.display(), t.name);
            }
        }
    }

    #[test]
    fn adaptive_shader_substitutes_soberano_and_legacy_constants() {
        let css = "@define-color accent_color #38bdf8;\n@define-color window_fg_color #ffffff;\n";
        let (acc, fg) = parse_matugen_hex_colors(css).expect("valid hex");
        assert!((acc[0] - 56.0 / 255.0).abs() < 1e-4);

        let frag = "#version 300 es\nconst vec3 SOBERANO_ACCENT = vec3(0.1, 0.2, 0.3);\nconst vec3 SOBERANO_HIGHLIGHT = vec3(0.4, 0.5, 0.6);\nvoid main(){}\n";
        let out = render_adaptive_shader_source(frag, acc, fg).expect("should adapt");
        assert!(out.contains("const vec3 SOBERANO_ACCENT = vec3(0.2196, 0.7412, 0.9725);"));
        assert!(!out.contains("vec3(0.1, 0.2, 0.3)"));
    }

    #[test]
    fn non_adaptive_shader_returns_none() {
        let plain = "#version 300 es\nvoid main(){}\n";
        assert!(render_adaptive_shader_source(plain, [1.0, 0.0, 0.0], [1.0, 1.0, 1.0]).is_none());
    }

    #[test]
    fn shader_toggle_respects_active_and_last_state() {
        assert_eq!(compute_toggle_target("cyberpunk", Some("vibrance"), true), "off");
        assert_eq!(compute_toggle_target("off", Some("portal-c137"), true), "portal-c137");
        assert_eq!(compute_toggle_target("off", Some("missing-shader"), false), "vibrance");
        assert_eq!(compute_toggle_target("off", Some("off"), true), "vibrance");
        assert_eq!(compute_toggle_target("off", None, false), "vibrance");
        assert_eq!(SHADER_CATALOG.len(), 20);
    }

    #[test]
    fn animation_profiles_sort_numerically_before_lexical() {
        let mut items = vec![
            "10. Sonar-Sweep".to_string(),
            "2. Smooth-Fluid".to_string(),
            "1. Fast-Snappy".to_string(),
            "13. Bio-Drift".to_string(),
        ];
        sort_animation_profiles(&mut items);
        assert_eq!(
            items,
            vec![
                "1. Fast-Snappy",
                "2. Smooth-Fluid",
                "10. Sonar-Sweep",
                "13. Bio-Drift",
            ]
        );
    }

    #[test]
    fn restore_hud_slug_prefers_external_override_and_resolves_presets() {
        assert_eq!(resolve_hud_slug(None, Some("19")), Some("ruler".to_string()));
        assert_eq!(resolve_hud_slug(None, Some("18")), Some("cockpit".to_string()));
        assert_eq!(resolve_hud_slug(None, Some("26")), Some("biolum".to_string()));
        assert_eq!(resolve_hud_slug(None, Some("1")), None);
        assert_eq!(resolve_hud_slug(Some("viewfinder"), Some("1")), Some("viewfinder".to_string()));
        assert_eq!(resolve_hud_slug(Some("none"), Some("26")), None);
    }
}
