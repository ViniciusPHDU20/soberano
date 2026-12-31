//! Native multi-drive Steam library scanner (VDF/ACF), local artwork resolver
//! (supporting both flat and hashed-subdir `librarycache` layouts plus custom
//! Soberano artwork), playtime reader, and Soberano Steam hybrid game launcher.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::CString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Output, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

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
    pub installed: bool,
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
    pub logged_in: bool,
    pub account_name: String,
    pub steam_id: u64,
    pub online_synced: bool,
    pub sync_note: Option<String>,
}

impl Default for SteamSnapshot {
    fn default() -> Self {
        Self {
            steam_root: None,
            drives: Vec::new(),
            games: Vec::new(),
            has_soberano_steam: false,
            has_steam_cli: false,
            logged_in: false,
            account_name: String::new(),
            steam_id: 0,
            online_synced: false,
            sync_note: None,
        }
    }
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
            ..Default::default()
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
                    installed: true,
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
        ..Default::default()
    }
}

// ── Headless `soberano-steam-rs` NDJSON Backend Client ──────────────────────

#[derive(Debug, Deserialize)]
struct BackendDriveJson {
    path: String,
    label: String,
    total_bytes: u64,
    free_bytes: u64,
}

#[derive(Debug, Deserialize)]
struct BackendGameJson {
    app_id: u32,
    name: String,
    installed: bool,
    #[serde(default)]
    install_dir: String,
    #[serde(default)]
    library_root: String,
    #[serde(default)]
    size_on_disk: u64,
    #[serde(default)]
    last_played: u64,
    #[serde(default)]
    playtime_minutes: u32,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default)]
    hero: Option<String>,
    #[serde(default)]
    header: Option<String>,
    #[serde(default)]
    logo: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BackendLibraryJson {
    #[serde(default)]
    logged_in: bool,
    #[serde(default)]
    account_name: String,
    #[serde(default)]
    steam_id: u64,
    #[serde(default)]
    online_synced: bool,
    #[serde(default)]
    sync_note: Option<String>,
    #[serde(default)]
    drives: Vec<BackendDriveJson>,
    #[serde(default)]
    games: Vec<BackendGameJson>,
}

fn platform_from_slug(slug: &str) -> GamePlatform {
    match slug.trim().to_ascii_lowercase().as_str() {
        "native" | "linux" => GamePlatform::LinuxNative,
        "proton" | "windows" => GamePlatform::WindowsProton,
        _ => GamePlatform::Unknown,
    }
}

fn non_empty_path(s: Option<String>) -> Option<PathBuf> {
    s.filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Pure parser turning `soberano-steam-rs --library-json` output into a `SteamSnapshot`.
pub fn parse_library_json(
    raw: &str,
    steam_root: Option<PathBuf>,
    has_steam_cli: bool,
) -> Result<SteamSnapshot, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Resposta JSON vazia do backend soberano-steam-rs.".to_string())?;
    let parsed: BackendLibraryJson =
        serde_json::from_str(line).map_err(|e| format!("JSON inválido de biblioteca: {e}"))?;

    let games: Vec<SteamGame> = parsed
        .games
        .into_iter()
        .filter(|g| !is_runtime_or_tool(g.app_id, &g.name))
        .map(|g| SteamGame {
            app_id: g.app_id,
            name: g.name,
            installed: g.installed,
            install_dir: PathBuf::from(g.install_dir),
            library_root: PathBuf::from(g.library_root),
            size_on_disk: g.size_on_disk,
            last_played: g.last_played,
            playtime_minutes: g.playtime_minutes,
            platform: platform_from_slug(&g.platform),
            art: GameArt {
                cover: non_empty_path(g.cover),
                hero: non_empty_path(g.hero),
                header: non_empty_path(g.header),
                logo: non_empty_path(g.logo),
            },
        })
        .collect();

    let drives = parsed
        .drives
        .into_iter()
        .map(|d| {
            let path = PathBuf::from(d.path);
            let real_count = games
                .iter()
                .filter(|g| g.installed && g.library_root == path)
                .count();
            SteamDrive {
                path,
                label: d.label,
                total_bytes: d.total_bytes,
                free_bytes: d.free_bytes,
                game_count: real_count,
            }
        })
        .collect();

    Ok(SteamSnapshot {
        steam_root,
        drives,
        games,
        has_soberano_steam: true,
        has_steam_cli,
        logged_in: parsed.logged_in,
        account_name: parsed.account_name,
        steam_id: parsed.steam_id,
        online_synced: parsed.online_synced,
        sync_note: parsed.sync_note,
    })
}

/// Scans the unified Steam library via headless `soberano-steam-rs --library-json [--online]`
/// when installed (discovering BOTH installed games and cloud/owned titles with 0 GUI),
/// falling back seamlessly to the local `.acf` scanner when `soberano-steam-rs` is absent.
pub fn scan_steam_library_with_backend(online: bool) -> SteamSnapshot {
    let steam_root = find_steam_root();
    let has_steam_cli = command_exists("steam");
    if let Some(bin) = resolve_soberano_steam_bin() {
        let mut cmd = Command::new(&bin);
        cmd.arg("--library-json");
        if online {
            cmd.arg("--online");
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Ok(snap) = parse_library_json(&text, steam_root, has_steam_cli) {
                    return snap;
                }
            }
        }
    }
    scan_steam_library()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QrAuthEvent {
    Status(String),
    Qr {
        url: String,
        size: usize,
        rows: Vec<String>,
    },
    Tapped(String),
    Authenticated {
        account_name: String,
        steam_id: u64,
    },
    Error(String),
}

