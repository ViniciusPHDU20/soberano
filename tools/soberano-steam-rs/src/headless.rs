//! Headless NDJSON backend for Soberano Big Picture (0 GTK, 0 CEF, 0 extra windows).
//!
//! Exposes native Steam CM authentication (QR Code / session status / logout),
//! complete owned + installed multi-drive library discovery, direct CDN depot
//! download/install/update with real-time NDJSON progress streaming, safe
//! confined uninstall, headless SHA-1 integrity verification, and Steam CDN
//! artwork pre-caching.

use crate::cm::{self, CmClient, PollResult, SavedSteamSession};
use crate::depot::{self, DepotDownloadSpec, DownloadProgress};
use crate::library::{self, DetectedPlatform, SoberanoSteamConfig};
use crate::store_api::{self, ArtKind};
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthStatusJson {
    pub logged_in: bool,
    pub account_name: String,
    pub steam_id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveJson {
    pub path: String,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub game_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameJson {
    pub app_id: u32,
    pub name: String,
    pub installed: bool,
    pub install_dir: String,
    pub library_root: String,
    pub size_on_disk: u64,
    pub last_played: u64,
    pub playtime_minutes: u32,
    pub platform: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub header: Option<String>,
    pub logo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryJson {
    pub logged_in: bool,
    pub account_name: String,
    pub steam_id: u64,
    pub online_synced: bool,
    pub sync_note: Option<String>,
    pub drives: Vec<DriveJson>,
    pub games: Vec<GameJson>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedOwnedItem {
    app_id: u32,
    name: String,
    playtime_minutes: u32,
    last_played: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OwnedCacheFile {
    steam_id: u64,
    games: Vec<CachedOwnedItem>,
}

fn emit_json<T: Serialize>(val: &T) {
    if let Ok(line) = serde_json::to_string(val) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn owned_cache_path() -> PathBuf {
    cm::ensure_cache_dir("meta").join("owned_cache.json")
}

fn load_owned_cache(expected_sid: Option<u64>) -> Vec<CachedOwnedItem> {
    let path = owned_cache_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<OwnedCacheFile>(&raw) else {
        return Vec::new();
    };
    if let Some(sid) = expected_sid {
        if parsed.steam_id != 0 && parsed.steam_id != sid {
            return Vec::new();
        }
    }
    parsed.games
}

fn save_owned_cache(steam_id: u64, items: &[CachedOwnedItem]) {
    let path = owned_cache_path();
    let payload = OwnedCacheFile {
        steam_id,
        games: items.to_vec(),
    };
    let Ok(bytes) = serde_json::to_vec(&payload) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if let Ok(mut f) = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
    {
        if f.write_all(&bytes).is_ok() {
            let _ = fs::rename(&tmp, &path);
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn build_runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Falha ao iniciar runtime async: {e}"))
}

/// Encodes a Steam QR login URL into compact binary rows (`'1'`=dark, `'0'`=light)
/// so Soberano Big Picture can render a crisp vector QR matrix directly in Cairo.
pub fn encode_qr_rows(url: &str) -> Result<(usize, Vec<String>), String> {
    let code = QrCode::new(url.as_bytes()).map_err(|e| format!("Falha ao gerar matriz QR: {e}"))?;
    let width = code.width();
    let mut rows = Vec::with_capacity(width);
    for y in 0..width {
        let mut row = String::with_capacity(width);
        for x in 0..width {
            row.push(if code[(x, y)] == Color::Dark { '1' } else { '0' });
        }
        rows.push(row);
    }
    Ok((width, rows))
}

fn drive_label(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.contains("/.local/share/Steam") || s.contains("/.steam/") {
        return "Sistema (Home)".to_string();
    }
    let trimmed = s.trim_end_matches("/SteamLibrary").trim_end_matches('/');
    Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Disco Steam".to_string())
}

fn platform_slug(p: DetectedPlatform) -> String {
    match p {
        DetectedPlatform::LinuxNative => "native".to_string(),
        DetectedPlatform::WindowsProton => "proton".to_string(),
        DetectedPlatform::Unknown => "unknown".to_string(),
    }
}

fn find_cached_art(steam_root: Option<&Path>, app_id: u32) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let art_dir = cm::ensure_cache_dir("art");
    let first_ok = |cands: &[PathBuf]| -> Option<String> {
        for p in cands {
            if p.is_file() && fs::metadata(p).map(|m| m.len() > 256).unwrap_or(false) {
                return Some(p.to_string_lossy().to_string());
            }
        }
        None
    };

    let mut cover_cands = Vec::new();
    let mut hero_cands = Vec::new();
    let mut header_cands = Vec::new();
    let mut logo_cands = Vec::new();

    if let Some(sr) = steam_root {
        let lc = sr.join("appcache/librarycache");
        let sub = lc.join(app_id.to_string());
        cover_cands.push(lc.join(format!("{app_id}_library_600x900.jpg")));
        cover_cands.push(lc.join(format!("{app_id}_library_capsule.jpg")));
        cover_cands.push(sub.join("library_600x900.jpg"));
        cover_cands.push(sub.join("library_capsule.jpg"));
        hero_cands.push(lc.join(format!("{app_id}_library_hero.jpg")));
        hero_cands.push(sub.join("library_hero.jpg"));
        header_cands.push(lc.join(format!("{app_id}_header.jpg")));
        header_cands.push(sub.join("header.jpg"));
        logo_cands.push(lc.join(format!("{app_id}_logo.png")));
        logo_cands.push(sub.join("logo.png"));
        // Also scan hashed subdirectories inside `librarycache/<appid>/`
        if let Ok(rd) = fs::read_dir(&sub) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    cover_cands.push(p.join("library_600x900.jpg"));
                    cover_cands.push(p.join("library_capsule.jpg"));
                    hero_cands.push(p.join("library_hero.jpg"));
                    header_cands.push(p.join("header.jpg"));
                    logo_cands.push(p.join("logo.png"));
                }
            }
        }
    }

    // Fallback to Soberano Steam CDN art cache (`~/.cache/soberano/steam/art/`)
    cover_cands.push(art_dir.join(format!("{app_id}_cover.jpg")));
    hero_cands.push(art_dir.join(format!("{app_id}_hero.jpg")));
    header_cands.push(art_dir.join(format!("{app_id}_header.jpg")));

    let cover = first_ok(&cover_cands);
    let hero = first_ok(&hero_cands);
    let header = first_ok(&header_cands);
    let logo = first_ok(&logo_cands);
    (cover, hero, header, logo)
}

/// `--auth-status-json`
pub fn cmd_auth_status_json() -> i32 {
    let st = match cm::load_saved_session() {
        Some(sess) => AuthStatusJson {
            logged_in: true,
            account_name: sess.account_name,
            steam_id: sess.steam_id,
        },
        None => AuthStatusJson {
            logged_in: false,
            account_name: String::new(),
            steam_id: 0,
        },
    };
    emit_json(&st);
    0
}

/// `--auth-logout-json`
pub fn cmd_auth_logout_json() -> i32 {
    cm::clear_saved_session();
    let _ = fs::remove_file(owned_cache_path());
    emit_json(&serde_json::json!({"ok": true}));
    0
}

/// `--auth-qr-json` — streams QR matrix & auth events as NDJSON on stdout.
pub fn cmd_auth_qr_json() -> i32 {
    let rt = match build_runtime() {
        Ok(r) => r,
        Err(e) => {
            emit_json(&serde_json::json!({"event": "error", "message": e}));
            return 1;
        }
    };
    rt.block_on(async {
        let http = store_api::build_http_client();
        emit_json(&serde_json::json!({
            "event": "status",
            "message": "Conectando aos servidores Steam CM..."
        }));
        let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while ev_rx.recv().await.is_some() {}
        });
        let cm_arc = match CmClient::connect(&http, ev_tx).await {
            Ok(c) => c,
            Err(e) => {
                emit_json(&serde_json::json!({"event": "error", "message": e}));
                return 1;
            }
        };
        let mut pending = match cm_arc.begin_qr_auth().await {
            Ok(p) => p,
            Err(e) => {
                emit_json(&serde_json::json!({"event": "error", "message": e}));
                return 1;
            }
        };
        let initial_url = pending.challenge_url.clone().unwrap_or_default();
        if initial_url.is_empty() {
            emit_json(&serde_json::json!({
                "event": "error",
                "message": "Steam CM não retornou challenge_url para gerar QR Code."
            }));
            return 1;
        }
        match encode_qr_rows(&initial_url) {
            Ok((size, rows)) => emit_json(&serde_json::json!({
                "event": "qr",
                "url": initial_url,
                "size": size,
                "rows": rows,
            })),
            Err(e) => {
                emit_json(&serde_json::json!({"event": "error", "message": e}));
                return 1;
            }
        }
        for _ in 0..45 {
            tokio::time::sleep(Duration::from_secs(pending.interval_secs.max(3))).await;
            match cm_arc.poll_auth(&mut pending).await {
                Ok(PollResult::Authenticated(sess)) => {
                    if let Err(e) = cm::save_session(&sess) {
                        emit_json(&serde_json::json!({"event": "error", "message": e}));
                        return 1;
                    }
                    emit_json(&serde_json::json!({
                        "event": "authenticated",
                        "account_name": sess.account_name,
                        "steam_id": sess.steam_id,
                    }));
                    return 0;
                }
                Ok(PollResult::Waiting {
                    rotated_url,
                    phone_tapped,
                }) => {
                    if let Some(u) = rotated_url {
                        if let Ok((size, rows)) = encode_qr_rows(&u) {
                            emit_json(&serde_json::json!({
                                "event": "qr",
                                "url": u,
                                "size": size,
                                "rows": rows,
                            }));
                        }
                    }
                    if phone_tapped {
                        emit_json(&serde_json::json!({
                            "event": "tapped",
                            "message": "Celular detectado — confirme o login no app Steam Mobile!"
                        }));
                    }
                }
                Err(e) => {
                    emit_json(&serde_json::json!({"event": "error", "message": e}));
                    return 1;
                }
            }
        }
        emit_json(&serde_json::json!({
            "event": "error",
            "message": "QR Code expirou. Gere um novo código para entrar."
        }));
        1
    })
}

async fn connect_and_logon(
    http: &reqwest::Client,
    sess: &SavedSteamSession,
) -> Result<Arc<CmClient>, String> {
    let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while ev_rx.recv().await.is_some() {}
    });
    let cm_arc = CmClient::connect(http, ev_tx.clone()).await?;
    cm_arc.logon(sess, &ev_tx).await?;
    Ok(cm_arc)
}

