//! XDG `.desktop` application scanner, frecency cache, Exec argument stripper,
//! Soberano quick actions, and fast fuzzy matcher.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub generic_name: String,
    pub comment: String,
    pub icon: String,
    pub exec: String,
    pub terminal: bool,
    pub keywords: String,
    pub categories: Vec<String>,
    pub is_action: bool,
}

impl AppEntry {
    pub fn subtitle(&self) -> &str {
        if !self.comment.is_empty() {
            &self.comment
        } else if !self.generic_name.is_empty() {
            &self.generic_name
        } else {
            &self.id
        }
    }

    pub fn primary_category(&self) -> &'static str {
        if self.is_action {
            return "Sistema";
        }
        for raw in &self.categories {
            let c = raw.to_ascii_lowercase();
            match c.as_str() {
                "game" | "emulator" | "arcade" | "actiongame" | "strategygame" => return "Jogos",
                "network" | "webbrowser" | "email" | "chat" | "instantmessaging" | "filetransfer" => {
                    return "Internet";
                }
                "development" | "ide" | "debugger" | "revisioncontrol" | "terminalemulator" => {
                    return "Dev";
                }
                "audiovideo" | "audio" | "video" | "music" | "player" | "graphics" | "photography" => {
                    return "Mídia";
                }
                "office" | "education" | "science" | "wordprocessor" | "spreadsheet" => {
                    return "Escritório";
                }
                "system" | "settings" | "hardwaresettings" | "packagemanager" | "monitor"
                | "security" | "desktopsettings" => return "Sistema",
                _ => {}
            }
        }
        "Utilitários"
    }
}

/// Built-in Soberano command palette actions (accessible via `>` prefix or direct search).
pub fn builtin_actions() -> Vec<AppEntry> {
    let home = env::var("HOME").unwrap_or_default();
    let scripts = format!("{home}/dotfiles/scripts");
    vec![
        action(
            "soberano.action.themes",
            "Studio de Temas Soberano",
            "Alternar entre 23 temas nativos, Loja GitHub e 26 barras Wayle",
            "preferences-desktop-theme",
            &format!("{scripts}/soberano-theme.sh"),
            "temas theme studio barra wayle matugen shader",
        ),
        action(
            "soberano.action.menu-layouts",
            "Layouts & Materiais do Menu",
            "Escolher entre 20 arquiteturas do Soberano Menu e 11 opções de material",
            "preferences-desktop-theme",
            &format!("{scripts}/soberano-theme-rs menu"),
            "menu launcher layout material gnome android start kickoff bento split terminal corner sheet halo stage hero category shelf island arcade radial tactical bottom glass acrylic wireframe clay phosphor oled",
        ),
        action(
            "soberano.action.wallpapers",
            "Cofre de Wallpapers & Oficina Steam",
            "Wallpapers estáticos, animados e Steam Workshop",
            "preferences-desktop-wallpaper",
            &format!("{scripts}/WallpaperSelect.sh"),
            "wallpaper papel parede live steam workshop",
        ),
        action(
            "soberano.action.audio",
            "Mixer & Canais Virtuais (Soberano Audio)",
            "Gerenciar canais virtuais PipeWire, apps e cenas de áudio",
            "audio-speakers",
            &format!("{scripts}/soberano-audiod-rs gui"),
            "audio som volume mixer pipewire microfone",
        ),
        action(
            "soberano.action.monitors",
            "Gerenciador de Monitores",
            "Resolução, Hz, VRR, escala e arrasto 1:1",
            "video-display",
            &format!("{scripts}/display-picker-rs"),
            "monitor display tela resolucao hz vrr",
        ),
        action(
            "soberano.action.sysup",
            "Central de Atualizações (Soberano SysUp)",
            "Atualizar Soberano, Arch/AUR e Modo Autônomo",
            "system-software-update",
            &format!("{scripts}/soberano-sysup-rs"),
            "update atualizar sysup pacman aur sistema",
        ),
        action(
            "soberano.action.shot",
            "Captura de Tela & Editor Vetorial",
            "Selecionar área congelada com anotação, blur e pin",
            "camera-photo",
            &format!("{scripts}/soberano-shot-rs --area"),
            "screenshot print captura tela editor anotar",
        ),
        action(
            "soberano.action.picker",
            "Conta-Gotas de Cor (Color Picker)",
            "Lupa de pixels com HEX, RGB e HSL",
            "color-select-symbolic",
            &format!("{scripts}/soberano-shot-rs --pick"),
            "cor color picker hex rgb hsl conta gotas",
        ),
        action(
            "soberano.action.gamemode",
            "Alternar Modo Jogo (GameMode)",
            "CPU performance, clock GPU baixa latência e pausar live wallpaper",
            "input-gaming",
            &format!("{scripts}/GameMode.sh"),
            "game jogo gamemode performance latencia fps",
        ),
        action(
            "soberano.action.power",
            "Perfis de Energia (Eco / Balanced / Compute)",
            "Alternar governador e frequência da CPU",
            "battery-good-symbolic",
            &format!("{scripts}/soberano-power-profile.sh --menu"),
            "energia power eco balanced compute cpu perfil",
        ),
        action(
            "soberano.action.keybinds",
            "Atalhos de Teclado (HUD)",
            "Consultar todos os atalhos do Soberano",
            "input-keyboard",
            &format!("{scripts}/KeyBinds.sh"),
            "atalhos keybinds teclas ajuda",
        ),
        action(
            "soberano.action.lock",
            "Bloquear Tela (Soberano Lock)",
            "Lockscreen 60 FPS WGSL com PAM",
            "system-lock-screen",
            &format!("{scripts}/soberano-lock-rs"),
            "lock bloquear tela senha",
        ),
        action(
            "soberano.action.session",
            "Sessão & Energia (Desligar / Reiniciar / Hibernar)",
            "Menu visual de encerramento, suspensão e hibernação S4",
            "system-shutdown",
            &format!("{scripts}/soberano-session-rs"),
            "desligar reiniciar hibernar suspender sair poweroff reboot",
        ),
        action(
            "soberano.action.reload-bar",
            "Recarregar Barra Soberano",
            "Recarregar o shell nativo Soberano Bar ao vivo",
            "view-refresh",
            &format!("{scripts}/soberano-bar-rs reload || systemctl --user restart soberano-bar.service"),
            "soberano bar wayle barra reload reiniciar refresh",
        ),
    ]
}

