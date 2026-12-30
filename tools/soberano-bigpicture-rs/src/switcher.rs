//! Video-game-console-style App & Space Switcher backend for `soberano-bigpicture-rs`.
//!
//! Uses direct Hyprland UNIX socket IPC (`j/clients`, `j/activeworkspace`, `dispatch`)
//! with automatic Hyprland Lua v2 (`hl.dsp.*`) + classic dispatcher fallback and strict
//! address sanitization (`0x[0-9a-fA-F]+`). Zero daemon overhead: queried on demand.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const IPC_TIMEOUT: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppCategory {
    Game,
    Console,
    Social,
    AudioMedia,
    SystemApp,
}

impl AppCategory {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Game => "EM JOGO",
            Self::Console => "CONSOLE",
            Self::Social => "SOCIAL",
            Self::AudioMedia => "ÁUDIO / MÍDIA",
            Self::SystemApp => "APP",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Game => "🎮",
            Self::Console => "󰊗",
            Self::Social => "󰙯",
            Self::AudioMedia => "󰕾",
            Self::SystemApp => "󰖟",
        }
    }

    pub fn is_game(self) -> bool {
        matches!(self, Self::Game)
    }

    pub fn is_console(self) -> bool {
        matches!(self, Self::Console)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitcherApp {
    pub address: String,
    pub class: String,
    pub title: String,
    pub display_name: String,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub fullscreen: bool,
    pub floating: bool,
    pub pid: i64,
    pub focus_rank: i64,
    pub category: AppCategory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleSpace {
    pub id: i64,
    pub name: String,
    pub window_count: usize,
    pub has_game: bool,
    pub has_console: bool,
    pub is_active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SwitcherSnapshot {
    pub hyprland_connected: bool,
    pub active_workspace_id: i64,
    pub apps: Vec<SwitcherApp>,
    pub spaces: Vec<ConsoleSpace>,
    pub next_empty_space_id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompanionTool {
    pub id: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub class_hints: &'static [&'static str],
}

pub fn control_socket_path() -> PathBuf {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(dir).join("soberano-bigpicture.sock")
}

/// Attempts to notify an already-running `soberano-bigpicture-rs` instance via its UNIX
/// control socket (and brings its window to front on Hyprland). Returns `true` if handled.
pub fn try_signal_running_instance(cmd: &str) -> bool {
    let sock = control_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(IPC_TIMEOUT));
    if stream.write_all(format!("{cmd}\n").as_bytes()).is_err() {
        return false;
    }
    if cmd == "switcher" || cmd == "focus" {
        focus_bigpicture_window();
    }
    true
}

/// Spawns a lightweight background listener thread for `--switcher` / `Super+Tab` commands.
pub fn spawn_control_socket_listener(on_cmd: impl Fn(String) + Send + 'static) {
    let sock = control_socket_path();
    let _ = fs::remove_file(&sock);
    let Ok(listener) = UnixListener::bind(&sock) else {
        return;
    };
    let _ = fs::set_permissions(&sock, fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let _ = s.set_read_timeout(Some(IPC_TIMEOUT));
            let mut buf = String::new();
            if s.read_to_string(&mut buf).is_ok() {
                let cmd = buf.trim().to_string();
                if !cmd.is_empty() {
                    on_cmd(cmd);
                }
            }
        }
    });
}

pub fn cleanup_control_socket() {
    let _ = fs::remove_file(control_socket_path());
}

fn sanitize_hypr_address(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix("0x")?;
    if !hex.is_empty() && hex.len() <= 20 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(trimmed)
    } else {
        None
    }
}

fn hypr_request(command: &str) -> Option<String> {
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".to_string());
    let candidates = [
        format!("{runtime}/hypr/{sig}/.socket.sock"),
        format!("/tmp/hypr/{sig}/.socket.sock"),
    ];
    for path in candidates {
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.set_read_timeout(Some(IPC_TIMEOUT));
            let _ = stream.set_write_timeout(Some(IPC_TIMEOUT));
            if stream.write_all(command.as_bytes()).is_err() {
                continue;
            }
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let mut out = String::new();
            if stream.read_to_string(&mut out).is_ok() {
                return Some(out);
            }
        }
    }
    None
}