/// `--library-json [--online]` — returns unified drives + installed & owned Steam games.
pub fn cmd_library_json(online: bool) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let sess = cm::load_saved_session();

    let mut online_synced = false;
    let mut sync_note: Option<String> = None;
    let mut remote_items: Vec<CachedOwnedItem> = load_owned_cache(sess.as_ref().map(|s| s.steam_id));

    if online {
        if let Some(ref saved) = sess {
            match build_runtime() {
                Ok(rt) => {
                    let http = store_api::build_http_client();
                    let fetched: Result<Vec<CachedOwnedItem>, String> = rt.block_on(async {
                        let cm_arc = connect_and_logon(&http, saved).await?;
                        let (owned_res, family_res) = tokio::join!(
                            cm_arc.fetch_owned_games(),
                            cm_arc.fetch_family_shared_games(),
                        );
                        let mut out = Vec::new();
                        let mut seen = HashSet::new();
                        if let Ok(owned) = owned_res {
                            for g in owned {
                                if let Some(id) = g.appid {
                                    let id = id as u32;
                                    if seen.insert(id) {
                                        out.push(CachedOwnedItem {
                                            app_id: id,
                                            name: g.name.unwrap_or_default(),
                                            playtime_minutes: g.playtime_forever.unwrap_or(0).max(0) as u32,
                                            last_played: g.rtime_last_played.unwrap_or(0),
                                        });
                                    }
                                }
                            }
                        }
                        if let Ok(fam) = family_res {
                            for (id, name, pt, lp) in fam {
                                if seen.insert(id) {
                                    out.push(CachedOwnedItem {
                                        app_id: id,
                                        name,
                                        playtime_minutes: pt,
                                        last_played: lp,
                                    });
                                }
                            }
                        }
                        Ok(out)
                    });
                    match fetched {
                        Ok(list) if !list.is_empty() => {
                            save_owned_cache(saved.steam_id, &list);
                            remote_items = list;
                            online_synced = true;
                        }
                        Ok(_) => {
                            online_synced = true;
                        }
                        Err(e) => {
                            sync_note = Some(format!("Sync online indisponível: {e}"));
                        }
                    }
                }
                Err(e) => {
                    sync_note = Some(e);
                }
            }
        }
    }

    let mut by_id: HashMap<u32, GameJson> = HashMap::new();
    let steam_root = env.steam_root.as_deref();

    for g in &env.games {
        if g.is_runtime_tool || library::is_tool_or_runtime_app(g.app_id, &g.name, "game") {
            continue;
        }
        let (cover, hero, header, logo) = find_cached_art(steam_root, g.app_id);
        by_id.insert(
            g.app_id,
            GameJson {
                app_id: g.app_id,
                name: g.name.clone(),
                installed: g.installed,
                install_dir: g
                    .install_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                library_root: g
                    .library_root
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                size_on_disk: g.size_on_disk,
                last_played: g.last_played as u64,
                playtime_minutes: g.playtime_minutes,
                platform: platform_slug(g.platform),
                cover,
                hero,
                header,
                logo,
            },
        );
    }

    // Merge remote/cached owned Steam games (updating playtime & adding cloud/uninstalled games)
    for item in remote_items {
        if library::is_tool_or_runtime_app(item.app_id, &item.name, "game") {
            continue;
        }
        if let Some(existing) = by_id.get_mut(&item.app_id) {
            if !item.name.is_empty() && existing.name.starts_with("App ") {
                existing.name = item.name;
            }
            existing.playtime_minutes = existing.playtime_minutes.max(item.playtime_minutes);
            existing.last_played = existing.last_played.max(item.last_played as u64);
        } else {
            let meta = env.app_catalog.get(&item.app_id);
            let app_type = meta.map(|m| m.app_type.as_str()).unwrap_or("game");
            if !app_type.is_empty() && !app_type.eq_ignore_ascii_case("game") {
                continue;
            }
            let display_name = if !item.name.is_empty() {
                item.name
            } else if let Some(m) = meta.filter(|m| !m.name.is_empty()) {
                m.name.clone()
            } else {
                format!("App {}", item.app_id)
            };
            let plat = meta
                .map(|m| platform_slug(library::platform_from_oslist(&m.oslist)))
                .unwrap_or_else(|| "proton".to_string());
            let (cover, hero, header, logo) = find_cached_art(steam_root, item.app_id);
            by_id.insert(
                item.app_id,
                GameJson {
                    app_id: item.app_id,
                    name: display_name,
                    installed: false,
                    install_dir: String::new(),
                    library_root: String::new(),
                    size_on_disk: 0,
                    last_played: item.last_played as u64,
                    playtime_minutes: item.playtime_minutes,
                    platform: plat,
                    cover,
                    hero,
                    header,
                    logo,
                },
            );
        }
    }

    let mut games: Vec<GameJson> = by_id.into_values().collect();
    games.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| b.playtime_minutes.cmp(&a.playtime_minutes))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let drives: Vec<DriveJson> = env
        .libraries
        .iter()
        .map(|d| DriveJson {
            path: d.root.to_string_lossy().to_string(),
            label: drive_label(&d.root),
            total_bytes: d.total_bytes,
            free_bytes: d.free_bytes,
            game_count: d.game_count,
        })
        .collect();

    let out = LibraryJson {
        logged_in: sess.is_some(),
        account_name: sess.as_ref().map(|s| s.account_name.clone()).unwrap_or_default(),
        steam_id: sess.as_ref().map(|s| s.steam_id).unwrap_or(0),
        online_synced,
        sync_note,
        drives,
        games,
    };
    emit_json(&out);
    0
}