fn action(
    id: &str,
    name: &str,
    comment: &str,
    icon: &str,
    exec: &str,
    keywords: &str,
) -> AppEntry {
    AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        generic_name: String::from("Ação Soberano"),
        comment: comment.to_string(),
        icon: icon.to_string(),
        exec: exec.to_string(),
        terminal: false,
        keywords: keywords.to_string(),
        categories: vec!["System".to_string()],
        is_action: true,
    }
}

pub fn scan_applications() -> Vec<AppEntry> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(xdg_data_home) = env::var("XDG_DATA_HOME") {
        if !xdg_data_home.is_empty() {
            dirs.push(PathBuf::from(xdg_data_home).join("applications"));
        }
    } else if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }

    let data_dirs = env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for part in data_dirs.split(':') {
        if !part.is_empty() {
            dirs.push(PathBuf::from(part).join("applications"));
        }
    }

    let mut seen_ids = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        collect_desktop_dir(&dir, &dir, 0, &mut seen_ids, &mut apps);
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn collect_desktop_dir(
    root: &Path,
    dir: &Path,
    depth: u8,
    seen: &mut HashSet<String>,
    out: &mut Vec<AppEntry>,
) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                collect_desktop_dir(root, &path, depth + 1, seen, out);
                continue;
            }
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .ok()
            .map(|p| p.to_string_lossy().replace('/', "-"))
            .unwrap_or_else(|| {
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        if !seen.insert(rel.clone()) {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Some(app) = parse_desktop_file(&rel, &raw) {
                out.push(app);
            }
        }
    }
}

pub fn parse_desktop_file(id: &str, raw: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut name_pt = String::new();
    let mut generic_name = String::new();
    let mut generic_pt = String::new();
    let mut comment = String::new();
    let mut comment_pt = String::new();
    let mut icon = String::new();
    let mut exec = String::new();
    let mut keywords = String::new();
    let mut categories: Vec<String> = Vec::new();
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut only_show_in = String::new();
    let mut not_show_in = String::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Type" => entry_type = val.to_string(),
            "Name" => name = val.to_string(),
            "Name[pt_BR]" | "Name[pt]" if name_pt.is_empty() => name_pt = val.to_string(),
            "GenericName" => generic_name = val.to_string(),
            "GenericName[pt_BR]" | "GenericName[pt]" if generic_pt.is_empty() => {
                generic_pt = val.to_string()
            }
            "Comment" => comment = val.to_string(),
            "Comment[pt_BR]" | "Comment[pt]" if comment_pt.is_empty() => {
                comment_pt = val.to_string()
            }
            "Icon" => icon = val.to_string(),
            "Exec" => exec = val.to_string(),
            "Keywords" | "Keywords[pt_BR]" => {
                if !keywords.is_empty() {
                    keywords.push(' ');
                }
                keywords.push_str(val);
            }
            "Categories" => {
                for cat in val.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                    categories.push(cat.to_string());
                }
            }
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "OnlyShowIn" => only_show_in = val.to_string(),
            "NotShowIn" => not_show_in = val.to_string(),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || exec.is_empty() {
        return None;
    }
    if !only_show_in.is_empty() {
        let allowed = only_show_in
            .split(';')
            .any(|d| d.eq_ignore_ascii_case("Hyprland") || d.eq_ignore_ascii_case("Soberano"));
        if !allowed {
            return None;
        }
    }
    if !not_show_in.is_empty()
        && not_show_in
            .split(';')
            .any(|d| d.eq_ignore_ascii_case("Hyprland"))
    {
        return None;
    }

    let final_name = if !name_pt.is_empty() { name_pt } else { name };
    if final_name.is_empty() {
        return None;
    }
    let final_generic = if !generic_pt.is_empty() {
        generic_pt
    } else {
        generic_name
    };
    let final_comment = if !comment_pt.is_empty() {
        comment_pt
    } else {
        comment
    };

    Some(AppEntry {
        id: id.to_string(),
        name: final_name,
        generic_name: final_generic,
        comment: final_comment,
        icon,
        exec,
        terminal,
        keywords,
        categories,
        is_action: false,
    })
}