pub fn parse_qr_event(line: &str) -> Option<QrAuthEvent> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let ev = v.get("event")?.as_str()?;
    match ev {
        "status" => Some(QrAuthEvent::Status(
            v.get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Conectando...")
                .to_string(),
        )),
        "qr" => {
            let url = v.get("url")?.as_str()?.to_string();
            let size = v.get("size")?.as_u64()? as usize;
            let rows: Vec<String> = v
                .get("rows")?
                .as_array()?
                .iter()
                .filter_map(|r| r.as_str().map(String::from))
                .collect();
            if size == 0 || rows.len() != size {
                return None;
            }
            Some(QrAuthEvent::Qr { url, size, rows })
        }
        "tapped" => Some(QrAuthEvent::Tapped(
            v.get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Celular detectado — confirme no app Steam Mobile!")
                .to_string(),
        )),
        "authenticated" => Some(QrAuthEvent::Authenticated {
            account_name: v
                .get("account_name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            steam_id: v.get("steam_id").and_then(|s| s.as_u64()).unwrap_or(0),
        }),
        "error" => Some(QrAuthEvent::Error(
            v.get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Falha na autenticação QR.")
                .to_string(),
        )),
        _ => None,
    }
}

pub struct QrAuthHandle {
    child: Arc<Mutex<Option<Child>>>,
}

impl QrAuthHandle {
    pub fn cancel(&self) {
        let taken = self.child.lock().ok().and_then(|mut g| g.take());
        if let Some(mut c) = taken {
            thread::spawn(move || {
                let _ = c.kill();
                let _ = c.wait();
            });
        }
    }
}

impl Drop for QrAuthHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn spawn_qr_auth_stream() -> Result<(QrAuthHandle, mpsc::Receiver<QrAuthEvent>), String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err(
            "Instale o módulo opcional soberano-steam-rs para autenticar via QR Code no Big Picture."
                .into(),
        );
    };
    let mut child = Command::new(&bin)
        .arg("--auth-qr-json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao iniciar autenticação QR: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Pipe stdout indisponível para QR Auth.".to_string())?;
    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_wait = Arc::clone(&child_arc);
    let (tx, rx) = mpsc::channel::<QrAuthEvent>();

    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut saw_terminal = false;
        for line in reader.lines().map_while(Result::ok) {
            if let Some(ev) = parse_qr_event(&line) {
                if matches!(ev, QrAuthEvent::Authenticated { .. } | QrAuthEvent::Error(_)) {
                    saw_terminal = true;
                }
                if tx.send(ev).is_err() {
                    break;
                }
            }
        }
        if let Ok(mut g) = child_wait.lock() {
            if let Some(mut c) = g.take() {
                if let Ok(st) = c.wait() {
                    if !st.success() && !saw_terminal {
                        let _ = tx.send(QrAuthEvent::Error(format!(
                            "Processo de autenticação QR encerrou inesperadamente ({}).",
                            format_exit_status(&st)
                        )));
                    }
                }
            }
        }
    });

    Ok((QrAuthHandle { child: child_arc }, rx))
}

fn format_exit_status(status: &ExitStatus) -> String {
    if let Some(code) = status.code() {
        format!("exit {code}")
    } else if let Some(sig) = status.signal() {
        format!("sinal {sig}")
    } else {
        "encerrado anormalmente".to_string()
    }
}

fn stderr_snippet(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or("")
        .to_string()
}

/// Validates process exit status for JSON-returning backend commands.
/// - If exit status succeeded, returns parsed JSON result.
/// - If exit status failed:
///   - If stdout produced a structured JSON error (`ok == false`) with a message, preserves it;
///   - If stdout was empty, unparseable, OR falsely claimed `ok == true` despite non-zero exit,
///     returns `Err(...)` with the real exit status and stderr snippet.
fn validate_json_process_output<T, FParse, FOk, FMsg>(
    op: &str,
    out: &Output,
    parse: FParse,
    is_ok: FOk,
    msg_of: FMsg,
) -> Result<T, String>
where
    FParse: FnOnce(&str) -> Result<T, String>,
    FOk: Fn(&T) -> bool,
    FMsg: Fn(&T) -> Option<&str>,
{
    let stdout = String::from_utf8_lossy(&out.stdout);
    let parsed = parse(&stdout);
    if out.status.success() {
        return parsed;
    }
    let st_desc = format_exit_status(&out.status);
    let err_tail = stderr_snippet(out);
    match parsed {
        Ok(res) if !is_ok(&res) => {
            if msg_of(&res).map(|m| !m.trim().is_empty()).unwrap_or(false) {
                Ok(res)
            } else if !err_tail.is_empty() {
                Err(format!("{op} falhou ({st_desc}): {err_tail}"))
            } else {
                Err(format!("{op} falhou ({st_desc})."))
            }
        }
        Ok(_) => Err(if err_tail.is_empty() {
            format!("{op} encerrou com erro ({st_desc}) apesar de stdout indicar sucesso.")
        } else {
            format!("{op} encerrou com erro ({st_desc}): {err_tail}")
        }),
        Err(parse_err) => Err(if !err_tail.is_empty() {
            format!("{op} falhou ({st_desc}): {err_tail}")
        } else {
            format!("{op} falhou ({st_desc}): {parse_err}")
        }),
    }
}