/// `--install <appid> [--drive <path>] --progress-json [--cancel-on-stdin]`
/// Installs or updates a Steam game directly from Steam CDN without launching official Steam.
pub fn cmd_install_json(
    app_id: u32,
    drive_override: Option<PathBuf>,
    cancel_on_stdin: bool,
) -> i32 {
    let Some(sess) = cm::load_saved_session() else {
        emit_json(&serde_json::json!({
            "event": "error",
            "code": "auth_required",
            "app_id": app_id,
            "message": "Faça login na conta Steam (QR Code) para baixar e instalar jogos sem abrir o launcher."
        }));
        return 3;
    };

    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);

    let target_lib: PathBuf = if let Some(drv) = drive_override {
        drv
    } else if let Some(existing) = env
        .games
        .iter()
        .find(|g| g.app_id == app_id && g.installed)
        .and_then(|g| g.library_root.clone())
    {
        existing
    } else if let Some(best) = env.libraries.iter().max_by_key(|d| d.free_bytes) {
        best.root.clone()
    } else if let Some(sr) = env.steam_root.clone() {
        sr
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join(".local/share/Steam")
    };

    let rt = match build_runtime() {
        Ok(r) => r,
        Err(e) => {
            emit_json(&serde_json::json!({"event": "error", "app_id": app_id, "message": e}));
            return 1;
        }
    };

    let cancel = Arc::new(AtomicBool::new(false));
    let pause_keep_staging = Arc::new(AtomicBool::new(false));
    if cancel_on_stdin {
        let cancel_sig = Arc::clone(&cancel);
        let pause_sig = Arc::clone(&pause_keep_staging);
        // Listen for parent commands on dedicated stdin pipe:
        // - "pause"  -> stop workers gracefully AND preserve steamapps/downloading/<appid> for SHA-1 resume
        // - "cancel" / EOF -> stop workers AND wipe staging dir completely
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = [0u8; 32];
            let mut stdin = io::stdin();
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        cancel_sig.store(true, Ordering::Relaxed);
                        break;
                    }
                    Ok(n) => {
                        let cmd = String::from_utf8_lossy(&buf[..n]);
                        if cmd.contains("pause") {
                            pause_sig.store(true, Ordering::Relaxed);
                            cancel_sig.store(true, Ordering::Relaxed);
                            break;
                        }
                        if cmd.contains("cancel") {
                            cancel_sig.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
            }
        });
    }

    rt.block_on(async move {
        let http = store_api::build_http_client();
        emit_json(&serde_json::json!({
            "event": "progress",
            "app_id": app_id,
            "game_name": format!("App {app_id}"),
            "bytes_done": 0,
            "bytes_total": 0,
            "speed_bps": 0.0,
            "percent": 0.0,
            "status": "Conectando ao Steam CM e consultando PICS/CDN..."
        }));

        let res: Result<(String, String), String> = async {
            let cm_arc = connect_and_logon(&http, &sess).await?;
            emit_json(&serde_json::json!({
                "event": "progress",
                "app_id": app_id,
                "game_name": format!("App {app_id}"),
                "bytes_done": 0,
                "bytes_total": 0,
                "speed_bps": 0.0,
                "percent": 0.0,
                "status": "Sessão autenticada — consultando metadados PICS e servidores CDN..."
            }));
            let meta = cm_arc.fetch_pics_app_meta(app_id).await?;
            let depots = if !meta.linux_depots.is_empty() {
                meta.linux_depots
            } else {
                meta.windows_depots
            };
            if depots.is_empty() {
                return Err("Nenhum depot público disponível via PICS para este AppID.".to_string());
            }
            let hosts = cm_arc.fetch_cdn_hosts().await?;
            let mut specs = Vec::new();
            let mut last_key_err: Option<String> = None;
            for (did, gid) in depots {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Download cancelado pelo usuário".to_string());
                }
                emit_json(&serde_json::json!({
                    "event": "progress",
                    "app_id": app_id,
                    "game_name": &meta.name,
                    "bytes_done": 0,
                    "bytes_total": 0,
                    "speed_bps": 0.0,
                    "percent": 0.0,
                    "status": format!("Obtendo chave AES-256 do depot {did}...")
                }));
                let key = match cm_arc.fetch_depot_key(app_id, did).await {
                    Ok(k) => k,
                    Err(e) => {
                        last_key_err = Some(e);
                        continue;
                    }
                };
                let code = cm_arc.fetch_manifest_code(app_id, did, gid).await.unwrap_or(0);
                specs.push(DepotDownloadSpec {
                    depot_id: did,
                    manifest_id: gid,
                    manifest_request_code: code,
                    depot_key: key,
                });
            }
            if specs.is_empty() {
                return Err(last_key_err.unwrap_or_else(|| {
                    "Nenhuma chave de depot autorizada para esta conta (jogo não licenciado?).".to_string()
                }));
            }
            depot::download_and_install_depots_ex(
                &http,
                &hosts,
                app_id,
                &meta.name,
                &meta.install_dir,
                meta.build_id,
                cm_arc.steam_id(),
                &target_lib,
                &specs,
                Arc::clone(&cancel),
                Arc::clone(&pause_keep_staging),
                move |p: DownloadProgress| {
                    let pct = if p.bytes_total > 0 {
                        ((p.bytes_done as f64 / p.bytes_total as f64) * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    };
                    emit_json(&serde_json::json!({
                        "event": "progress",
                        "app_id": p.app_id,
                        "game_name": p.game_name,
                        "bytes_done": p.bytes_done,
                        "bytes_total": p.bytes_total,
                        "speed_bps": p.speed_bps,
                        "percent": pct,
                        "status": p.status,
                    }));
                },
            )
            .await?;
            Ok((meta.name, target_lib.to_string_lossy().to_string()))
        }
        .await;

        match res {
            Ok((name, lib_str)) => {
                emit_json(&serde_json::json!({
                    "event": "finished",
                    "app_id": app_id,
                    "game_name": name,
                    "library_root": lib_str,
                }));
                0
            }
            Err(_) if pause_keep_staging.load(Ordering::Relaxed) => {
                emit_json(&serde_json::json!({
                    "event": "paused",
                    "app_id": app_id,
                    "library_root": target_lib.to_string_lossy(),
                }));
                0
            }
            Err(e) => {
                emit_json(&serde_json::json!({
                    "event": "error",
                    "app_id": app_id,
                    "message": e,
                }));
                1
            }
        }
    })
}