fn hypr_dispatch(command: &str) -> bool {
    match hypr_request(command) {
        Some(resp) => {
            let t = resp.trim_start();
            !t.starts_with("error:") && !t.starts_with("Invalid")
        }
        None => false,
    }
}

pub fn focus_window(address: &str) -> bool {
    let Some(addr) = sanitize_hypr_address(address) else {
        return false;
    };
    if !hypr_dispatch(&format!(
        "dispatch hl.dsp.focus({{ window = \"address:{addr}\" }})"
    )) {
        return hypr_dispatch(&format!("dispatch focuswindow address:{addr}"));
    }
    true
}

pub fn focus_bigpicture_window() -> bool {
    if !hypr_dispatch("dispatch hl.dsp.focus({ window = \"class:org.soberano.bigpicture\" })") {
        if !hypr_dispatch("dispatch focuswindow class:org.soberano.bigpicture") {
            return hypr_dispatch("dispatch focuswindow title:Soberano Big Picture");
        }
    }
    true
}

pub fn close_window(address: &str) -> bool {
    let Some(addr) = sanitize_hypr_address(address) else {
        return false;
    };
    if !hypr_dispatch(&format!(
        "dispatch hl.dsp.window.close({{ window = \"address:{addr}\" }})"
    )) {
        return hypr_dispatch(&format!("dispatch closewindow address:{addr}"));
    }
    true
}

pub fn focus_workspace(workspace_id: i64) -> bool {
    if workspace_id < 1 || workspace_id > 99 {
        return false;
    }
    if !hypr_dispatch(&format!(
        "dispatch hl.dsp.focus({{ workspace = {workspace_id} }})"
    )) {
        return hypr_dispatch(&format!("dispatch workspace {workspace_id}"));
    }
    true
}

pub fn move_window_to_workspace(address: &str, workspace_id: i64) -> bool {
    let Some(addr) = sanitize_hypr_address(address) else {
        return false;
    };
    if workspace_id < 1 || workspace_id > 99 {
        return false;
    }
    if !hypr_dispatch(&format!(
        "dispatch hl.dsp.window.move({{ window = \"address:{addr}\", workspace = {workspace_id} }})"
    )) {
        return hypr_dispatch(&format!(
            "dispatch movetoworkspacesilent {workspace_id},address:{addr}"
        ));
    }
    true
}

pub fn classify_window(class: &str, title: &str) -> AppCategory {
    let c = class.trim().to_ascii_lowercase();
    let t = title.trim().to_ascii_lowercase();

    if c.contains("soberano.bigpicture")
        || c == "soberano-bigpicture-rs"
        || t.contains("soberano big picture")
    {
        return AppCategory::Console;
    }

    if c.starts_with("steam_app_")
        || c == "gamescope"
        || c.contains("wine")
        || c.contains("proton")
        || c == "minecraft"
        || c.contains("horizon")
        || c.contains("prismlauncher")
        || c.contains("retroarch")
        || c.contains("pcsx2")
        || c.contains("rpcs3")
        || c.contains("dolphin-emu")
        || c.contains("duckstation")
        || c.contains("ryujinx")
        || c.contains("yuzu")
        || c.contains("lutris")
        || c.contains("heroic")
        || c.contains("epicgames")
        || c == "soberano-steam-rs"
        || c == "steam"
    {
        return AppCategory::Game;
    }

    if c.contains("discord")
        || c.contains("vesktop")
        || c.contains("teamspeak")
        || c.contains("zapzap")
        || c.contains("telegram")
    {
        return AppCategory::Social;
    }

    if c.contains("soberano.audiod")
        || c.contains("soberano-audiod")
        || c.contains("pavucontrol")
        || c.contains("spotify")
        || c == "mpv"
        || c.contains("obs")
    {
        return AppCategory::AudioMedia;
    }

    AppCategory::SystemApp
}