pub fn logout_steam_account() -> Result<(), String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("soberano-steam-rs não está instalado.".into());
    };
    let out = Command::new(&bin)
        .arg("--auth-logout-json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao desconectar conta Steam: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let tail = stderr_snippet(&out);
        let st = format_exit_status(&out.status);
        if tail.is_empty() {
            Err(format!(
                "Backend retornou erro ao desconectar sessão Steam ({st})."
            ))
        } else {
            Err(format!("Erro ao desconectar sessão Steam ({st}): {tail}"))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum InstallEvent {
    Progress {
        app_id: u32,
        game_name: String,
        bytes_done: u64,
        bytes_total: u64,
        speed_bps: f64,
        percent: f64,
        status: String,
    },
    Finished {
        app_id: u32,
        game_name: String,
        library_root: PathBuf,
    },
    Paused {
        app_id: u32,
        library_root: PathBuf,
    },
    AuthRequired {
        app_id: u32,
        message: String,
    },
    Error {
        app_id: u32,
        message: String,
    },
}

pub fn parse_install_event(line: &str) -> Option<InstallEvent> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let ev = v.get("event")?.as_str()?;
    let app_id = v.get("app_id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    match ev {
        "progress" => Some(InstallEvent::Progress {
            app_id,
            game_name: v
                .get("game_name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            bytes_done: v.get("bytes_done").and_then(|x| x.as_u64()).unwrap_or(0),
            bytes_total: v.get("bytes_total").and_then(|x| x.as_u64()).unwrap_or(0),
            speed_bps: v.get("speed_bps").and_then(|x| x.as_f64()).unwrap_or(0.0),
            percent: v
                .get("percent")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0)
                .clamp(0.0, 100.0),
            status: v
                .get("status")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
        }),
        "finished" => Some(InstallEvent::Finished {
            app_id,
            game_name: v
                .get("game_name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            library_root: PathBuf::from(
                v.get("library_root")
                    .and_then(|s| s.as_str())
                    .unwrap_or(""),
            ),
        }),
        "paused" => Some(InstallEvent::Paused {
            app_id,
            library_root: PathBuf::from(
                v.get("library_root")
                    .and_then(|s| s.as_str())
                    .unwrap_or(""),
            ),
        }),
        "error" => {
            let msg = v
                .get("message")
                .and_then(|s| s.as_str())
                .unwrap_or("Falha no download Steam CDN.")
                .to_string();
            if v.get("code").and_then(|s| s.as_str()) == Some("auth_required") {
                Some(InstallEvent::AuthRequired {
                    app_id,
                    message: msg,
                })
            } else {
                Some(InstallEvent::Error {
                    app_id,
                    message: msg,
                })
            }
        }
        _ => None,
    }
}

pub struct InstallHandle {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl InstallHandle {
    fn signal_and_reap(&self, cmd: &[u8]) {
        if let Ok(mut sin_g) = self.stdin.lock() {
            if let Some(mut sin) = sin_g.take() {
                let _ = sin.write_all(cmd);
                let _ = sin.flush();
                drop(sin);
            }
        }
        let child_arc = Arc::clone(&self.child);
        thread::spawn(move || {
            for _ in 0..50 {
                if let Ok(mut g) = child_arc.lock() {
                    match g.as_mut() {
                        Some(c) => {
                            if let Ok(Some(_)) = c.try_wait() {
                                *g = None;
                                return;
                            }
                        }
                        None => return,
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
            if let Ok(mut g) = child_arc.lock() {
                if let Some(mut c) = g.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
        });
    }

    /// Signals graceful pause via stdin ("pause\n" + EOF) so `soberano-steam-rs` stops
    /// in-flight CDN workers cleanly while preserving `steamapps/downloading/<appid>/` for SHA-1 resume.
    pub fn pause(&self) {
        self.signal_and_reap(b"pause\n");
    }

    /// Signals graceful cancellation via stdin ("cancel\n" + EOF) so `soberano-steam-rs`
    /// stops in-flight depot workers and deletes staging dirs cleanly, with a fallback kill after 5s.
    pub fn cancel(&self) {
        self.signal_and_reap(b"cancel\n");
    }
}

/// Safely discards a paused download staging directory (`<drive>/steamapps/downloading/<app_id>`)
/// with strict canonical-path confinement (non-symlink direct child of `steamapps/downloading/`).
pub fn discard_paused_staging(drive: &Path, app_id: u32) -> Result<u64, String> {
    if app_id == 0 {
        return Err("AppID inválido.".into());
    }
    let dl_root = drive.join("steamapps").join("downloading");
    if !dl_root.is_dir() {
        return Ok(0);
    }
    let dl_canon = fs::canonicalize(&dl_root)
        .map_err(|e| format!("Pasta downloading inacessível: {e}"))?;
    let target = dl_canon.join(app_id.to_string());
    let Ok(meta) = fs::symlink_metadata(&target) else {
        return Ok(0);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Recusando remover staging inválido ou symlink.".into());
    }
    let target_canon = fs::canonicalize(&target)
        .map_err(|e| format!("Falha ao resolver staging: {e}"))?;
    if target_canon.parent() != Some(dl_canon.as_path()) {
        return Err("Caminho de staging escapou de steamapps/downloading.".into());
    }
    let bytes = dir_size_bytes(&target_canon);
    fs::remove_dir_all(&target_canon)
        .map_err(|e| format!("Falha ao descartar staging pausado: {e}"))?;
    Ok(bytes)
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            if let Ok(m) = fs::symlink_metadata(&p) {
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_dir() {
                    stack.push(p);
                } else if m.is_file() {
                    total = total.saturating_add(m.len());
                }
            }
        }
    }
    total
}

impl Drop for InstallHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn spawn_install_stream(
    app_id: u32,
    drive: Option<&Path>,
) -> Result<(InstallHandle, mpsc::Receiver<InstallEvent>), String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err(
            "Instale o módulo opcional soberano-steam-rs para baixar e instalar jogos pelo Big Picture."
                .into(),
        );
    };
    let mut cmd = Command::new(&bin);
    cmd.args(["--install", &app_id.to_string(), "--progress-json", "--cancel-on-stdin"]);
    if let Some(drv) = drive {
        cmd.arg("--drive").arg(drv);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao iniciar download do AppID {app_id}: {e}"))?;
    let stdin = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Pipe stdout indisponível para download.".to_string())?;

    let stdin_arc = Arc::new(Mutex::new(stdin));
    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_wait = Arc::clone(&child_arc);
    let (tx, rx) = mpsc::channel::<InstallEvent>();

    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut saw_terminal = false;
        for line in reader.lines().map_while(Result::ok) {
            if let Some(ev) = parse_install_event(&line) {
                if matches!(
                    ev,
                    InstallEvent::Finished { .. }
                        | InstallEvent::Paused { .. }
                        | InstallEvent::Error { .. }
                        | InstallEvent::AuthRequired { .. }
                ) {
                    saw_terminal = true;
                }
                if tx.send(ev).is_err() {
                    break;
                }
            }
        }
        if let Ok(mut g) = child_wait.lock() {
            if let Some(mut c) = g.take() {
                if let Ok(st) = c.wait() {
                    if !st.success() && !saw_terminal {
                        let _ = tx.send(InstallEvent::Error {
                            app_id,
                            message: format!(
                                "Processo de instalação encerrou inesperadamente ({}).",
                                format_exit_status(&st)
                            ),
                        });
                    }
                }
            }
        }
    });

    Ok((
        InstallHandle {
            stdin: stdin_arc,
            child: child_arc,
        },
        rx,
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UninstallResult {
    pub ok: bool,
    pub app_id: u32,
    pub name: String,
    pub freed_bytes: u64,
    pub message: Option<String>,
}

pub fn parse_uninstall_json(raw: &str) -> Result<UninstallResult, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Resposta JSON vazia ao desinstalar.".to_string())?;
    let v: serde_json::Value =
        serde_json::from_str(line).map_err(|e| format!("JSON inválido ao desinstalar: {e}"))?;
    Ok(UninstallResult {
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
        app_id: v.get("app_id").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        freed_bytes: v.get("freed_bytes").and_then(|x| x.as_u64()).unwrap_or(0),
        message: v
            .get("message")
            .and_then(|x| x.as_str())
            .map(String::from),
    })
}

pub fn uninstall_steam_game_headless(app_id: u32) -> Result<UninstallResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Desinstalação integrada requer soberano-steam-rs.".into());
    };
    let out = Command::new(&bin)
        .args(["--uninstall", &app_id.to_string(), "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao executar desinstalação: {e}"))?;
    validate_json_process_output(
        "Desinstalação",
        &out,
        parse_uninstall_json,
        |r| r.ok,
        |r| r.message.as_deref(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyResult {
    pub ok: bool,
    pub app_id: u32,
    pub name: String,
    pub checked_files: usize,
    pub ok_files: usize,
    pub missing: usize,
    pub corrupt: usize,
    pub message: Option<String>,
}

pub fn parse_verify_json(raw: &str) -> Result<VerifyResult, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Resposta JSON vazia na verificação SHA-1.".to_string())?;
    let v: serde_json::Value =
        serde_json::from_str(line).map_err(|e| format!("JSON inválido na verificação: {e}"))?;
    Ok(VerifyResult {
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
        app_id: v.get("app_id").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        checked_files: v.get("checked_files").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        ok_files: v.get("ok_files").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        missing: v.get("missing").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        corrupt: v.get("corrupt").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        message: v
            .get("message")
            .and_then(|x| x.as_str())
            .map(String::from),
    })
}

pub fn verify_steam_game_headless(app_id: u32) -> Result<VerifyResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Verificação SHA-1 integrada requer soberano-steam-rs.".into());
    };
    let out = Command::new(&bin)
        .args(["--verify-json", &app_id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao executar verificação SHA-1: {e}"))?;
    validate_json_process_output(
        "Verificação SHA-1",
        &out,
        parse_verify_json,
        |r| r.ok,
        |r| r.message.as_deref(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtUpdate {
    pub app_id: u32,
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
}

pub fn parse_art_event(line: &str) -> Option<ArtUpdate> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if v.get("event")?.as_str()? != "art" {
        return None;
    }
    let app_id = v.get("app_id")?.as_u64()? as u32;
    let cover = non_empty_path(v.get("cover").and_then(|s| s.as_str()).map(String::from));
    let hero = non_empty_path(v.get("hero").and_then(|s| s.as_str()).map(String::from));
    Some(ArtUpdate {
        app_id,
        cover,
        hero,
    })
}

pub fn spawn_fetch_art_stream(app_ids: Vec<u32>) -> Option<mpsc::Receiver<ArtUpdate>> {
    if app_ids.is_empty() {
        return None;
    }
    let bin = resolve_soberano_steam_bin()?;
    let mut cmd = Command::new(&bin);
    cmd.arg("--fetch-art-json");
    for id in app_ids.iter().take(48) {
        cmd.arg(id.to_string());
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel::<ArtUpdate>();

    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(ev) = parse_art_event(&line) {
                if tx.send(ev).is_err() {
                    break;
                }
            }
        }
        let _ = child.wait();
    });
    Some(rx)
}

pub fn format_speed(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 {
        return "0 MB/s".into();
    }
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    if bps >= MB {
        format!("{:.1} MB/s", bps / MB)
    } else if bps >= KB {
        format!("{:.0} KB/s", bps / KB)
    } else {
        format!("{:.0} B/s", bps)
    }
}

// ── Headless Steam Storage Manager Client ───────────────────────────────────

#[derive(Clone, Debug, Deserialize)]
pub struct StorageGame {
    pub app_id: u32,
    pub name: String,
    #[serde(default)]
    pub size_on_disk: u64,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub install_dir: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StorageDriveDetail {
    pub path: String,
    pub label: String,
    #[serde(default)]
    pub fstype: String,
    #[serde(default)]
    pub is_ntfs_or_fat: bool,
    #[serde(default)]
    pub is_primary: bool,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub free_bytes: u64,
    #[serde(default)]
    pub steam_games_bytes: u64,
    #[serde(default)]
    pub cache_bytes: u64,
    #[serde(default)]
    pub other_used_bytes: u64,
    #[serde(default)]
    pub games: Vec<StorageGame>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CandidateMount {
    pub mount_point: String,
    pub device: String,
    pub fstype: String,
    #[serde(default)]
    pub is_ntfs_or_fat: bool,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub free_bytes: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UnmountedPartition {
    pub device: String,
    pub label: String,
    pub fstype: String,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct StorageSnapshot {
    #[serde(default)]
    pub drives: Vec<StorageDriveDetail>,
    #[serde(default)]
    pub available_mounts: Vec<CandidateMount>,
    #[serde(default)]
    pub unmounted_partitions: Vec<UnmountedPartition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageActionResult {
    pub ok: bool,
    pub freed_bytes: u64,
    pub library_root: Option<String>,
    pub mount_point: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MoveEvent {
    Progress {
        app_id: u32,
        game_name: String,
        dest_label: String,
        bytes_done: u64,
        bytes_total: u64,
        speed_bps: f64,
        percent: f64,
        status: String,
    },
    Finished {
        app_id: u32,
        game_name: String,
        to: PathBuf,
        bytes: u64,
    },
    Error {
        app_id: u32,
        message: String,
    },
}

pub fn parse_storage_snapshot_json(raw: &str) -> Result<StorageSnapshot, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Resposta JSON vazia do gestor de discos.".to_string())?;
    serde_json::from_str::<StorageSnapshot>(line)
        .map_err(|e| format!("JSON inválido do gestor de discos: {e}"))
}

pub fn parse_storage_action_json(raw: &str) -> Result<StorageActionResult, String> {
    let line = raw
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Resposta JSON vazia na ação de disco.".to_string())?;
    let v: serde_json::Value =
        serde_json::from_str(line).map_err(|e| format!("JSON inválido na ação de disco: {e}"))?;
    Ok(StorageActionResult {
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
        freed_bytes: v.get("freed_bytes").and_then(|x| x.as_u64()).unwrap_or(0),
        library_root: v
            .get("library_root")
            .and_then(|x| x.as_str())
            .map(String::from),
        mount_point: v
            .get("mount_point")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from),
        message: v
            .get("message")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

pub fn parse_move_event(line: &str) -> Option<MoveEvent> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let ev = v.get("event")?.as_str()?;
    let app_id = v.get("app_id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    match ev {
        "progress" => Some(MoveEvent::Progress {
            app_id,
            game_name: v
                .get("game_name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            dest_label: v
                .get("dest_label")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            bytes_done: v.get("bytes_done").and_then(|x| x.as_u64()).unwrap_or(0),
            bytes_total: v.get("bytes_total").and_then(|x| x.as_u64()).unwrap_or(0),
            speed_bps: v.get("speed_bps").and_then(|x| x.as_f64()).unwrap_or(0.0),
            percent: v
                .get("percent")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0)
                .clamp(0.0, 100.0),
            status: v
                .get("status")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
        }),
        "finished" => Some(MoveEvent::Finished {
            app_id,
            game_name: v
                .get("game_name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            to: PathBuf::from(v.get("to").and_then(|s| s.as_str()).unwrap_or("")),
            bytes: v.get("bytes").and_then(|x| x.as_u64()).unwrap_or(0),
        }),
        "error" => Some(MoveEvent::Error {
            app_id,
            message: v
                .get("message")
                .and_then(|s| s.as_str())
                .unwrap_or("Falha ao mover jogo entre discos.")
                .to_string(),
        }),
        _ => None,
    }
}

pub fn fetch_storage_snapshot() -> Result<StorageSnapshot, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Gestor de Armazenamento requer o backend soberano-steam-rs.".into());
    };
    let out = Command::new(&bin)
        .arg("--storage-json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao consultar discos: {e}"))?;
    validate_json_process_output(
        "Consulta de armazenamento",
        &out,
        parse_storage_snapshot_json,
        |_| true,
        |_| None,
    )
}

pub fn storage_add_library(path: &Path) -> Result<StorageActionResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Backend soberano-steam-rs indisponível.".into());
    };
    let out = Command::new(&bin)
        .arg("--storage-add-library")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao adicionar biblioteca: {e}"))?;
    validate_json_process_output(
        "Adicionar biblioteca",
        &out,
        parse_storage_action_json,
        |r| r.ok,
        |r| Some(r.message.as_str()),
    )
}

pub fn storage_remove_library(path: &Path) -> Result<StorageActionResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Backend soberano-steam-rs indisponível.".into());
    };
    let out = Command::new(&bin)
        .arg("--storage-remove-library")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao remover biblioteca: {e}"))?;
    validate_json_process_output(
        "Remover biblioteca",
        &out,
        parse_storage_action_json,
        |r| r.ok,
        |r| Some(r.message.as_str()),
    )
}

pub fn storage_mount_partition(device: &str) -> Result<StorageActionResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Backend soberano-steam-rs indisponível.".into());
    };
    let out = Command::new(&bin)
        .args(["--storage-mount", device])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao montar disco: {e}"))?;
    validate_json_process_output(
        "Montar partição",
        &out,
        parse_storage_action_json,
        |r| r.ok,
        |r| Some(r.message.as_str()),
    )
}

pub fn storage_clean_cache(lib_path: &Path) -> Result<StorageActionResult, String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Backend soberano-steam-rs indisponível.".into());
    };
    let out = Command::new(&bin)
        .arg("--storage-clean-cache")
        .arg(lib_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao limpar cache: {e}"))?;
    validate_json_process_output(
        "Limpar cache",
        &out,
        parse_storage_action_json,
        |r| r.ok,
        |r| Some(r.message.as_str()),
    )
}