/// Validates that `install_dir` is strictly a direct child inside `<library_root>/steamapps/common`
/// and never a symlink, root, or `common` itself before uninstalling.
pub fn validate_uninstall_dir(library_root: &Path, install_dir: &Path) -> Result<PathBuf, String> {
    let common_raw = library_root.join("steamapps").join("common");
    let common_canon = fs::canonicalize(&common_raw)
        .map_err(|e| format!("Pasta steamapps/common inacessível: {e}"))?;
    let meta = fs::symlink_metadata(install_dir)
        .map_err(|e| format!("Pasta do jogo inacessível: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Recusando desinstalar: alvo é symlink ou não é diretório real.".into());
    }
    let dir_canon = fs::canonicalize(install_dir)
        .map_err(|e| format!("Falha ao canonicalizar pasta do jogo: {e}"))?;
    if dir_canon == common_canon || dir_canon.parent() != Some(common_canon.as_path()) {
        return Err(format!(
            "Recusando desinstalar: '{}' não é subdiretório direto de '{}'.",
            dir_canon.display(),
            common_canon.display()
        ));
    }
    Ok(dir_canon)
}

/// `--uninstall <appid> --json`
pub fn cmd_uninstall_json(app_id: u32) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(g) = env.games.iter().find(|g| g.app_id == app_id && g.installed) else {
        emit_json(&serde_json::json!({
            "ok": false,
            "app_id": app_id,
            "message": format!("AppID {app_id} não está instalado localmente.")
        }));
        return 1;
    };
    let (Some(lib_root), Some(install_dir)) = (g.library_root.as_deref(), g.install_dir.as_deref())
    else {
        emit_json(&serde_json::json!({
            "ok": false,
            "app_id": app_id,
            "message": "Metadados de instalação ausentes."
        }));
        return 1;
    };
    let safe_dir = match validate_uninstall_dir(lib_root, install_dir) {
        Ok(d) => d,
        Err(e) => {
            emit_json(&serde_json::json!({"ok": false, "app_id": app_id, "message": e}));
            return 1;
        }
    };
    if let Err(e) = fs::remove_dir_all(&safe_dir) {
        emit_json(&serde_json::json!({
            "ok": false,
            "app_id": app_id,
            "message": format!("Falha ao remover pasta do jogo: {e}")
        }));
        return 1;
    }
    let acf = lib_root
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    if let Ok(m) = fs::symlink_metadata(&acf) {
        if !m.file_type().is_symlink() && m.is_file() {
            let _ = fs::remove_file(&acf);
        }
    }
    emit_json(&serde_json::json!({
        "ok": true,
        "app_id": app_id,
        "name": g.name,
        "freed_bytes": g.size_on_disk,
    }));
    0
}