fn pretty_app_name(class: &str, title: &str, category: AppCategory) -> String {
    if category == AppCategory::Console {
        return "Soberano Big Picture".to_string();
    }
    let clean_title = title.trim();
    if !clean_title.is_empty() {
        return clean_title.to_string();
    }
    let clean_class = class
        .trim()
        .rsplit('.')
        .next()
        .unwrap_or(class)
        .trim();
    if clean_class.is_empty() {
        "Aplicativo".to_string()
    } else {
        clean_class.to_string()
    }
}

pub fn parse_switcher_snapshot(
    clients_json: &str,
    active_ws_json: Option<&str>,
) -> SwitcherSnapshot {
    let active_ws_id = active_ws_json
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|v| v.get("id").and_then(|x| x.as_i64()))
        .unwrap_or(1);

    let mut apps = Vec::new();
    if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(clients_json)
    {
        for item in arr {
            let mapped = item.get("mapped").and_then(|v| v.as_bool()).unwrap_or(true);
            let hidden = item.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
            if !mapped || hidden {
                continue;
            }
            let addr = item
                .get("address")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if sanitize_hypr_address(addr).is_none() {
                continue;
            }
            let class = item
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let ws_obj = item.get("workspace");
            let ws_id = ws_obj
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
                .unwrap_or(1);
            if ws_id <= 0 {
                // Skip special scratchpad workspaces from console carousel
                continue;
            }
            let ws_name = ws_obj
                .and_then(|w| w.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| ws_id.to_string());
            let fullscreen = item
                .get("fullscreen")
                .and_then(|v| {
                    v.as_i64()
                        .map(|n| n != 0)
                        .or_else(|| v.as_bool())
                })
                .unwrap_or(false);
            let floating = item
                .get("floating")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let pid = item.get("pid").and_then(|v| v.as_i64()).unwrap_or(0);
            let focus_rank = item
                .get("focusHistoryID")
                .and_then(|v| v.as_i64())
                .unwrap_or(999);
            let category = classify_window(&class, &title);
            let display_name = pretty_app_name(&class, &title, category);

            apps.push(SwitcherApp {
                address: addr.to_string(),
                class,
                title,
                display_name,
                workspace_id: ws_id,
                workspace_name: ws_name,
                fullscreen,
                floating,
                pid,
                focus_rank,
                category,
            });
        }
    }

    // Console priority order: running games first, then Console, Social, Audio/Media, Apps;
    // tie-break by most recently focused (`focus_rank` ascending).
    apps.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.focus_rank.cmp(&b.focus_rank))
            .then_with(|| a.workspace_id.cmp(&b.workspace_id))
    });

    let mut space_map: BTreeMap<i64, ConsoleSpace> = BTreeMap::new();
    for app in &apps {
        let entry = space_map.entry(app.workspace_id).or_insert_with(|| ConsoleSpace {
            id: app.workspace_id,
            name: app.workspace_name.clone(),
            window_count: 0,
            has_game: false,
            has_console: false,
            is_active: app.workspace_id == active_ws_id,
        });
        entry.window_count += 1;
        if app.category == AppCategory::Game {
            entry.has_game = true;
        }
        if app.category == AppCategory::Console {
            entry.has_console = true;
        }
    }
    // Always include the currently active workspace pill even if empty
    space_map.entry(active_ws_id).or_insert_with(|| ConsoleSpace {
        id: active_ws_id,
        name: active_ws_id.to_string(),
        window_count: 0,
        has_game: false,
        has_console: false,
        is_active: true,
    });

    let mut next_empty = 1i64;
    while space_map.contains_key(&next_empty) && next_empty < 20 {
        next_empty += 1;
    }

    SwitcherSnapshot {
        hyprland_connected: true,
        active_workspace_id: active_ws_id,
        apps,
        spaces: space_map.into_values().collect(),
        next_empty_space_id: next_empty,
    }
}