pub fn spawn_storage_move_stream(
    app_id: u32,
    dest_lib: &Path,
) -> Result<(InstallHandle, mpsc::Receiver<MoveEvent>), String> {
    let Some(bin) = resolve_soberano_steam_bin() else {
        return Err("Mover jogos entre discos requer o backend soberano-steam-rs.".into());
    };
    let mut child = Command::new(&bin)
        .args(["--storage-move", &app_id.to_string(), "--to"])
        .arg(dest_lib)
        .args(["--progress-json", "--cancel-on-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao iniciar movimentação do AppID {app_id}: {e}"))?;

    let stdin = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Pipe stdout indisponível para movimentação.".to_string())?;
    let stdin_arc = Arc::new(Mutex::new(stdin));
    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_wait = Arc::clone(&child_arc);
    let (tx, rx) = mpsc::channel::<MoveEvent>();

    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut saw_terminal = false;
        for line in reader.lines().map_while(Result::ok) {
            if let Some(ev) = parse_move_event(&line) {
                if matches!(ev, MoveEvent::Finished { .. } | MoveEvent::Error { .. }) {
                    saw_terminal = true;
                }
                if tx.send(ev).is_err() {
                    break;
                }
            }
        }
        if let Ok(mut g) = child_wait.lock() {
            if let Some(mut c) = g.take() {
                if let Ok(st) = c.wait() {
                    if !st.success() && !saw_terminal {
                        let _ = tx.send(MoveEvent::Error {
                            app_id,
                            message: format!(
                                "Processo de movimentação encerrou inesperadamente ({}).",
                                format_exit_status(&st)
                            ),
                        });
                    }
                }
            }
        }
    });

    Ok((
        InstallHandle {
            stdin: stdin_arc,
            child: child_arc,
        },
        rx,
    ))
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

    // 3. Fallback to Soberano Steam CDN art cache (~/.cache/soberano/steam/art/)
    if let Ok(home) = env::var("HOME") {
        let cache_dir = env::var("XDG_CACHE_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".cache"))
            .join("soberano/steam/art");
        if art.cover.is_none() {
            let p = cache_dir.join(format!("{app_id}_cover.jpg"));
            if p.is_file() {
                art.cover = Some(p);
            }
        }
        if art.hero.is_none() {
            let p = cache_dir.join(format!("{app_id}_hero.jpg"));
            if p.is_file() {
                art.hero = Some(p);
            }
        }
        if art.header.is_none() {
            let p = cache_dir.join(format!("{app_id}_header.jpg"));
            if p.is_file() {
                art.header = Some(p);
            }
        }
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
    // 1. Prefer sibling next to the canonicalized executable so dev/release builds
    //    and `~/dotfiles/scripts/` installs always pair matching versions (even when
    //    the optional standalone desktop entry is disabled in features.conf).
    if let Ok(exe) = env::current_exe() {
        for cand_exe in [fs::canonicalize(&exe).ok(), Some(exe)]
            .into_iter()
            .flatten()
        {
            if let Some(dir) = cand_exe.parent() {
                let sibling = dir.join("soberano-steam-rs");
                if sibling.is_file() {
                    return Some(sibling);
                }
            }
        }
    }
    if let Ok(home) = env::var("HOME") {
        for c in [
            PathBuf::from(&home).join(".local/bin/soberano-steam-rs"),
            PathBuf::from(&home).join(".local/bin/soberano-steam"),
        ] {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    if let Some(pv) = env::var_os("PATH") {
        for dir in env::split_paths(&pv) {
            let c = dir.join("soberano-steam-rs");
            if c.is_file() {
                return Some(c);
            }
        }
    }
    if let Ok(home) = env::var("HOME") {
        let fallback = PathBuf::from(&home).join("dotfiles/scripts/soberano-steam-rs");
        if fallback.is_file() {
            return Some(fallback);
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
    fn parses_backend_library_json_installed_and_cloud_games() {
        let raw = r#"{"logged_in":true,"account_name":"player","steam_id":76561198000000001,"online_synced":true,"sync_note":null,"drives":[{"path":"/mnt/games/SteamLibrary","label":"games","total_bytes":1000000000000,"free_bytes":500000000000,"game_count":1}],"games":[{"app_id":2183900,"name":"Space Marine 2","installed":true,"install_dir":"/mnt/games/SteamLibrary/steamapps/common/Space Marine 2","library_root":"/mnt/games/SteamLibrary","size_on_disk":100000000000,"last_played":1798000000,"playtime_minutes":240,"platform":"proton","cover":"/tmp/c.jpg","hero":null,"header":null,"logo":null},{"app_id":1245620,"name":"Elden Ring","installed":false,"install_dir":"","library_root":"","size_on_disk":0,"last_played":0,"playtime_minutes":90,"platform":"proton","cover":null,"hero":null,"header":null,"logo":null}]}"#;
        let snap = parse_library_json(raw, None, false).unwrap();
        assert!(snap.logged_in);
        assert_eq!(snap.account_name, "player");
        assert_eq!(snap.steam_id, 76561198000000001);
        assert!(snap.online_synced);
        assert_eq!(snap.drives.len(), 1);
        assert_eq!(snap.games.len(), 2);
        assert!(snap.games[0].installed);
        assert!(!snap.games[1].installed);
        assert_eq!(snap.games[0].art.cover.as_deref(), Some(Path::new("/tmp/c.jpg")));
        assert!(snap.games[1].art.cover.is_none());
    }

    #[test]
    fn parses_qr_install_verify_uninstall_and_art_ndjson_events() {
        assert_eq!(
            parse_qr_event(r#"{"event":"qr","url":"https://s.team/q/1/x","size":2,"rows":["10","01"]}"#),
            Some(QrAuthEvent::Qr {
                url: "https://s.team/q/1/x".into(),
                size: 2,
                rows: vec!["10".into(), "01".into()],
            })
        );
        assert_eq!(
            parse_qr_event(r#"{"event":"authenticated","account_name":"bro","steam_id":42}"#),
            Some(QrAuthEvent::Authenticated {
                account_name: "bro".into(),
                steam_id: 42,
            })
        );
        assert_eq!(
            parse_install_event(r#"{"event":"error","code":"auth_required","app_id":730,"message":"login"}"#),
            Some(InstallEvent::AuthRequired {
                app_id: 730,
                message: "login".into(),
            })
        );
        assert_eq!(
            parse_install_event(r#"{"event":"progress","app_id":730,"game_name":"CS2","bytes_done":500,"bytes_total":1000,"speed_bps":10485760.0,"percent":50.0,"status":"Baixando"}"#),
            Some(InstallEvent::Progress {
                app_id: 730,
                game_name: "CS2".into(),
                bytes_done: 500,
                bytes_total: 1000,
                speed_bps: 10485760.0,
                percent: 50.0,
                status: "Baixando".into(),
            })
        );
        let ver = parse_verify_json(r#"{"ok":true,"app_id":730,"name":"CS2","checked_files":10,"ok_files":10,"missing":0,"corrupt":0}"#).unwrap();
        assert!(ver.ok);
        assert_eq!(ver.ok_files, 10);

        let un = parse_uninstall_json(r#"{"ok":true,"app_id":730,"name":"CS2","freed_bytes":5000}"#).unwrap();
        assert!(un.ok);
        assert_eq!(un.freed_bytes, 5000);

        let art = parse_art_event(r#"{"event":"art","app_id":730,"cover":"/tmp/730_c.jpg","hero":null}"#).unwrap();
        assert_eq!(art.app_id, 730);
        assert_eq!(art.cover.as_deref(), Some(Path::new("/tmp/730_c.jpg")));
        assert!(art.hero.is_none());

        assert_eq!(format_speed(15.5 * 1024.0 * 1024.0), "15.5 MB/s");
        assert_eq!(format_speed(512.0 * 1024.0), "512 KB/s");
    }

    #[test]
    fn parses_storage_snapshot_actions_and_move_events() {
        let snap_raw = r#"{"steam_root":"/home/u/.local/share/Steam","drives":[{"path":"/mnt/nvme-data/SteamLibrary","label":"nvme-data","fstype":"ext4","is_ntfs_or_fat":false,"is_primary":false,"total_bytes":1000000000000,"free_bytes":900000000000,"steam_games_bytes":50000000000,"cache_bytes":100000000,"other_used_bytes":49900000000,"games":[{"app_id":2183900,"name":"Space Marine 2","size_on_disk":50000000000,"platform":"proton","install_dir":"/mnt/nvme-data/SteamLibrary/steamapps/common/Space Marine 2"}]}],"available_mounts":[{"mount_point":"/mnt/extra","device":"/dev/sdb1","fstype":"ext4","is_ntfs_or_fat":false,"total_bytes":500000000000,"free_bytes":480000000000}],"unmounted_partitions":[{"device":"/dev/sdc1","label":"Backup","fstype":"ext4","size_bytes":250000000000}]}"#;
        let snap = parse_storage_snapshot_json(snap_raw).unwrap();
        assert_eq!(snap.drives.len(), 1);
        assert_eq!(snap.drives[0].games.len(), 1);
        assert_eq!(snap.available_mounts.len(), 1);
        assert_eq!(snap.unmounted_partitions.len(), 1);

        let act = parse_storage_action_json(r#"{"ok":true,"freed_bytes":1048576,"library_root":"/mnt/nvme-data/SteamLibrary","message":"ok"}"#).unwrap();
        assert!(act.ok);
        assert_eq!(act.freed_bytes, 1048576);

        assert_eq!(
            parse_move_event(r#"{"event":"progress","app_id":2183900,"game_name":"SM2","dest_label":"nvme-data","bytes_done":500,"bytes_total":1000,"speed_bps":209715200.0,"percent":50.0,"status":"Copiando..."}"#),
            Some(MoveEvent::Progress {
                app_id: 2183900,
                game_name: "SM2".into(),
                dest_label: "nvme-data".into(),
                bytes_done: 500,
                bytes_total: 1000,
                speed_bps: 209715200.0,
                percent: 50.0,
                status: "Copiando...".into(),
            })
        );
        assert_eq!(
            parse_move_event(r#"{"event":"finished","app_id":2183900,"game_name":"SM2","to":"/mnt/nvme-data/SteamLibrary","bytes":1000}"#),
            Some(MoveEvent::Finished {
                app_id: 2183900,
                game_name: "SM2".into(),
                to: PathBuf::from("/mnt/nvme-data/SteamLibrary"),
                bytes: 1000,
            })
        );
    }

    #[test]
    fn process_status_validator_rejects_nonzero_exit_and_surfaces_stderr() {
        let ok_out = Output {
            status: ExitStatus::from_raw(0),
            stdout: br#"{"ok":true,"app_id":730,"name":"CS2","freed_bytes":42}"#.to_vec(),
            stderr: Vec::new(),
        };
        let res = validate_json_process_output(
            "Desinstalação",
            &ok_out,
            parse_uninstall_json,
            |r| r.ok,
            |r| r.message.as_deref(),
        )
        .unwrap();
        assert!(res.ok);

        // Non-zero exit MUST fail even if stdout falsely claimed ok:true
        let lying_out = Output {
            status: ExitStatus::from_raw(1 << 8),
            stdout: br#"{"ok":true,"app_id":730,"name":"CS2","freed_bytes":42}"#.to_vec(),
            stderr: b"fatal disk io error\n".to_vec(),
        };
        let err = validate_json_process_output(
            "Desinstalação",
            &lying_out,
            parse_uninstall_json,
            |r| r.ok,
            |r| r.message.as_deref(),
        )
        .unwrap_err();
        assert!(err.contains("exit 1"));
        assert!(err.contains("fatal disk io error"));

        // Non-zero exit with structured JSON ok:false preserves user-friendly message
        let fail_json_out = Output {
            status: ExitStatus::from_raw(1 << 8),
            stdout: br#"{"ok":false,"app_id":730,"message":"Jogo bloqueado em uso"}"#.to_vec(),
            stderr: Vec::new(),
        };
        let structured = validate_json_process_output(
            "Desinstalação",
            &fail_json_out,
            parse_uninstall_json,
            |r| r.ok,
            |r| r.message.as_deref(),
        )
        .unwrap();
        assert!(!structured.ok);
        assert_eq!(structured.message.as_deref(), Some("Jogo bloqueado em uso"));

        // Killed by signal with empty stdout surfaces signal + stderr
        let crash_out = Output {
            status: ExitStatus::from_raw(9), // SIGKILL
            stdout: Vec::new(),
            stderr: b"oom killed\n".to_vec(),
        };
        let crash_err = validate_json_process_output(
            "Desinstalação",
            &crash_out,
            parse_uninstall_json,
            |r| r.ok,
            |r| r.message.as_deref(),
        )
        .unwrap_err();
        assert!(crash_err.contains("sinal 9"));
        assert!(crash_err.contains("oom killed"));
    }

    #[test]
    fn paused_event_parser_and_confined_discard_staging_work() {
        assert_eq!(
            parse_install_event(r#"{"event":"paused","app_id":2183900,"library_root":"/mnt/nvme-data/SteamLibrary"}"#),
            Some(InstallEvent::Paused {
                app_id: 2183900,
                library_root: PathBuf::from("/mnt/nvme-data/SteamLibrary"),
            })
        );
        let base = std::env::temp_dir().join(format!("bp-paused-discard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let stage = base.join("steamapps/downloading/777");
        fs::create_dir_all(&stage).unwrap();
        fs::write(stage.join("part.bin"), vec![1u8; 2048]).unwrap();
        let freed = discard_paused_staging(&base, 777).unwrap();
        assert_eq!(freed, 2048);
        assert!(!stage.exists());
        // Symlink inside downloading/ MUST be rejected
        let outside = base.join("keep_me");
        fs::create_dir_all(&outside).unwrap();
        let _ = std::os::unix::fs::symlink(&outside, base.join("steamapps/downloading/888"));
        assert!(discard_paused_staging(&base, 888).is_err());
        assert!(outside.is_dir());
        let _ = fs::remove_dir_all(&base);
    }
}