/// `--verify-json <appid>` — headless SHA-1 verification (no external terminal window needed).
pub fn cmd_verify_json(app_id: u32) -> i32 {
    let cfg = SoberanoSteamConfig::load();
    let env = library::scan_local_environment(&cfg);
    let Some(g) = env.games.iter().find(|g| g.app_id == app_id && g.installed) else {
        emit_json(&serde_json::json!({
            "ok": false,
            "app_id": app_id,
            "message": format!("AppID {app_id} não está instalado localmente.")
        }));
        return 1;
    };
    let (Some(lr), Some(id)) = (g.library_root.as_deref(), g.install_dir.as_deref()) else {
        emit_json(&serde_json::json!({
            "ok": false,
            "app_id": app_id,
            "message": "Metadados de instalação ausentes."
        }));
        return 1;
    };
    match depot::verify_installed_game(lr, id, &g.installed_depots) {
        Ok(rep) => {
            let clean = rep.missing_files.is_empty() && rep.corrupt_files.is_empty();
            emit_json(&serde_json::json!({
                "ok": clean,
                "app_id": app_id,
                "name": g.name,
                "checked_files": rep.checked_files,
                "ok_files": rep.ok_files,
                "missing": rep.missing_files.len(),
                "corrupt": rep.corrupt_files.len(),
            }));
            if clean { 0 } else { 2 }
        }
        Err(e) => {
            emit_json(&serde_json::json!({
                "ok": false,
                "app_id": app_id,
                "name": g.name,
                "message": e,
            }));
            1
        }
    }
}