pub fn query_switcher_snapshot() -> SwitcherSnapshot {
    let Some(clients_raw) = hypr_request("j/clients") else {
        return SwitcherSnapshot {
            hyprland_connected: false,
            active_workspace_id: 1,
            apps: Vec::new(),
            spaces: Vec::new(),
            next_empty_space_id: 2,
        };
    };
    let active_raw = hypr_request("j/activeworkspace");
    parse_switcher_snapshot(&clients_raw, active_raw.as_deref())
}

fn find_executable(candidates: &[&str]) -> Option<String> {
    let home = env::var("HOME").unwrap_or_default();
    let scripts_dir = PathBuf::from(&home).join("dotfiles/scripts");
    let local_bin = PathBuf::from(&home).join(".local/bin");
    let path_var = env::var_os("PATH").unwrap_or_default();

    for cand in candidates {
        let p = Path::new(cand);
        if p.is_absolute() && p.is_file() {
            return Some(cand.to_string());
        }
        for dir in [&scripts_dir, &local_bin] {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full.to_string_lossy().to_string());
            }
        }
        for dir in env::split_paths(&path_var) {
            let full = dir.join(cand);
            if full.is_file()
                && fs::metadata(&full)
                    .map(|m| (m.permissions().mode() & 0o111) != 0)
                    .unwrap_or(false)
            {
                return Some(full.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// Discovers installed console companion tools for the Switcher footer bar.
pub fn discover_companion_tools() -> Vec<CompanionTool> {
    let mut out = Vec::new();
    if let Some(bin) = find_executable(&["soberano-audiod-rs", "pavucontrol"]) {
        let args = if bin.ends_with("soberano-audiod-rs") {
            vec!["gui".to_string()]
        } else {
            Vec::new()
        };
        out.push(CompanionTool {
            id: "audio",
            label: "Áudio",
            glyph: "󰕾",
            program: bin,
            args,
            class_hints: &["soberano.audiod", "soberano-audiod", "pavucontrol"],
        });
    }
    if let Some(bin) = find_executable(&[
        "discord-phoenix",
        "/opt/discord-phoenix/bin/discord-phoenix",
        "vesktop",
        "discord",
    ]) {
        out.push(CompanionTool {
            id: "discord",
            label: "Discord",
            glyph: "󰙯",
            program: bin,
            args: Vec::new(),
            class_hints: &["discord", "vesktop"],
        });
    }
    if let Some(bin) = find_executable(&["soberano-files-rs"]) {
        out.push(CompanionTool {
            id: "files",
            label: "Arquivos",
            glyph: "󰉋",
            program: bin,
            args: Vec::new(),
            class_hints: &["soberano.files", "soberano-files"],
        });
    }
    if let Some(bin) = find_executable(&["soberano-sysup-rs"]) {
        out.push(CompanionTool {
            id: "sysup",
            label: "Updates",
            glyph: "󰚰",
            program: bin,
            args: Vec::new(),
            class_hints: &["soberano.sysup", "soberano-sysup"],
        });
    }
    if let Some(bin) = find_executable(&["kitty", "alacritty", "foot"]) {
        out.push(CompanionTool {
            id: "terminal",
            label: "Terminal",
            glyph: "󰆍",
            program: bin,
            args: Vec::new(),
            class_hints: &["kitty", "alacritty", "foot"],
        });
    }
    out
}

/// Focuses an existing companion window if already open; otherwise spawns it cleanly.
pub fn focus_or_launch_companion(tool: &CompanionTool, snap: &SwitcherSnapshot) -> Result<String, String> {
    if let Some(existing) = snap.apps.iter().find(|a| {
        let low = a.class.to_ascii_lowercase();
        tool.class_hints.iter().any(|h| low.contains(h))
    }) {
        focus_window(&existing.address);
        return Ok(format!("Focando {} (Espaço {})", tool.label, existing.workspace_id));
    }
    Command::new(&tool.program)
        .args(&tool.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir {}: {e}", tool.label))?;
    Ok(format!("Abrindo {}...", tool.label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_sanitizer_accepts_hex_and_blocks_lua_injection() {
        assert_eq!(sanitize_hypr_address("0x55da3a525f50"), Some("0x55da3a525f50"));
        assert!(sanitize_hypr_address("0x1234\"); os.execute(\"id\")").is_none());
        assert!(sanitize_hypr_address("12345").is_none());
        assert!(sanitize_hypr_address("0x").is_none());
        assert!(sanitize_hypr_address("").is_none());
    }

    #[test]
    fn classifier_prioritizes_games_console_social_audio_and_apps() {
        assert_eq!(classify_window("steam_app_2437170", "SMITE 2"), AppCategory::Game);
        assert_eq!(classify_window("gamescope", "ASTRONEER"), AppCategory::Game);
        assert_eq!(
            classify_window("org.soberano.bigpicture", "Soberano Big Picture"),
            AppCategory::Console
        );
        assert_eq!(
            classify_window("com.discord.libdiscord", "Discord"),
            AppCategory::Social
        );
        assert_eq!(
            classify_window("org.soberano.audiod", "Soberano Audio"),
            AppCategory::AudioMedia
        );
        assert_eq!(classify_window("kitty", "bash"), AppCategory::SystemApp);
    }

    #[test]
    fn parses_clients_sorts_games_first_and_builds_console_spaces() {
        let clients = r#"[
          {"address":"0x101","class":"kitty","title":"Terminal","workspace":{"id":2,"name":"2"},"fullscreen":0,"floating":false,"pid":10,"focusHistoryID":0,"mapped":true,"hidden":false},
          {"address":"0x102","class":"org.soberano.bigpicture","title":"Soberano Big Picture","workspace":{"id":1,"name":"1"},"fullscreen":2,"floating":false,"pid":20,"focusHistoryID":2,"mapped":true,"hidden":false},
          {"address":"0x103","class":"steam_app_361420","title":"ASTRONEER","workspace":{"id":1,"name":"1"},"fullscreen":2,"floating":false,"pid":30,"focusHistoryID":1,"mapped":true,"hidden":false},
          {"address":"0x104","class":"com.discord.libdiscord","title":"Discord","workspace":{"id":3,"name":"3"},"fullscreen":0,"floating":false,"pid":40,"focusHistoryID":3,"mapped":true,"hidden":false},
          {"address":"0x105","class":"ghost","title":"Hidden","workspace":{"id":1,"name":"1"},"fullscreen":0,"floating":false,"pid":50,"focusHistoryID":4,"mapped":true,"hidden":true},
          {"address":"0x106","class":"scratch","title":"Scratchpad","workspace":{"id":-99,"name":"special:magic"},"fullscreen":0,"floating":true,"pid":60,"focusHistoryID":5,"mapped":true,"hidden":false}
        ]"#;
        let active = r#"{"id":1,"name":"1"}"#;

        let snap = parse_switcher_snapshot(clients, Some(active));
        assert!(snap.hyprland_connected);
        assert_eq!(snap.active_workspace_id, 1);
        assert_eq!(snap.apps.len(), 4);
        assert_eq!(snap.apps[0].category, AppCategory::Game);
        assert_eq!(snap.apps[0].display_name, "ASTRONEER");
        assert_eq!(snap.apps[1].category, AppCategory::Console);
        assert_eq!(snap.apps[2].category, AppCategory::Social);
        assert_eq!(snap.apps[3].category, AppCategory::SystemApp);

        assert_eq!(snap.spaces.len(), 3);
        assert!(snap.spaces[0].has_game);
        assert!(snap.spaces[0].has_console);
        assert!(snap.spaces[0].is_active);
        assert_eq!(snap.next_empty_space_id, 4);
    }
}
