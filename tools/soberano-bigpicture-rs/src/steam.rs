//! Native multi-drive Steam library scanner (VDF/ACF), local artwork resolver
//! (supporting both flat and hashed-subdir `librarycache` layouts plus custom
//! Soberano artwork), playtime reader, and Soberano Steam hybrid game launcher.

use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Steam runtimes and Proton compatibility tools excluded from the game carousel.
const RUNTIME_TOOL_IDS: &[u32] = &[
    228980,  // Steamworks Common Redistributables
    1070560, // Steam Linux Runtime 1.0 (scout)
    1391110, // Steam Linux Runtime 2.0 (soldier)
    1628350, // Steam Linux Runtime 3.0 (sniper)
    1493710, // Proton Experimental
    1826330, // Proton EasyAntiCheat Runtime
    1161040, // Proton BattlEye Runtime
    2805730, // Proton 9.0
    3658110, // Proton 10.0
    4183110, // Proton 11.0 / SLR 4
    4628710, // Steam Linux Runtime 4
    431960,  // Wallpaper Engine (utility app)
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamePlatform {
    LinuxNative,
    WindowsProton,
    Unknown,
}

impl GamePlatform {
    pub fn badge(self) -> &'static str {
        match self {
            Self::LinuxNative => "LINUX NATIVO",
            Self::WindowsProton => "PROTON",
            Self::Unknown => "STEAM",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SteamDrive {
    pub path: PathBuf,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub game_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct GameArt {
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub header: Option<PathBuf>,
    pub logo: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct SteamGame {
    pub app_id: u32,
    pub name: String,
    pub install_dir: PathBuf,
    pub library_root: PathBuf,
    pub size_on_disk: u64,
    pub last_played: u64,
    pub playtime_minutes: u32,
    pub platform: GamePlatform,
    pub art: GameArt,
}

#[derive(Clone, Debug)]
pub struct SteamSnapshot {
    pub steam_root: Option<PathBuf>,
    pub drives: Vec<SteamDrive>,
    pub games: Vec<SteamGame>,
    pub has_soberano_steam: bool,
    pub has_steam_cli: bool,
}

pub fn scan_steam_library() -> SteamSnapshot {
    let steam_root = find_steam_root();
    let has_soberano_steam = resolve_soberano_steam_bin().is_some();
    let has_steam_cli = command_exists("steam");

    let Some(root) = steam_root.clone() else {
        return SteamSnapshot {
            steam_root: None,
            drives: Vec::new(),
            games: Vec::new(),
            has_soberano_steam,
            has_steam_cli,
        };
    };

    let library_roots = discover_library_roots(&root);
    let playtime_map = read_playtime_and_last_played(&root);
    let mut seen_ids = HashSet::new();
    let mut games = Vec::new();
    let mut drives = Vec::new();

    for lib_root in library_roots {
        let steamapps = lib_root.join("steamapps");
        if !steamapps.is_dir() {
            continue;
        }
        let mut count = 0usize;
        if let Ok(entries) = fs::read_dir(&steamapps) {
            for ent in entries.flatten() {
                let fname = ent.file_name().to_string_lossy().to_string();
                if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(ent.path()) else {
                    continue;
                };
                let Some(parsed) = parse_acf_manifest(&raw) else {
                    continue;
                };
                if is_runtime_or_tool(parsed.app_id, &parsed.name)
                    || !seen_ids.insert(parsed.app_id)
                {
                    continue;
                }
                let install_dir = steamapps.join("common").join(&parsed.install_dir);
                let (pt_min, lp_ts) = playtime_map
                    .get(&parsed.app_id)
                    .copied()
                    .unwrap_or((0, 0));
                let last_played = parsed.last_played.max(lp_ts);
                let platform = classify_game_platform(&steamapps, parsed.app_id, &install_dir);
                let art = resolve_game_art(&root, parsed.app_id);

                games.push(SteamGame {
                    app_id: parsed.app_id,
                    name: parsed.name,
                    install_dir,
                    library_root: lib_root.clone(),
                    size_on_disk: parsed.size_on_disk,
                    last_played,
                    playtime_minutes: pt_min,
                    platform,
                    art,
                });
                count += 1;
            }
        }
        let (total_bytes, free_bytes) = stat_disk_space(&lib_root);
        let label = drive_short_label(&lib_root);
        drives.push(SteamDrive {
            path: lib_root,
            label,
            total_bytes,
            free_bytes,
            game_count: count,
        });
    }

    // Default console sort: recently played first, then alphabetically.
    games.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| b.playtime_minutes.cmp(&a.playtime_minutes))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    SteamSnapshot {
        steam_root: Some(root),
        drives,
        games,
        has_soberano_steam,
        has_steam_cli,
    }
}

/// Launches a Steam game via `soberano-steam-rs --launch <appid>` (full Soberano
/// hybrid Proton/Runtime/Silent-Bridge engine), falling back cleanly to `steam -applaunch`.
pub fn launch_steam_game(app_id: u32) -> Result<String, String> {
    if let Some(bin) = resolve_soberano_steam_bin() {
        Command::new(&bin)
            .args(["--launch", &app_id.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao iniciar via soberano-steam-rs: {e}"))?;
        return Ok(format!("Iniciando AppID {app_id} via Soberano Steam..."));
    }
    if command_exists("steam") {
        Command::new("steam")
            .args(["-applaunch", &app_id.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao iniciar via steam: {e}"))?;
        return Ok(format!("Iniciando AppID {app_id} via Steam..."));
    }
    Err("Nem soberano-steam-rs nem steam foram encontrados no PATH.".into())
}

pub fn open_soberano_steam_client(app_id: Option<u32>) -> Result<(), String> {
    if let Some(bin) = resolve_soberano_steam_bin() {
        let mut cmd = Command::new(bin);
        if let Some(id) = app_id {
            cmd.args(["--store-app", &id.to_string()]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao abrir soberano-steam-rs: {e}"))?;
        return Ok(());
    }
    Err("soberano-steam-rs não está instalado.".into())
}

const VERIFY_TERMINAL_SCRIPT: &str =
    r#""$1" --verify "$2"; echo; read -rp 'Pressione Enter para fechar...'"#;

/// Builds terminal argv passing the executable path and app_id strictly as positional
/// parameters (`$1`, `$2`), eliminating any shell interpolation risk (spaces, `'`, `$`, `;`).
pub(crate) fn build_verify_terminal_args(term: &str, bin: &Path, app_id: u32) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    match term {
        "kitty" | "foot" => {}
        "wezterm" => {
            args.push("start".into());
            args.push("--".into());
        }
        _ => {
            args.push("-e".into());
        }
    }
    args.push("bash".into());
    args.push("-c".into());
    args.push(VERIFY_TERMINAL_SCRIPT.into());
    args.push("_".into());
    args.push(bin.as_os_str().to_os_string());
    args.push(app_id.to_string().into());
    args
}

pub fn verify_steam_game_in_terminal(app_id: u32) -> Result<(), String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Verificação SHA-1 local requer soberano-steam-rs.".into());
    };
    for term in ["kitty", "alacritty", "foot", "ghostty", "wezterm"] {
        if command_exists(term) {
            let mut c = Command::new(term);
            c.args(build_verify_terminal_args(term, &bin, app_id));
            c.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Falha ao abrir terminal '{term}': {e}"))?;
            return Ok(());
        }
    }
    Err("Nenhum terminal compatível encontrado para exibir a verificação.".into())
}

pub fn open_game_folder(dir: &Path) -> Result<(), String> {
    let target = dir.to_string_lossy().to_string();
    let opener = if command_exists("soberano-files") {
        "soberano-files"
    } else if command_exists("soberano-files-rs") {
        "soberano-files-rs"
    } else {
        "xdg-open"
    };
    Command::new(opener)
        .arg(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir pasta com {opener}: {e}"))?;
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB)
    } else if bytes as f64 >= MIB {
        format!("{:.0} MiB", bytes as f64 / MIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_playtime(minutes: u32) -> String {
    if minutes == 0 {
        "Nunca jogado".into()
    } else if minutes < 60 {
        format!("{minutes} min")
    } else {
        let hrs = minutes as f64 / 60.0;
        if hrs >= 100.0 {
            format!("{:.0} h", hrs)
        } else {
            format!("{:.1} h", hrs)
        }
    }
}

fn find_steam_root() -> Option<PathBuf> {
    let home = PathBuf::from(env::var("HOME").ok()?);
    let candidates = [
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];
    for c in candidates {
        if c.join("steamapps").is_dir() {
            return Some(c);
        }
    }
    None
}

fn discover_library_roots(steam_root: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    let push_root = |p: PathBuf, roots: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>| {
        let canon = fs::canonicalize(&p).unwrap_or(p);
        if canon.join("steamapps").is_dir() && seen.insert(canon.clone()) {
            roots.push(canon);
        }
    };

    push_root(steam_root.to_path_buf(), &mut roots, &mut seen);

    let vdf_path = steam_root.join("steamapps/libraryfolders.vdf");
    if let Ok(raw) = fs::read_to_string(&vdf_path) {
        for path in extract_vdf_values(&raw, "path") {
            let unescaped = path.replace("\\\\", "\\");
            push_root(PathBuf::from(unescaped), &mut roots, &mut seen);
        }
    }
    roots
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedManifest {
    app_id: u32,
    name: String,
    install_dir: String,
    size_on_disk: u64,
    last_played: u64,
}

fn parse_acf_manifest(raw: &str) -> Option<ParsedManifest> {
    let kv = parse_flat_vdf_pairs(raw);
    let app_id = kv.get("appid")?.parse::<u32>().ok()?;
    let name = kv
        .get("name")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("App {app_id}"));
    let install_dir = kv.get("installdir").cloned().unwrap_or_default();
    let size_on_disk = kv
        .get("sizeondisk")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let last_played = kv
        .get("lastplayed")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    Some(ParsedManifest {
        app_id,
        name,
        install_dir,
        size_on_disk,
        last_played,
    })
}

fn is_runtime_or_tool(app_id: u32, name: &str) -> bool {
    if RUNTIME_TOOL_IDS.contains(&app_id) {
        return true;
    }
    let low = name.to_ascii_lowercase();
    low.starts_with("proton ")
        || low.starts_with("steam linux runtime")
        || low.contains("steamworks common redistributables")
}

/// Reads `Playtime` and `LastPlayed` from `userdata/<id>/config/localconfig.vdf`.
fn read_playtime_and_last_played(steam_root: &Path) -> HashMap<u32, (u32, u64)> {
    let mut map: HashMap<u32, (u32, u64)> = HashMap::new();
    let userdata = steam_root.join("userdata");
    let Ok(rd) = fs::read_dir(userdata) else {
        return map;
    };
    for ent in rd.flatten() {
        let cfg = ent.path().join("config/localconfig.vdf");
        let Ok(raw) = fs::read_to_string(cfg) else {
            continue;
        };
        parse_localconfig_apps(&raw, &mut map);
    }
    map
}

fn parse_localconfig_apps(raw: &str, out: &mut HashMap<u32, (u32, u64)>) {
    let mut current_app: Option<u32> = None;
    let mut depth = 0i32;
    let mut app_depth = -1i32;
    let mut last_key = String::new();

    for line in raw.lines() {
        let t = line.trim();
        if t == "{" {
            depth += 1;
            if let Ok(aid) = last_key.parse::<u32>() {
                if aid > 0 && current_app.is_none() {
                    current_app = Some(aid);
                    app_depth = depth;
                }
            }
            continue;
        }
        if t == "}" {
            if Some(depth) == Some(app_depth) {
                current_app = None;
                app_depth = -1;
            }
            depth -= 1;
            continue;
        }
        let tokens = extract_quoted_tokens(t);
        if tokens.len() == 1 {
            last_key = tokens[0].clone();
        } else if tokens.len() >= 2 {
            let k = tokens[0].to_ascii_lowercase();
            if let Some(aid) = current_app {
                if k == "playtime" {
                    if let Ok(mins) = tokens[1].parse::<u32>() {
                        let e = out.entry(aid).or_insert((0, 0));
                        e.0 = e.0.max(mins);
                    }
                } else if k == "lastplayed" {
                    if let Ok(ts) = tokens[1].parse::<u64>() {
                        let e = out.entry(aid).or_insert((0, 0));
                        e.1 = e.1.max(ts);
                    }
                }
            }
        }
    }
}

fn classify_game_platform(steamapps: &Path, app_id: u32, install_dir: &Path) -> GamePlatform {
    if steamapps
        .join("compatdata")
        .join(app_id.to_string())
        .is_dir()
    {
        return GamePlatform::WindowsProton;
    }
    let mut saw_exe = false;
    let mut saw_linux = false;
    let mut stack = vec![(install_dir.to_path_buf(), 0u8)];
    let mut visited = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            visited += 1;
            if visited > 160 {
                break;
            }
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
            if p.is_dir() {
                if depth < 3
                    && !matches!(
                        name.as_str(),
                        "content" | "assets" | "paks" | "movies" | "audio" | "shaders"
                    )
                {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            if name.ends_with(".exe") || name.ends_with(".dll") {
                saw_exe = true;
                break;
            } else if name.ends_with(".x86_64") || name.ends_with(".so") {
                saw_linux = true;
            }
        }
        if saw_exe || visited > 160 {
            break;
        }
    }
    if saw_exe {
        GamePlatform::WindowsProton
    } else if saw_linux {
        GamePlatform::LinuxNative
    } else {
        GamePlatform::Unknown
    }
}

/// Resolves cover, hero, header and logo art from custom Soberano art dir first,
/// then Steam's `appcache/librarycache/<appid>/` (both direct and hashed subdirs).
fn resolve_game_art(steam_root: &Path, app_id: u32) -> GameArt {
    let mut art = GameArt::default();

    // 1. Custom Soberano Steam artwork overrides (~/.config/soberano/steam-art/)
    if let Ok(home) = env::var("HOME") {
        let custom_dir = PathBuf::from(home).join(".config/soberano/steam-art");
        for ext in ["jpg", "jpeg", "png", "webp"] {
            if art.cover.is_none() {
                let p = custom_dir.join(format!("{app_id}_cover.{ext}"));
                if p.is_file() {
                    art.cover = Some(p);
                }
            }
            if art.hero.is_none() {
                let p = custom_dir.join(format!("{app_id}_hero.{ext}"));
                if p.is_file() {
                    art.hero = Some(p);
                }
            }
        }
    }

    let cache_root = steam_root.join("appcache/librarycache");
    let app_dir = cache_root.join(app_id.to_string());

    // Collect candidate files in both `<appid>/` and `<appid>/<hash>/`
    let mut files = Vec::new();
    if app_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&app_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() {
                    files.push(p);
                } else if p.is_dir() {
                    if let Ok(sub) = fs::read_dir(&p) {
                        for sub_ent in sub.flatten() {
                            if sub_ent.path().is_file() {
                                files.push(sub_ent.path());
                            }
                        }
                    }
                }
            }
        }
    }

    let pick = |names: &[&str]| -> Option<PathBuf> {
        for wanted in names {
            if let Some(found) = files.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.eq_ignore_ascii_case(wanted))
                    .unwrap_or(false)
            }) {
                return Some(found.clone());
            }
        }
        None
    };

    // Also support Steam's legacy flat naming (`<appid>_library_600x900.jpg`, etc.)
    let flat_pick = |suffixes: &[&str]| -> Option<PathBuf> {
        for s in suffixes {
            let p = cache_root.join(format!("{app_id}_{s}"));
            if p.is_file() {
                return Some(p);
            }
        }
        None
    };

    if art.cover.is_none() {
        art.cover = pick(&[
            "library_600x900.jpg",
            "library_600x900_2x.jpg",
            "library_capsule.jpg",
            "library_capsule_2x.jpg",
            "library_header.jpg",
            "header.jpg",
        ])
        .or_else(|| {
            flat_pick(&[
                "library_600x900.jpg",
                "library_capsule.jpg",
                "header.jpg",
            ])
        });
    }
    if art.hero.is_none() {
        art.hero = pick(&[
            "library_hero.jpg",
            "library_hero_2x.jpg",
            "library_hero_blur.jpg",
            "library_header.jpg",
            "header.jpg",
        ])
        .or_else(|| flat_pick(&["library_hero.jpg", "header.jpg"]));
    }
    if art.header.is_none() {
        art.header = pick(&["library_header.jpg", "header.jpg"])
            .or_else(|| flat_pick(&["header.jpg"]));
    }
    if art.logo.is_none() {
        art.logo = pick(&["logo.png", "logo_2x.png"]).or_else(|| flat_pick(&["logo.png"]));
    }

    art
}

fn stat_disk_space(path: &Path) -> (u64, u64) {
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(cpath.as_ptr(), &mut st) == 0 {
            let frsize = st.f_frsize as u64;
            let total = (st.f_blocks as u64).saturating_mul(frsize);
            let avail = (st.f_bavail as u64).saturating_mul(frsize);
            return (total, avail);
        }
    }
    (0, 0)
}

fn drive_short_label(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.contains("/.local/share/Steam") || s.contains("/.steam/") {
        return "Sistema (/)".into();
    }
    if let Some(parent) = path.parent() {
        if let Some(name) = parent.file_name().and_then(|n| n.to_str()) {
            return format!("/mnt/{name}");
        }
    }
    s.to_string()
}

pub fn resolve_soberano_steam_bin() -> Option<PathBuf> {
    let home = env::var("HOME").ok()?;
    let candidates = [
        PathBuf::from(&home).join(".local/bin/soberano-steam-rs"),
        PathBuf::from(&home).join(".local/bin/soberano-steam"),
        PathBuf::from(&home).join("dotfiles/scripts/soberano-steam-rs"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

fn command_exists(name: &str) -> bool {
    let Some(pv) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&pv).any(|d| d.join(name).is_file())
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut buf = String::new();

    for ch in line.chars() {
        if escaped {
            buf.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if in_quotes {
                out.push(std::mem::take(&mut buf));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
            continue;
        }
        if in_quotes {
            buf.push(ch);
        }
    }
    out
}

fn parse_flat_vdf_pairs(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 {
            let key = tokens[0].to_ascii_lowercase();
            map.entry(key).or_insert_with(|| tokens[1].clone());
        }
    }
    map
}

fn extract_vdf_values(raw: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let tokens = extract_quoted_tokens(line);
        let mut i = 0;
        while i + 1 < tokens.len() {
            if tokens[i].eq_ignore_ascii_case(key) {
                out.push(tokens[i + 1].clone());
                i += 2;
            } else {
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_acf_manifest_cleanly() {
        let acf = r#"
"AppState"
{
    "appid"     "2183900"
    "name"      "Warhammer 40,000: Space Marine 2"
    "installdir"    "Space Marine 2"
    "SizeOnDisk"    "100619230471"
    "LastUpdated"   "1797376278"
    "LastPlayed"    "1798000000"
}
"#;
        let m = parse_acf_manifest(acf).unwrap();
        assert_eq!(m.app_id, 2183900);
        assert_eq!(m.name, "Warhammer 40,000: Space Marine 2");
        assert_eq!(m.install_dir, "Space Marine 2");
        assert_eq!(m.size_on_disk, 100619230471);
        assert_eq!(m.last_played, 1798000000);
    }

    #[test]
    fn filters_proton_and_steam_runtimes() {
        assert!(is_runtime_or_tool(1493710, "Proton Experimental"));
        assert!(is_runtime_or_tool(999999, "Steam Linux Runtime 4.0"));
        assert!(!is_runtime_or_tool(2183900, "Warhammer 40,000: Space Marine 2"));
    }

    #[test]
    fn parses_libraryfolders_vdf_paths() {
        let vdf = r#"
"libraryfolders"
{
    "0" { "path" "/home/user/.local/share/Steam" }
    "1" { "path" "/mnt/nvme-data/SteamLibrary" }
}
"#;
        let paths = extract_vdf_values(vdf, "path");
        assert_eq!(
            paths,
            vec![
                "/home/user/.local/share/Steam",
                "/mnt/nvme-data/SteamLibrary"
            ]
        );
    }

    #[test]
    fn formats_bytes_and_playtime() {
        assert_eq!(format_bytes(107374182400), "100.0 GiB");
        assert_eq!(format_playtime(0), "Nunca jogado");
        assert_eq!(format_playtime(45), "45 min");
        assert_eq!(format_playtime(150), "2.5 h");
    }

    #[test]
    fn verify_terminal_args_never_interpolate_untrusted_paths() {
        let hostile = Path::new("/home/o'connor/$USER;rm -rf/café/soberano-steam-rs");
        let kitty = build_verify_terminal_args("kitty", hostile, 2183900);
        // Script is constant and contains zero path interpolation; path sits strictly in $1
        assert_eq!(kitty[0], "bash");
        assert_eq!(kitty[1], "-c");
        assert_eq!(kitty[2], VERIFY_TERMINAL_SCRIPT);
        assert_eq!(kitty[3], "_");
        assert_eq!(kitty[4], hostile.as_os_str());
        assert_eq!(kitty[5], "2183900");

        let wez = build_verify_terminal_args("wezterm", hostile, 730);
        assert_eq!(wez[0], "start");
        assert_eq!(wez[1], "--");
        assert_eq!(wez[6], hostile.as_os_str());
        assert_eq!(wez[7], "730");

        let alac = build_verify_terminal_args("alacritty", hostile, 570);
        assert_eq!(alac[0], "-e");
        assert_eq!(alac[5], hostile.as_os_str());
    }
}