/// `--fetch-art-json <id1> <id2> ...` — concurrently caches Steam CDN Cover & Hero images
/// into `~/.cache/soberano/steam/art/` and emits each resolved item as NDJSON.
pub fn cmd_fetch_art_json(app_ids: &[u32]) -> i32 {
    if app_ids.is_empty() {
        return 0;
    }
    let rt = match build_runtime() {
        Ok(r) => r,
        Err(e) => {
            emit_json(&serde_json::json!({"event": "error", "message": e}));
            return 1;
        }
    };
    rt.block_on(async {
        let http = store_api::build_http_client();
        let sem = Arc::new(tokio::sync::Semaphore::new(6));
        let mut set = tokio::task::JoinSet::new();
        for &aid in app_ids.iter().take(48) {
            let http_c = http.clone();
            let sem_c = Arc::clone(&sem);
            set.spawn(async move {
                let _p = sem_c.acquire_owned().await.ok()?;
                let (cover, hero) = tokio::join!(
                    store_api::fetch_or_cached_art(&http_c, aid, ArtKind::Cover),
                    store_api::fetch_or_cached_art(&http_c, aid, ArtKind::Hero),
                );
                Some((aid, cover, hero))
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok(Some((aid, cover, hero))) = res {
                if cover.is_some() || hero.is_some() {
                    emit_json(&serde_json::json!({
                        "event": "art",
                        "app_id": aid,
                        "cover": cover.map(|p| p.to_string_lossy().to_string()),
                        "hero": hero.map(|p| p.to_string_lossy().to_string()),
                    }));
                }
            }
        }
        0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_encoder_builds_square_binary_matrix() {
        let (size, rows) = encode_qr_rows("https://s.team/q/1/1234567890").unwrap();
        assert!(size >= 21);
        assert_eq!(rows.len(), size);
        for r in &rows {
            assert_eq!(r.len(), size);
            assert!(r.bytes().all(|b| b == b'0' || b == b'1'));
        }
    }

    #[test]
    fn uninstall_validation_blocks_symlinks_and_parent_escape() {
        let base = std::env::temp_dir().join(format!(
            "soberano-steam-uninst-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let common = base.join("steamapps/common");
        let game = common.join("SpaceMarine2");
        let outside = base.join("outside");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&outside).unwrap();

        assert!(validate_uninstall_dir(&base, &game).is_ok());
        assert!(validate_uninstall_dir(&base, &common).is_err());
        assert!(validate_uninstall_dir(&base, &outside).is_err());

        let sym = common.join("SymlinkGame");
        std::os::unix::fs::symlink(&outside, &sym).unwrap();
        assert!(validate_uninstall_dir(&base, &sym).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