/// Strips desktop entry `%u/%U/%f/%F/%i/%c/%k` placeholders and returns argv tokens.
pub fn parse_exec_argv(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in exec.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        args.push(current);
    }

    args.into_iter()
        .filter(|tok| {
            !matches!(
                tok.as_str(),
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
            )
        })
        .map(|tok| tok.replace("%%", "%"))
        .collect()
}

pub fn launch_app(app: &AppEntry) {
    let argv = parse_exec_argv(&app.exec);
    if argv.is_empty() {
        return;
    }

    // Detach child via setsid so closing launcher never sends SIGHUP to launched apps
    if app.terminal {
        let mut cmd = Command::new("setsid");
        cmd.arg("-f").arg("kitty").arg("-e").args(&argv);
        let _ = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else if app.exec.contains("&&") || app.exec.contains('|') || app.exec.contains(';') {
        let _ = Command::new("setsid")
            .args(["-f", "sh", "-c", &app.exec])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let mut cmd = Command::new("setsid");
        cmd.arg("-f").arg(&argv[0]).args(&argv[1..]);
        let _ = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn frecency_path() -> PathBuf {
    let cache = env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".cache"));
    cache.join("soberano_launcher_frecency.json")
}

pub fn load_frecency() -> HashMap<String, u32> {
    fs::read_to_string(frecency_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn record_launch(id: &str) {
    let mut map = load_frecency();
    *map.entry(id.to_string()).or_insert(0) += 1;
    if let Ok(json) = serde_json::to_string(&map) {
        let path = frecency_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, json);
    }
}

/// Fast case-insensitive fuzzy match returning a score (higher is better).
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_lowercase();
    if c == q {
        return Some(10_000);
    }
    if c.starts_with(&q) {
        return Some(5_000 - (c.len() as i32));
    }
    if let Some(pos) = c.find(&q) {
        let word_bonus = if pos == 0
            || c.as_bytes()
                .get(pos.saturating_sub(1))
                .is_some_and(|b| !b.is_ascii_alphanumeric())
        {
            800
        } else {
            0
        };
        return Some(2_500 + word_bonus - (pos as i32 * 4) - (c.len() as i32));
    }

    // Subsequence match
    let mut score = 0i32;
    let mut c_chars = c.char_indices().peekable();
    let mut last_idx: Option<usize> = None;
    for qch in q.chars() {
        if qch.is_whitespace() {
            continue;
        }
        let mut found = None;
        for (idx, cch) in c_chars.by_ref() {
            if cch == qch {
                found = Some(idx);
                break;
            }
        }
        let idx = found?;
        score += 40;
        if let Some(prev) = last_idx {
            if idx == prev + 1 {
                score += 30;
            } else {
                score -= ((idx - prev) as i32).min(20);
            }
        } else if idx == 0 {
            score += 60;
        }
        last_idx = Some(idx);
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_and_strips_field_codes() {
        let raw = r#"
[Desktop Entry]
Type=Application
Name=Firefox Web Browser
Name[pt_BR]=Navegador Firefox
Comment=Browse the Web
Icon=firefox
Exec=/usr/lib/firefox/firefox %u --new-window
Keywords=browser;internet;
Categories=Network;WebBrowser;
"#;
        let app = parse_desktop_file("firefox.desktop", raw).unwrap();
        assert_eq!(app.name, "Navegador Firefox");
        assert_eq!(app.primary_category(), "Internet");
        assert_eq!(
            parse_exec_argv(&app.exec),
            vec!["/usr/lib/firefox/firefox", "--new-window"]
        );
    }

    #[test]
    fn fuzzy_ranks_exact_and_prefix_first() {
        let exact = fuzzy_score("kitty", "kitty").unwrap();
        let prefix = fuzzy_score("kit", "Kitty Terminal").unwrap();
        let subseq = fuzzy_score("kty", "Kitty Terminal").unwrap();
        assert!(exact > prefix);
        assert!(prefix > subseq);
        assert!(fuzzy_score("zzz", "Kitty Terminal").is_none());
    }
}
