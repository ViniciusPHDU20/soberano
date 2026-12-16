use crate::actions::{
    atomic_write_string, canonical_or_self, detect_primary_monitor_resolution, dirs_or_home_cache,
    find_workshop_dirs,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const WALLPAPER_ENGINE_APP_ID: &str = "431960";
pub const MAX_WORKSHOP_THUMB_CACHE_FILES: usize = 150;
pub const MAX_QUERY_DISK_CACHE_ENTRIES: usize = 4;
pub const QUERY_DISK_CACHE_TTL_SECS: u64 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopSourceMode {
    Explore,
    MySubscribed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopSort {
    Trend,
    TopRated,
    MostRecent,
}

impl WorkshopSort {
    pub fn as_query_param(self) -> &'static str {
        match self {
            WorkshopSort::Trend => "trend",
            WorkshopSort::TopRated => "toprated",
            WorkshopSort::MostRecent => "mostrecent",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopTagFilter {
    All,
    Scene,
    Video,
    Web,
}

impl WorkshopTagFilter {
    pub fn as_tag_param(self) -> Option<&'static str> {
        match self {
            WorkshopTagFilter::All => None,
            WorkshopTagFilter::Scene => Some("Scene"),
            WorkshopTagFilter::Video => Some("Video"),
            WorkshopTagFilter::Web => Some("Web"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopMaturity {
    Safe,
    All,
    Questionable,
    Mature,
}

impl WorkshopMaturity {
    pub fn short_label(self) -> &'static str {
        match self {
            WorkshopMaturity::Safe => "🛡 SFW",
            WorkshopMaturity::All => "🌐 Tudo",
            WorkshopMaturity::Questionable => "⚠ Sugest.",
            WorkshopMaturity::Mature => "🔞 18+",
        }
    }

    pub fn allows_mature(self) -> bool {
        !matches!(self, WorkshopMaturity::Safe)
    }

    pub fn next_cycle(self) -> Self {
        match self {
            WorkshopMaturity::Safe => WorkshopMaturity::All,
            WorkshopMaturity::All => WorkshopMaturity::Mature,
            WorkshopMaturity::Mature => WorkshopMaturity::Questionable,
            WorkshopMaturity::Questionable => WorkshopMaturity::Safe,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopPeriod {
    Default,
    Today,
    Week,
    Month,
    Year,
    AllTime,
}

impl WorkshopPeriod {
    pub fn as_days_param(self) -> Option<&'static str> {
        match self {
            WorkshopPeriod::Default => None,
            WorkshopPeriod::Today => Some("1"),
            WorkshopPeriod::Week => Some("7"),
            WorkshopPeriod::Month => Some("30"),
            WorkshopPeriod::Year => Some("365"),
            WorkshopPeriod::AllTime => Some("-1"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopResolution {
    Any,
    PrimaryMonitor,
    Fhd1080,
    Qhd1440,
    Uhd4K,
    Ultrawide3440,
    Portrait1080,
}

pub fn map_monitor_size_to_steam_tag(w: u32, h: u32) -> Option<&'static str> {
    match (w, h) {
        (1280, 720) => Some("1280 x 720"),
        (1366, 768) => Some("1366 x 768"),
        (1920, 1080) => Some("1920 x 1080"),
        (2560, 1440) => Some("2560 x 1440"),
        (3840, 2160) => Some("3840 x 2160"),
        (2560, 1080) => Some("Ultrawide 2560 x 1080"),
        (3440, 1440) => Some("Ultrawide 3440 x 1440"),
        (3840, 1080) => Some("Dual 3840 x 1080"),
        (5120, 1440) => Some("Dual 5120 x 1440"),
        (1080, 1920) => Some("Portrait 1080 x 1920"),
        (1440, 2560) => Some("Portrait 1440 x 2560"),
        (2160, 3840) => Some("Portrait 2160 x 3840"),
        _ => None,
    }
}

impl WorkshopResolution {
    pub fn as_tag_param(self, monitor_res: Option<(u32, u32)>) -> Option<&'static str> {
        match self {
            WorkshopResolution::Any => None,
            WorkshopResolution::PrimaryMonitor => {
                monitor_res.and_then(|(w, h)| map_monitor_size_to_steam_tag(w, h))
            }
            WorkshopResolution::Fhd1080 => Some("1920 x 1080"),
            WorkshopResolution::Qhd1440 => Some("2560 x 1440"),
            WorkshopResolution::Uhd4K => Some("3840 x 2160"),
            WorkshopResolution::Ultrawide3440 => Some("Ultrawide 3440 x 1440"),
            WorkshopResolution::Portrait1080 => Some("Portrait 1080 x 1920"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkshopGenre {
    Any,
    Anime,
    Cyberpunk,
    Abstract,
    SciFi,
    Nature,
    PixelArt,
    AudioResponsive,
    Interactive,
    Relaxing,
    Retro,
    Space,
}

impl WorkshopGenre {
    pub fn as_tag_param(self) -> Option<&'static str> {
        match self {
            WorkshopGenre::Any => None,
            WorkshopGenre::Anime => Some("Anime"),
            WorkshopGenre::Cyberpunk => Some("Cyberpunk"),
            WorkshopGenre::Abstract => Some("Abstract"),
            WorkshopGenre::SciFi => Some("Sci-Fi"),
            WorkshopGenre::Nature => Some("Nature"),
            WorkshopGenre::PixelArt => Some("Pixel art"),
            WorkshopGenre::AudioResponsive => Some("Audio responsive"),
            WorkshopGenre::Interactive => Some("Interactive"),
            WorkshopGenre::Relaxing => Some("Relaxing"),
            WorkshopGenre::Retro => Some("Retro"),
            WorkshopGenre::Space => Some("Space"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkshopBrowseQuery {
    pub source: WorkshopSourceMode,
    pub search: String,
    pub sort: WorkshopSort,
    pub tag: WorkshopTagFilter,
    pub maturity: WorkshopMaturity,
    pub period: WorkshopPeriod,
    pub resolution: WorkshopResolution,
    pub genre: WorkshopGenre,
    pub exclude_apps: bool,
    pub page: u32,
}

impl Default for WorkshopBrowseQuery {
    fn default() -> Self {
        Self {
            source: WorkshopSourceMode::Explore,
            search: String::new(),
            sort: WorkshopSort::Trend,
            tag: WorkshopTagFilter::All,
            maturity: WorkshopMaturity::Safe,
            period: WorkshopPeriod::Default,
            resolution: WorkshopResolution::Any,
            genre: WorkshopGenre::Any,
            exclude_apps: true,
            page: 1,
        }
    }
}

impl WorkshopBrowseQuery {
    pub fn active_advanced_count(&self) -> usize {
        let mut n = 0usize;
        if self.period != WorkshopPeriod::Default {
            n += 1;
        }
        if self.resolution != WorkshopResolution::Any {
            n += 1;
        }
        if self.genre != WorkshopGenre::Any {
            n += 1;
        }
        if !self.exclude_apps {
            n += 1;
        }
        n
    }

    pub fn build_browse_url(&self, monitor_res: Option<(u32, u32)>) -> String {
        let page = self.page.max(1);
        let sort_param = self.sort.as_query_param();
        let mut url = format!(
            "https://steamcommunity.com/workshop/browse/?appid={WALLPAPER_ENGINE_APP_ID}&browsesort={sort_param}&actualsort={sort_param}&section=readytouseitems&p={page}"
        );
        if self.sort != WorkshopSort::MostRecent {
            if let Some(days) = self.period.as_days_param() {
                url.push_str("&days=");
                url.push_str(days);
            }
        }
        if !self.search.trim().is_empty() {
            url.push_str("&searchtext=");
            url.push_str(&url_encode(self.search.trim()));
        }
        if let Some(tag) = self.tag.as_tag_param() {
            url.push_str("&requiredtags%5B%5D=");
            url.push_str(&url_encode(tag));
        }
        match self.maturity {
            WorkshopMaturity::Safe => {
                url.push_str("&excludedtags%5B%5D=Mature&excludedtags%5B%5D=Questionable");
            }
            WorkshopMaturity::Questionable => {
                url.push_str("&requiredtags%5B%5D=Questionable");
            }
            WorkshopMaturity::Mature => {
                url.push_str("&requiredtags%5B%5D=Mature");
            }
            WorkshopMaturity::All => {}
        }
        if let Some(res_tag) = self.resolution.as_tag_param(monitor_res) {
            url.push_str("&requiredtags%5B%5D=");
            url.push_str(&url_encode(res_tag));
        }
        if let Some(genre_tag) = self.genre.as_tag_param() {
            url.push_str("&requiredtags%5B%5D=");
            url.push_str(&url_encode(genre_tag));
        }
        if self.exclude_apps {
            url.push_str("&excludedtags%5B%5D=Application");
        }
        url
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkshopOnlineItem {
    pub published_file_id: String,
    pub title: String,
    pub preview_url: String,
    pub file_size_bytes: u64,
    pub subscriptions: u64,
    pub favorited: u64,
    pub tags: Vec<String>,
    pub kind_badge: String,
    #[serde(skip)]
    pub local_dir: Option<PathBuf>,
    #[serde(skip)]
    pub subscribed_in_acf: bool,
    #[serde(skip)]
    pub thumb_cache_path: PathBuf,
}

impl WorkshopOnlineItem {
    pub fn has_tag(&self, target: &str) -> bool {
        self.tags.iter().any(|t| t.eq_ignore_ascii_case(target))
    }

    pub fn is_mature(&self) -> bool {
        self.has_tag("Mature")
    }

    pub fn is_questionable(&self) -> bool {
        self.has_tag("Questionable")
    }

    pub fn is_application(&self) -> bool {
        self.has_tag("Application") || self.kind_badge == "App"
    }

    pub fn short_resolution_label(&self) -> Option<&'static str> {
        for tag in &self.tags {
            match tag.as_str() {
                "3840 x 2160" => return Some("4K"),
                "2560 x 1440" => return Some("1440p"),
                "1920 x 1080" => return Some("1080p"),
                "Ultrawide 3440 x 1440" | "Ultrawide 2560 x 1080" => return Some("Ultrawide"),
                "Dual 3840 x 1080" | "Dual 5120 x 1440" | "Dual 7680 x 2160" => return Some("Dual"),
                "Portrait 1080 x 1920" | "Portrait 1440 x 2560" | "Portrait 2160 x 3840" => {
                    return Some("Retrato")
                }
                _ => {}
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
pub struct SteamQrSession {
    pub client_id: String,
    pub challenge_url: String,
    pub request_id: String,
    pub interval_secs: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SteamAuthSession {
    pub steam_id: String,
    pub account_name: String,
    pub refresh_token: String,
}

#[derive(Clone, Debug)]
pub enum SteamQrPollOutcome {
    Waiting {
        rotated_qr: Option<(String, String)>,
        phone_tapped: bool,
    },
    Authenticated(SteamAuthSession),
    Expired,
}

fn is_allowed_steam_https_url(url: &str) -> bool {
    const ALLOWED: [&str; 6] = [
        "https://api.steampowered.com/",
        "https://login.steampowered.com/",
        "https://steamcommunity.com/",
        "https://store.steampowered.com/",
        "https://images.steamusercontent.com/",
        "https://steamuserimages-a.akamaihd.net/",
    ];
    ALLOWED.iter().any(|prefix| url.starts_with(prefix))
}

fn steam_config_dir() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".config")
        });
    base.join("soberano").join("steam")
}

fn ensure_private_steam_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Falha ao criar {}: {e}", dir.display()))?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    Ok(())
}

fn write_private_file(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_private_steam_dir(parent)?;
    }
    atomic_write_string(path, body);
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    Ok(())
}

pub fn session_json_path() -> PathBuf {
    steam_config_dir().join("session.json")
}

pub fn cookies_txt_path() -> PathBuf {
    steam_config_dir().join("cookies.txt")
}

pub fn thumb_cache_dir() -> PathBuf {
    dirs_or_home_cache().join("workshop_thumbs_hq")
}

pub fn thumb_path_for_id(id: &str) -> PathBuf {
    let clean: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    thumb_cache_dir().join(format!("{clean}.jpg"))
}

pub fn load_saved_steam_session() -> Option<SteamAuthSession> {
    let raw = fs::read_to_string(session_json_path()).ok()?;
    let sess: SteamAuthSession = serde_json::from_str(&raw).ok()?;
    if sess.steam_id.is_empty() || sess.refresh_token.is_empty() {
        return None;
    }
    Some(sess)
}

pub fn clear_saved_steam_session() {
    let _ = fs::remove_file(session_json_path());
    let _ = fs::remove_file(cookies_txt_path());
}

fn save_steam_session(sess: &SteamAuthSession) -> Result<(), String> {
    let json = serde_json::to_string_pretty(sess)
        .map_err(|e| format!("Falha ao serializar sessão Steam: {e}"))?;
    write_private_file(&session_json_path(), &json)
}

/// Percent-encodes form keys/values cleanly per RFC 3986 for `application/x-www-form-urlencoded`.
pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{:02X}", b));
            }
        }
    }
    out
}

fn encode_form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

#[derive(Clone, Copy)]
enum CookieMode<'a> {
    None,
    ReadOnly(&'a Path),
    ReadWrite(&'a Path),
}

struct TempCookieJarGuard(PathBuf);

impl Drop for TempCookieJarGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn build_ephemeral_browse_jar(include_mature: bool, include_saved_account: bool) -> Option<TempCookieJarGuard> {
    if !include_mature && !include_saved_account {
        return None;
    }
    let dir = steam_config_dir();
    ensure_private_steam_dir(&dir).ok()?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    let tmp_path = dir.join(format!(".browse_{}_{}.txt", std::process::id(), nanos));

    let mut content = String::from("# Netscape HTTP Cookie File\n");
    if include_saved_account {
        let saved = cookies_txt_path();
        if let Ok(raw) = fs::read_to_string(&saved) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with("# ") {
                    continue;
                }
                if trimmed.contains("\twants_mature_content\t")
                    || trimmed.contains("\tbirthtime\t")
                    || trimmed.contains("\tlastagecheckage\t")
                {
                    continue;
                }
                content.push_str(trimmed);
                content.push('\n');
            }
        }
    }
    if include_mature {
        content.push_str(
            ".steamcommunity.com\tTRUE\t/\tTRUE\t1999999999\twants_mature_content\t1\n",
        );
        content.push_str(
            ".steamcommunity.com\tTRUE\t/\tTRUE\t1999999999\tbirthtime\t946684801\n",
        );
        content.push_str(
            ".steamcommunity.com\tTRUE\t/\tTRUE\t1999999999\tlastagecheckage\t1-0-2000\n",
        );
    }

    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp_path)
        .ok()?;
    f.write_all(content.as_bytes()).ok()?;
    Some(TempCookieJarGuard(tmp_path))
}

/// Runs curl with form payload streamed over stdin (`--data-binary @-`) so tokens
/// never appear in `/proc/<pid>/cmdline`.
fn curl_request_with_cookies(
    method: &str,
    url: &str,
    form_body: Option<&str>,
    referer: Option<&str>,
    cookie_mode: CookieMode<'_>,
    timeout_secs: u64,
) -> Result<String, String> {
    if !is_allowed_steam_https_url(url) {
        return Err(format!("URL externa não autorizada: {url}"));
    }

    let mut cmd = Command::new("curl");
    cmd.args([
        "-sSL",
        "--http2",
        "--compressed",
        "--fail-with-body",
        "--max-time",
        &timeout_secs.to_string(),
        "-A",
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36",
        "-X",
        method,
    ]);
    if let Some(ref_url) = referer {
        cmd.args(["-H", &format!("Referer: {ref_url}")]);
    }
    let rw_jar = match cookie_mode {
        CookieMode::None => None,
        CookieMode::ReadOnly(jar) => {
            if jar.is_file() {
                let jar_s = jar.to_string_lossy();
                cmd.args(["-b", jar_s.as_ref()]);
            }
            None
        }
        CookieMode::ReadWrite(jar) => {
            if let Some(parent) = jar.parent() {
                let _ = ensure_private_steam_dir(parent);
            }
            let jar_s = jar.to_string_lossy();
            cmd.args(["-b", jar_s.as_ref(), "-c", jar_s.as_ref()]);
            Some(jar)
        }
    };
    if form_body.is_some() {
        cmd.args([
            "-H",
            "Content-Type: application/x-www-form-urlencoded; charset=UTF-8",
            "--data-binary",
            "@-",
        ]);
    }
    cmd.arg(url);
    cmd.stdin(if form_body.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao executar curl: {e}"))?;

    if let Some(body) = form_body {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(body.as_bytes());
        }
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("Falha aguardando resposta HTTP: {e}"))?;
    if let Some(jar) = rw_jar {
        if jar.is_file() {
            let _ = fs::set_permissions(jar, fs::Permissions::from_mode(0o600));
        }
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        let err_tail = String::from_utf8_lossy(&out.stderr);
        let detail = if !err_tail.trim().is_empty() {
            err_tail.trim().to_string()
        } else {
            text.chars().take(180).collect()
        };
        return Err(format!("Requisição Steam falhou: {detail}"));
    }
    Ok(text)
}

fn curl_request(
    method: &str,
    url: &str,
    form_body: Option<&str>,
    referer: Option<&str>,
    cookie_jar: Option<&Path>,
    timeout_secs: u64,
) -> Result<String, String> {
    let mode = match cookie_jar {
        Some(jar) => CookieMode::ReadWrite(jar),
        None => CookieMode::None,
    };
    curl_request_with_cookies(method, url, form_body, referer, mode, timeout_secs)
}

/// Extracts a standalone Workshop ID from numeric input or Steam Workshop URLs.
pub fn extract_workshop_id_from_input(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() >= 5 && trimmed.len() <= 20 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Some(trimmed.to_string());
    }
    if let Some(pos) = trimmed.find("id=") {
        let rest = &trimmed[pos + 3..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 5 && digits.len() <= 20 {
            return Some(digits);
        }
    }
    None
}

/// Extracts unique item IDs strictly from rendered `<a href="...filedetails/?id=...">` links
/// in Steam's Workshop browse page, skipping author description cross-links in JSON blobs.
pub fn extract_browse_ids_from_html(html: &str) -> Vec<String> {
    let needle = "href=\"https://steamcommunity.com/sharedfiles/filedetails/?id=";
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = 0usize;

    while let Some(rel) = html[cursor..].find(needle) {
        let start = cursor + rel + needle.len();
        let rest = &html[start..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 5 && digits.len() <= 20 && seen.insert(digits.clone()) {
            ids.push(digits);
            if ids.len() >= 30 {
                break;
            }
        }
        cursor = start;
    }
    ids
}

/// Collects subscribed / installed AppID 431960 IDs from Steam's `appworkshop_431960.acf`.
pub fn parse_appworkshop_subscribed_ids(acf_text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut in_items_section = false;
    let mut section_depth: i32 = 0;

    for raw_line in acf_text.lines() {
        let line = raw_line.trim();
        if !in_items_section {
            if line == "\"WorkshopItemsInstalled\"" || line == "\"WorkshopItemDetails\"" {
                in_items_section = true;
                section_depth = 0;
            }
            continue;
        }
        if line == "{" {
            section_depth += 1;
            continue;
        }
        if line == "}" {
            section_depth -= 1;
            if section_depth <= 0 {
                in_items_section = false;
            }
            continue;
        }
        if section_depth == 1 && line.starts_with('"') && line.ends_with('"') && line.len() > 2 {
            let inner = &line[1..line.len() - 1];
            if inner.len() >= 5 && inner.chars().all(|c| c.is_ascii_digit()) {
                out.insert(inner.to_string());
            }
        }
    }
    out
}

pub fn load_local_subscribed_acf_ids() -> HashSet<String> {
    let mut all = HashSet::new();
    for ws_dir in find_workshop_dirs() {
        // `.../steamapps/workshop/content/431960` -> `.../steamapps/workshop/appworkshop_431960.acf`
        if let Some(acf_path) = ws_dir
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("appworkshop_431960.acf"))
        {
            if let Ok(txt) = fs::read_to_string(&acf_path) {
                all.extend(parse_appworkshop_subscribed_ids(&txt));
            }
        }
    }
    all
}

pub fn find_workshop_item_dir(id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    for ws_dir in find_workshop_dirs() {
        let cand = ws_dir.join(id);
        if cand.is_dir() && (cand.join("project.json").is_file() || cand.join("scene.pkg").is_file()) {
            return Some(canonical_or_self(&cand));
        }
    }
    // Also detect video/web-only workshop folders that contain project.json or files
    for ws_dir in find_workshop_dirs() {
        let cand = ws_dir.join(id);
        if cand.is_dir() {
            if let Ok(mut rd) = fs::read_dir(&cand) {
                if rd.next().is_some() {
                    return Some(canonical_or_self(&cand));
                }
            }
        }
    }
    None
}

fn parse_u64_flex(val: Option<&serde_json::Value>) -> u64 {
    match val {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn hydrate_workshop_item_local_state(item: &mut WorkshopOnlineItem, acf_ids: &HashSet<String>) {
    item.local_dir = find_workshop_item_dir(&item.published_file_id);
    item.subscribed_in_acf = item.local_dir.is_some() || acf_ids.contains(&item.published_file_id);
    item.thumb_cache_path = thumb_path_for_id(&item.published_file_id);
}

fn parse_workshop_entry_value(
    entry: &serde_json::Value,
    require_result_ok: bool,
    acf_ids: &HashSet<String>,
) -> Option<WorkshopOnlineItem> {
    if require_result_ok && parse_u64_flex(entry.get("result")) != 1 {
        return None;
    }
    if entry.get("banned").and_then(|x| x.as_bool()) == Some(true)
        || parse_u64_flex(entry.get("banned")) == 1
    {
        return None;
    }
    let consumer_app = parse_u64_flex(entry.get("consumer_app_id").or_else(|| entry.get("consumer_appid")));
    let creator_app = parse_u64_flex(entry.get("creator_app_id").or_else(|| entry.get("creator_appid")));
    if consumer_app != 431960 && creator_app != 431960 {
        return None;
    }
    let id = entry
        .get("publishedfileid")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let title = entry
        .get("title")
        .and_then(|x| x.as_str())
        .unwrap_or("Wallpaper Steam")
        .trim()
        .to_string();
    let preview_url = entry
        .get("preview_url")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut tags = Vec::new();
    if let Some(t_arr) = entry.get("tags").and_then(|x| x.as_array()) {
        for t in t_arr {
            if let Some(name) = t.get("tag").and_then(|x| x.as_str()) {
                tags.push(name.trim().to_string());
            }
        }
    }
    let kind_badge = if tags.iter().any(|t| t.eq_ignore_ascii_case("Application")) {
        "App"
    } else if tags.iter().any(|t| t.eq_ignore_ascii_case("Scene")) {
        "Scene"
    } else if tags.iter().any(|t| t.eq_ignore_ascii_case("Video")) {
        "Video"
    } else if tags.iter().any(|t| t.eq_ignore_ascii_case("Web")) {
        "Web"
    } else {
        "Wallpaper"
    }
    .to_string();

    let mut item = WorkshopOnlineItem {
        published_file_id: id,
        title,
        preview_url,
        file_size_bytes: parse_u64_flex(entry.get("file_size")),
        subscriptions: parse_u64_flex(entry.get("subscriptions")),
        favorited: parse_u64_flex(entry.get("favorited")),
        tags,
        kind_badge,
        local_dir: None,
        subscribed_in_acf: false,
        thumb_cache_path: PathBuf::new(),
    };
    hydrate_workshop_item_local_state(&mut item, acf_ids);
    Some(item)
}

pub fn parse_published_file_details_json(json_str: &str) -> Result<Vec<WorkshopOnlineItem>, String> {
    let v: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| format!("JSON inválido de GetPublishedFileDetails: {e}"))?;
    let arr = v
        .pointer("/response/publishedfiledetails")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "Resposta da Steam sem publishedfiledetails".to_string())?;

    let acf_ids = load_local_subscribed_acf_ids();
    let mut items = Vec::with_capacity(arr.len());

    for entry in arr {
        if let Some(item) = parse_workshop_entry_value(entry, true, &acf_ids) {
            items.push(item);
        }
    }

    Ok(items)
}

/// Parses item cards directly from Steam's embedded `<script id="valve-ssr-data">` JSON,
/// eliminating the sequential second round-trip (`GetPublishedFileDetails`) whenever present.
pub fn parse_valve_ssr_browse_items(html: &str) -> Option<Vec<WorkshopOnlineItem>> {
    let marker = html.find("id=\"valve-ssr-data\"")?;
    let gt = html[marker..].find('>')?;
    let start = marker + gt + 1;
    let end = html[start..].find("</script>")?;
    let outer: serde_json::Value = serde_json::from_str(&html[start..start + end]).ok()?;
    let query_data_str = outer.get("queryData")?.as_str()?;
    let qd: serde_json::Value = serde_json::from_str(query_data_str).ok()?;
    let queries = qd.get("queries")?.as_array()?;

    let acf_ids = load_local_subscribed_acf_ids();
    for q in queries {
        let Some(results) = q.pointer("/state/data/results").and_then(|v| v.as_array()) else {
            continue;
        };
        let items: Vec<WorkshopOnlineItem> = results
            .iter()
            .filter_map(|entry| parse_workshop_entry_value(entry, false, &acf_ids))
            .take(30)
            .collect();
        if !items.is_empty() {
            return Some(items);
        }
    }
    None
}

pub fn fetch_published_file_details(ids: &[String]) -> Result<Vec<WorkshopOnlineItem>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let clean_ids: Vec<&String> = ids
        .iter()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .take(30)
        .collect();
    if clean_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut pairs: Vec<(String, String)> = Vec::with_capacity(1 + clean_ids.len());
    pairs.push(("itemcount".to_string(), clean_ids.len().to_string()));
    for (idx, id) in clean_ids.iter().enumerate() {
        pairs.push((format!("publishedfileids[{idx}]"), (*id).clone()));
    }
    let body = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect::<Vec<_>>()
        .join("&");

    let json = curl_request(
        "POST",
        "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/",
        Some(&body),
        None,
        None,
        15,
    )?;
    parse_published_file_details_json(&json)
}

pub fn filter_items_for_query(
    mut items: Vec<WorkshopOnlineItem>,
    query: &WorkshopBrowseQuery,
    apply_local_facet_filters: bool,
    monitor_res: Option<(u32, u32)>,
) -> Vec<WorkshopOnlineItem> {
    items.retain(|it| {
        if query.maturity == WorkshopMaturity::Safe && (it.is_mature() || it.is_questionable()) {
            return false;
        }
        if query.exclude_apps && it.is_application() {
            return false;
        }
        if apply_local_facet_filters {
            if query.maturity == WorkshopMaturity::Mature && !it.is_mature() {
                return false;
            }
            if query.maturity == WorkshopMaturity::Questionable && !it.is_questionable() {
                return false;
            }
            if let Some(type_tag) = query.tag.as_tag_param() {
                if !it.has_tag(type_tag) {
                    return false;
                }
            }
            if let Some(res_tag) = query.resolution.as_tag_param(monitor_res) {
                if !it.has_tag(res_tag) {
                    return false;
                }
            }
            if let Some(genre_tag) = query.genre.as_tag_param() {
                if !it.has_tag(genre_tag) {
                    return false;
                }
            }
            let needle = query.search.trim().to_ascii_lowercase();
            if !needle.is_empty() && extract_workshop_id_from_input(&needle).is_none() {
                let in_title = it.title.to_ascii_lowercase().contains(&needle);
                let in_tags = it
                    .tags
                    .iter()
                    .any(|t| t.to_ascii_lowercase().contains(&needle));
                if !in_title && !in_tags {
                    return false;
                }
            }
        }
        true
    });
    items
}

fn collect_all_local_subscribed_or_disk_ids() -> Vec<String> {
    let mut seen = load_local_subscribed_acf_ids();
    for ws_dir in find_workshop_dirs() {
        if let Ok(rd) = fs::read_dir(&ws_dir) {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                if name.len() >= 5 && name.chars().all(|c| c.is_ascii_digit()) {
                    seen.insert(name);
                }
            }
        }
    }
    let mut ids: Vec<String> = seen.into_iter().collect();
    ids.sort_by_key(|a| std::cmp::Reverse(a.parse::<u64>().unwrap_or(0)));
    ids
}

fn build_offline_subscribed_fallback(ids: &[String]) -> Vec<WorkshopOnlineItem> {
    let mut out = Vec::new();
    for id in ids {
        let Some(dir) = find_workshop_item_dir(id) else {
            continue;
        };
        let proj_path = dir.join("project.json");
        let parsed = fs::read_to_string(&proj_path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let title = parsed
            .as_ref()
            .and_then(|v| v.get("title").and_then(|x| x.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id.as_str())
            .to_string();
        let kind_raw = parsed
            .as_ref()
            .and_then(|v| v.get("type").and_then(|x| x.as_str()))
            .unwrap_or("Scene");
        let kind_badge = if kind_raw.eq_ignore_ascii_case("video") {
            "Video"
        } else if kind_raw.eq_ignore_ascii_case("web") {
            "Web"
        } else if kind_raw.eq_ignore_ascii_case("application") {
            "App"
        } else {
            "Scene"
        }
        .to_string();
        let preview_file = parsed
            .as_ref()
            .and_then(|v| v.get("preview").and_then(|x| x.as_str()))
            .map(|p| dir.join(p))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| thumb_path_for_id(id));

        out.push(WorkshopOnlineItem {
            published_file_id: id.clone(),
            title,
            preview_url: String::new(),
            file_size_bytes: 0,
            subscriptions: 0,
            favorited: 0,
            tags: vec![kind_badge.clone()],
            kind_badge,
            local_dir: Some(dir),
            subscribed_in_acf: true,
            thumb_cache_path: preview_file,
        });
    }
    out
}

fn browse_my_subscribed_items(
    query: &WorkshopBrowseQuery,
    monitor_res: Option<(u32, u32)>,
) -> Result<Vec<WorkshopOnlineItem>, String> {
    if let Some(direct_id) = extract_workshop_id_from_input(&query.search) {
        return fetch_published_file_details(&[direct_id]);
    }

    let page = query.page.max(1) as usize;
    let mut page_ids: Vec<String> = Vec::new();
    let jar = cookies_txt_path();
    let has_saved_login = load_saved_steam_session().filter(|_| jar.is_file());

    if let Some(sess) = has_saved_login.as_ref() {
        let mut url = format!(
            "https://steamcommunity.com/profiles/{}/myworkshopfiles/?appid={WALLPAPER_ENGINE_APP_ID}&browsefilter=mysubscriptions&p={page}",
            sess.steam_id
        );
        if !query.search.trim().is_empty() {
            url.push_str("&searchtext=");
            url.push_str(&url_encode(query.search.trim()));
        }
        if let Ok(html) =
            curl_request_with_cookies("GET", &url, None, None, CookieMode::ReadOnly(&jar), 15)
        {
            page_ids = extract_browse_ids_from_html(&html);
        }
    }

    let local_all = collect_all_local_subscribed_or_disk_ids();
    if has_saved_login.is_some() && page == 1 && page_ids.len() < 30 {
        for local_id in &local_all {
            if !page_ids.contains(local_id) {
                page_ids.push(local_id.clone());
                if page_ids.len() >= 30 {
                    break;
                }
            }
        }
    } else if has_saved_login.is_none() || page_ids.is_empty() {
        let start = (page - 1) * 30;
        if start < local_all.len() {
            let end = (start + 30).min(local_all.len());
            page_ids = local_all[start..end].to_vec();
        }
    }

    if page_ids.is_empty() {
        return Ok(Vec::new());
    }

    match fetch_published_file_details(&page_ids) {
        Ok(items) => Ok(filter_items_for_query(items, query, true, monitor_res)),
        Err(err) => {
            let offline = build_offline_subscribed_fallback(&page_ids);
            if offline.is_empty() {
                Err(err)
            } else {
                Ok(filter_items_for_query(offline, query, true, monitor_res))
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct CachedQueryEntry {
    query: WorkshopBrowseQuery,
    saved_at_unix: u64,
    items: Vec<WorkshopOnlineItem>,
}

#[derive(Default, Serialize, Deserialize)]
struct QueryDiskCache {
    entries: Vec<CachedQueryEntry>,
}

fn query_disk_cache_path() -> PathBuf {
    dirs_or_home_cache().join("workshop_query_cache.json")
}

pub fn clear_query_disk_cache() {
    let _ = fs::remove_file(query_disk_cache_path());
}

fn load_cached_query_items_at(
    cache_path: &Path,
    query: &WorkshopBrowseQuery,
    now_unix: u64,
) -> Option<Vec<WorkshopOnlineItem>> {
    let raw = fs::read_to_string(cache_path).ok()?;
    let mut store: QueryDiskCache = serde_json::from_str(&raw).ok()?;
    let pos = store.entries.iter().position(|e| {
        &e.query == query && now_unix.saturating_sub(e.saved_at_unix) <= QUERY_DISK_CACHE_TTL_SECS
    })?;
    let mut items = store.entries.swap_remove(pos).items;
    let acf_ids = load_local_subscribed_acf_ids();
    for it in &mut items {
        hydrate_workshop_item_local_state(it, &acf_ids);
    }
    Some(items)
}

fn save_cached_query_items_at(
    cache_path: &Path,
    query: &WorkshopBrowseQuery,
    items: &[WorkshopOnlineItem],
    now_unix: u64,
) {
    if query.source == WorkshopSourceMode::MySubscribed || items.is_empty() {
        return;
    }
    let mut store: QueryDiskCache = fs::read_to_string(cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    store.entries.retain(|e| {
        &e.query != query && now_unix.saturating_sub(e.saved_at_unix) <= QUERY_DISK_CACHE_TTL_SECS
    });
    if store.entries.len() >= MAX_QUERY_DISK_CACHE_ENTRIES {
        let excess = store.entries.len() + 1 - MAX_QUERY_DISK_CACHE_ENTRIES;
        store.entries.drain(0..excess);
    }
    store.entries.push(CachedQueryEntry {
        query: query.clone(),
        saved_at_unix: now_unix,
        items: items.to_vec(),
    });
    if let Ok(json) = serde_json::to_string(&store) {
        atomic_write_string(cache_path, &json);
    }
}

pub fn browse_workshop_items_with_options(
    query: &WorkshopBrowseQuery,
    use_disk_cache: bool,
) -> Result<(Vec<WorkshopOnlineItem>, bool), String> {
    let monitor_res = if query.resolution == WorkshopResolution::PrimaryMonitor {
        detect_primary_monitor_resolution()
    } else {
        None
    };

    if query.source == WorkshopSourceMode::MySubscribed {
        return Ok((browse_my_subscribed_items(query, monitor_res)?, false));
    }

    if let Some(direct_id) = extract_workshop_id_from_input(&query.search) {
        return Ok((fetch_published_file_details(&[direct_id])?, false));
    }

    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cache_path = query_disk_cache_path();
    if use_disk_cache && now_unix > 0 {
        if let Some(cached) = load_cached_query_items_at(&cache_path, query, now_unix) {
            return Ok((filter_items_for_query(cached, query, false, monitor_res), true));
        }
    }

    let url = query.build_browse_url(monitor_res);
    let has_account_jar = cookies_txt_path().is_file();
    let include_mature = query.maturity.allows_mature();
    let tmp_guard = build_ephemeral_browse_jar(include_mature, has_account_jar);
    let cookie_mode = match tmp_guard.as_ref() {
        Some(g) => CookieMode::ReadOnly(&g.0),
        None => CookieMode::None,
    };

    let html = curl_request_with_cookies("GET", &url, None, None, cookie_mode, 15)?;
    let items = if let Some(ssr_items) = parse_valve_ssr_browse_items(&html) {
        ssr_items
    } else {
        let ids = extract_browse_ids_from_html(&html);
        if ids.is_empty() {
            return Ok((Vec::new(), false));
        }
        fetch_published_file_details(&ids)?
    };
    let filtered = filter_items_for_query(items, query, false, monitor_res);
    if now_unix > 0 && !filtered.is_empty() {
        save_cached_query_items_at(&cache_path, query, &filtered, now_unix);
    }
    Ok((filtered, false))
}

#[allow(dead_code)]
pub fn browse_workshop_items(query: &WorkshopBrowseQuery) -> Result<Vec<WorkshopOnlineItem>, String> {
    browse_workshop_items_with_options(query, false).map(|(items, _)| items)
}

/// Returns validated Steam CDN preview URL at creator native quality (avoids `Letterbox` 151px blur & GIF bloat).
pub fn workshop_card_thumb_url(preview_url: &str) -> String {
    let trimmed = preview_url.trim();
    if trimmed.is_empty() || !is_allowed_steam_https_url(trimmed) {
        return String::new();
    }
    trimmed.to_string()
}

fn finalize_tmp_thumb(tmp: &Path, dest: &Path) -> bool {
    if fs::metadata(tmp).map(|m| m.len() > 256).unwrap_or(false) && fs::rename(tmp, dest).is_ok()
    {
        return true;
    }
    let _ = fs::remove_file(tmp);
    false
}

fn escape_curl_cfg_value(raw: &str) -> Option<String> {
    if raw.contains('\r') || raw.contains('\n') || raw.contains('\0') {
        return None;
    }
    Some(raw.replace('\\', "\\\\").replace('"', "\\\""))
}

pub(crate) fn build_curl_thumb_batch_config(jobs: &[(String, PathBuf)]) -> String {
    let mut cfg = String::new();
    for (url, tmp_dest) in jobs {
        let Some(u_esc) = escape_curl_cfg_value(url) else {
            continue;
        };
        let Some(p_esc) = escape_curl_cfg_value(tmp_dest.to_string_lossy().as_ref()) else {
            continue;
        };
        cfg.push_str("url = \"");
        cfg.push_str(&u_esc);
        cfg.push_str("\"\noutput = \"");
        cfg.push_str(&p_esc);
        cfg.push_str("\"\n");
    }
    cfg
}

pub(crate) fn parse_curl_done_line(line: &str) -> Option<(u32, String)> {
    let rest = line.strip_prefix("DONE:")?;
    let (code_s, path_s) = rest.split_once(':')?;
    let code = code_s.trim().parse::<u32>().ok()?;
    let path = path_s.trim();
    if path.is_empty() {
        return None;
    }
    Some((code, path.to_string()))
}

/// Fetches Steam card thumbnails over one HTTP/2 multiplexed `curl --parallel` process and
/// notifies `on_ready` the instant each file finishes downloading cleanly.
pub fn download_thumbs_batch_streaming<F>(jobs: &[(String, String, PathBuf)], mut on_ready: F)
where
    F: FnMut(String),
{
    let mut pending: Vec<(String, PathBuf, PathBuf, String)> = Vec::new();
    let mut by_tmp: HashMap<String, usize> = HashMap::new();

    for (id, preview_url, dest) in jobs {
        if dest.is_file() && fs::metadata(dest).map(|m| m.len() > 256).unwrap_or(false) {
            on_ready(id.clone());
            continue;
        }
        let fetch_url = workshop_card_thumb_url(preview_url);
        if fetch_url.is_empty() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = dest.with_extension("jpg.tmp");
        let idx = pending.len();
        by_tmp.insert(tmp.to_string_lossy().into_owned(), idx);
        pending.push((id.clone(), tmp, dest.clone(), fetch_url));
    }

    if pending.is_empty() {
        return;
    }

    let cfg_pairs: Vec<(String, PathBuf)> = pending
        .iter()
        .map(|(_, tmp, _, url)| (url.clone(), tmp.clone()))
        .collect();
    let cfg = build_curl_thumb_batch_config(&cfg_pairs);
    if cfg.is_empty() {
        return;
    }

    let mut handled = vec![false; pending.len()];

    let curl_args = [
        "-sSL",
        "--http2",
        "--parallel",
        "--parallel-max",
        "12",
        "-w",
        "DONE:%{exitcode}:%{filename_effective}\n",
        "--max-time",
        "12",
        "-K",
        "-",
    ];
    let spawned = Command::new("stdbuf")
        .arg("-oL")
        .arg("curl")
        .args(curl_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            Command::new("curl")
                .args(curl_args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        });

    if let Ok(mut child) = spawned {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(cfg.as_bytes());
        }
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Some((code, tmp_path)) = parse_curl_done_line(&line) else {
                    continue;
                };
                if let Some(&idx) = by_tmp.get(&tmp_path) {
                    if !handled[idx] {
                        handled[idx] = true;
                        let (ref id, ref tmp, ref dest, _) = pending[idx];
                        if code == 0 && finalize_tmp_thumb(tmp, dest) {
                            on_ready(id.clone());
                        } else {
                            let _ = fs::remove_file(tmp);
                        }
                    }
                }
            }
        }
        let _ = child.wait();
    }

    for (idx, (id, tmp, dest, _)) in pending.into_iter().enumerate() {
        if !handled[idx] && finalize_tmp_thumb(&tmp, &dest) {
            on_ready(id);
        }
    }
}

#[allow(dead_code)]
pub fn ensure_online_thumb(preview_url: &str, dest: &Path) -> bool {
    if dest.is_file() && fs::metadata(dest).map(|m| m.len() > 256).unwrap_or(false) {
        return true;
    }
    let fetch_url = workshop_card_thumb_url(preview_url);
    if fetch_url.is_empty() {
        return false;
    }
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = dest.with_extension("jpg.tmp");
    let status = Command::new("curl")
        .args([
            "-sSL",
            "--max-time",
            "10",
            "-o",
            tmp.to_string_lossy().as_ref(),
            &fetch_url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if status && finalize_tmp_thumb(&tmp, dest) {
        return true;
    }
    let _ = fs::remove_file(&tmp);
    false
}

/// Bounds workshop thumbnail disk cache by keeping only the `max_files` newest files.
pub fn prune_thumb_cache_in(dir: &Path, max_files: usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(SystemTime, PathBuf)> = Vec::new();
    for ent in rd.flatten() {
        let path = ent.path();
        if !path.is_file() {
            continue;
        }
        let mtime = ent
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        entries.push((mtime, path));
    }
    if entries.len() <= max_files {
        return;
    }
    entries.sort_by_key(|(m, _)| *m);
    let to_remove = entries.len().saturating_sub(max_files);
    for (_, path) in entries.into_iter().take(to_remove) {
        let _ = fs::remove_file(path);
    }
}

pub fn prune_thumb_cache(max_files: usize) {
    let legacy_dir = dirs_or_home_cache().join("workshop_browse_thumbs");
    if legacy_dir.is_dir() {
        let _ = fs::remove_dir_all(&legacy_dir);
    }
    prune_thumb_cache_in(&thumb_cache_dir(), max_files);
}

/// Parses curl Netscape `cookies.txt` line fields cleanly for a specific domain + cookie name.
pub fn extract_cookie_from_netscape_jar(
    jar_text: &str,
    cookie_name: &str,
    domain_hint: &str,
) -> Option<String> {
    for raw in jar_text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line = trimmed.strip_prefix("#HttpOnly_").unwrap_or(trimmed);
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 7 {
            let domain = cols[0];
            let name = cols[5];
            let value = cols[6];
            if domain.contains(domain_hint) && name == cookie_name && !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

fn generate_random_sessionid_hex() -> String {
    let mut buf = [0u8; 12];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        if f.read_exact(&mut buf).is_ok() {
            return buf.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0x123456789abcdef0);
    format!("{:024x}", nanos)
}

/// Starts a Steam Mobile QR login challenge via `IAuthenticationService/BeginAuthSessionViaQR/v1/`.
pub fn start_qr_auth() -> Result<SteamQrSession, String> {
    let body = encode_form_body(&[
        ("device_friendly_name", "Soberano Desktop"),
        ("platform_type", "2"),
    ]);
    let json_raw = curl_request(
        "POST",
        "https://api.steampowered.com/IAuthenticationService/BeginAuthSessionViaQR/v1/",
        Some(&body),
        None,
        None,
        12,
    )?;
    let v: serde_json::Value = serde_json::from_str(&json_raw)
        .map_err(|e| format!("JSON inválido em BeginAuthSessionViaQR: {e}"))?;
    let resp = v
        .get("response")
        .ok_or_else(|| "Steam não retornou challenge QR.".to_string())?;
    let client_id = resp
        .get("client_id")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let challenge_url = resp
        .get("challenge_url")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let request_id = resp
        .get("request_id")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let interval_secs = parse_u64_flex(resp.get("interval")).max(3);

    if client_id.is_empty() || challenge_url.is_empty() || request_id.is_empty() {
        return Err("Resposta QR incompleta da Steam.".to_string());
    }
    Ok(SteamQrSession {
        client_id,
        challenge_url,
        request_id,
        interval_secs,
    })
}

/// Polls QR confirmation status; once approved, exchanges refresh_token into web cookies.
pub fn poll_qr_auth(sess: &SteamQrSession) -> Result<SteamQrPollOutcome, String> {
    let body = encode_form_body(&[
        ("client_id", &sess.client_id),
        ("request_id", &sess.request_id),
    ]);
    let json_raw = curl_request(
        "POST",
        "https://api.steampowered.com/IAuthenticationService/PollAuthSessionStatus/v1/",
        Some(&body),
        None,
        None,
        12,
    )?;
    let v: serde_json::Value = serde_json::from_str(&json_raw)
        .map_err(|e| format!("JSON inválido em PollAuthSessionStatus: {e}"))?;
    let Some(resp) = v.get("response") else {
        return Ok(SteamQrPollOutcome::Expired);
    };

    if let (Some(refresh), Some(account)) = (
        resp.get("refresh_token").and_then(|x| x.as_str()).filter(|s| !s.is_empty()),
        resp.get("account_name").and_then(|x| x.as_str()),
    ) {
        let auth = finalize_steam_web_login(refresh, account)?;
        return Ok(SteamQrPollOutcome::Authenticated(auth));
    }

    let rotated_qr = match (
        resp.get("new_client_id").and_then(|x| x.as_str()),
        resp.get("new_challenge_url").and_then(|x| x.as_str()),
    ) {
        (Some(nc), Some(nu)) if !nc.is_empty() && !nu.is_empty() => {
            Some((nc.to_string(), nu.to_string()))
        }
        _ => None,
    };
    let phone_tapped = resp
        .get("had_remote_interaction")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    Ok(SteamQrPollOutcome::Waiting {
        rotated_qr,
        phone_tapped,
    })
}

/// Exchanges a Steam JWT `refresh_token` via `finalizelogin` + `transfer_info` into local cookies.
pub fn finalize_steam_web_login(
    refresh_token: &str,
    account_name: &str,
) -> Result<SteamAuthSession, String> {
    let jar = cookies_txt_path();
    let _ = fs::remove_file(&jar);
    ensure_private_steam_dir(&steam_config_dir())?;

    // Seed an authentic Steam Community `sessionid` cookie first if available.
    let _ = curl_request(
        "GET",
        "https://steamcommunity.com/app/431960",
        None,
        None,
        Some(&jar),
        12,
    );

    let jar_txt = fs::read_to_string(&jar).unwrap_or_default();
    let sessionid = extract_cookie_from_netscape_jar(&jar_txt, "sessionid", "steamcommunity.com")
        .unwrap_or_else(generate_random_sessionid_hex);

    let body = encode_form_body(&[
        ("nonce", refresh_token),
        ("sessionid", &sessionid),
        ("redir", "https://steamcommunity.com/login/home/?goto="),
    ]);
    let finalize_raw = curl_request(
        "POST",
        "https://login.steampowered.com/jwt/finalizelogin",
        Some(&body),
        Some("https://steamcommunity.com/"),
        Some(&jar),
        15,
    )?;

    let v: serde_json::Value = serde_json::from_str(&finalize_raw)
        .map_err(|e| format!("JSON inválido em finalizelogin: {e}"))?;
    let steam_id = v
        .get("steamID")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if steam_id.is_empty() {
        let err_code = parse_u64_flex(v.get("error"));
        return Err(format!(
            "Steam recusou finalizelogin (código {err_code}). Gere um novo QR Code."
        ));
    }

    if let Some(transfers) = v.get("transfer_info").and_then(|x| x.as_array()) {
        for tr in transfers {
            let Some(tr_url) = tr.get("url").and_then(|x| x.as_str()) else {
                continue;
            };
            if !is_allowed_steam_https_url(tr_url) {
                continue;
            }
            let nonce = tr
                .pointer("/params/nonce")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let auth = tr
                .pointer("/params/auth")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if nonce.is_empty() || auth.is_empty() {
                continue;
            }
            let tr_body = encode_form_body(&[("nonce", nonce), ("auth", auth), ("steamID", &steam_id)]);
            let _ = curl_request("POST", tr_url, Some(&tr_body), Some("https://steamcommunity.com/"), Some(&jar), 12);
        }
    }

    // Touch Workshop browse once with authenticated jar to guarantee community `sessionid` cookie matches.
    let _ = curl_request(
        "GET",
        "https://steamcommunity.com/app/431960/workshop/",
        None,
        None,
        Some(&jar),
        12,
    );

    let after_jar = fs::read_to_string(&jar).unwrap_or_default();
    if extract_cookie_from_netscape_jar(&after_jar, "steamLoginSecure", "steamcommunity.com").is_none()
    {
        return Err("Sessão web `steamLoginSecure` não foi gravada após transfer_info.".to_string());
    }

    let auth = SteamAuthSession {
        steam_id,
        account_name: account_name.to_string(),
        refresh_token: refresh_token.to_string(),
    };
    save_steam_session(&auth)?;
    Ok(auth)
}

fn post_workshop_subscription_once(
    item_id: &str,
    subscribe: bool,
    jar: &Path,
) -> Result<bool, String> {
    let jar_txt = fs::read_to_string(jar).unwrap_or_default();
    let Some(sessionid) =
        extract_cookie_from_netscape_jar(&jar_txt, "sessionid", "steamcommunity.com")
    else {
        return Ok(false);
    };
    if extract_cookie_from_netscape_jar(&jar_txt, "steamLoginSecure", "steamcommunity.com").is_none()
    {
        return Ok(false);
    }

    let endpoint = if subscribe {
        "https://steamcommunity.com/sharedfiles/subscribe"
    } else {
        "https://steamcommunity.com/sharedfiles/unsubscribe"
    };
    let referer = format!("https://steamcommunity.com/sharedfiles/filedetails/?id={item_id}");
    let body = encode_form_body(&[
        ("id", item_id),
        ("appid", WALLPAPER_ENGINE_APP_ID),
        ("sessionid", &sessionid),
    ]);

    let resp_raw = curl_request("POST", endpoint, Some(&body), Some(&referer), Some(jar), 15)?;
    let v: serde_json::Value = serde_json::from_str(&resp_raw)
        .map_err(|_| "Resposta inesperada da Steam ao atualizar inscrição.".to_string())?;
    let success = parse_u64_flex(v.get("success"));
    Ok(success == 1)
}

/// Subscribes or unsubscribes on Steam Community Workshop using the user's saved QR session,
/// refreshing cookies automatically once via `refresh_token` if expired.
pub fn workshop_set_subscribed(item_id: &str, subscribe: bool) -> Result<(), String> {
    if item_id.is_empty() || !item_id.chars().all(|c| c.is_ascii_digit()) {
        return Err("ID de item inválido.".to_string());
    }
    let Some(saved) = load_saved_steam_session() else {
        return Err("CONECTE_STEAM".to_string());
    };
    let jar = cookies_txt_path();
    if jar.is_file() && post_workshop_subscription_once(item_id, subscribe, &jar)? {
        return Ok(());
    }
    // Session cookies expired or missing -> refresh cleanly once using saved refresh_token
    finalize_steam_web_login(&saved.refresh_token, &saved.account_name)?;
    if post_workshop_subscription_once(item_id, subscribe, &jar)? {
        return Ok(());
    }
    Err("Sessão Steam expirada ou recusada. Conecte novamente via QR Code.".to_string())
}

pub fn is_steam_client_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "steam"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn open_steam_uri(uri: &str) {
    let _ = Command::new("xdg-open")
        .arg(uri)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn launch_steam_silent() {
    let _ = Command::new("steam")
        .arg("-silent")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_browse_ids_ignores_description_links_and_dedups() {
        let html = r#"
        {"short_description":"See https://steamcommunity.com/sharedfiles/filedetails/?id=92 and id=1402393073"}
        <div class="card"><a href="https://steamcommunity.com/sharedfiles/filedetails/?id=3856107738">A</a></div>
        <div class="card"><a href="https://steamcommunity.com/sharedfiles/filedetails/?id=3856107738">A-dup</a></div>
        <div class="card"><a href="https://steamcommunity.com/sharedfiles/filedetails/?id=3856913270">B</a></div>
        "#;
        assert_eq!(
            extract_browse_ids_from_html(html),
            vec!["3856107738".to_string(), "3856913270".to_string()]
        );
    }

    #[test]
    fn extract_workshop_id_handles_urls_and_numeric_ids() {
        assert_eq!(
            extract_workshop_id_from_input("https://steamcommunity.com/sharedfiles/filedetails/?id=2020779272&searchtext=a"),
            Some("2020779272".to_string())
        );
        assert_eq!(
            extract_workshop_id_from_input("  3410266156 "),
            Some("3410266156".to_string())
        );
        assert_eq!(extract_workshop_id_from_input("cyberpunk"), None);
    }

    #[test]
    fn acf_parser_collects_installed_and_pending_workshop_ids() {
        let sample = r#"
"AppWorkshop"
{
	"appid"		"431960"
	"WorkshopItemsInstalled"
	{
		"783436035"
		{
			"size"		"18632969"
		}
	}
	"WorkshopItemDetails"
	{
		"824558660"
		{
			"manifest"		"123"
		}
	}
}
"#;
        let ids = parse_appworkshop_subscribed_ids(sample);
        assert!(ids.contains("783436035"));
        assert!(ids.contains("824558660"));
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn netscape_cookie_jar_parser_reads_httponly_and_normal_cookies() {
        let jar = "\
# Netscape HTTP Cookie File
.steamcommunity.com\tTRUE\t/\tTRUE\t0\tsessionid\tabc123deadbeef
#HttpOnly_steamcommunity.com\tFALSE\t/\tTRUE\t1900000000\tsteamLoginSecure\t76561198000000000%7C%7Cjwt
";
        assert_eq!(
            extract_cookie_from_netscape_jar(jar, "sessionid", "steamcommunity.com").as_deref(),
            Some("abc123deadbeef")
        );
        assert_eq!(
            extract_cookie_from_netscape_jar(jar, "steamLoginSecure", "steamcommunity.com").as_deref(),
            Some("76561198000000000%7C%7Cjwt")
        );
    }

    #[test]
    fn published_file_details_parser_keeps_only_431960_and_detects_badge() {
        let json = r#"{
          "response": {
            "publishedfiledetails": [
              {
                "publishedfileid": "2020779272",
                "result": 1,
                "consumer_app_id": 431960,
                "creator_app_id": 431960,
                "title": "Raphtalia Test",
                "description": "Nice scene",
                "preview_url": "https://images.steamusercontent.com/ugc/1/2/",
                "file_size": "13764599",
                "subscriptions": 480,
                "favorited": 53,
                "time_updated": 1584076371,
                "tags": [{"tag": "Scene"}, {"tag": "Audio responsive"}]
              },
              {
                "publishedfileid": "9999999999",
                "result": 1,
                "consumer_app_id": 730,
                "creator_app_id": 730,
                "title": "Wrong Game"
              }
            ]
          }
        }"#;
        let items = parse_published_file_details_json(json).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].published_file_id, "2020779272");
        assert_eq!(items[0].kind_badge, "Scene");
        assert_eq!(items[0].file_size_bytes, 13_764_599);
    }

    #[test]
    fn build_browse_url_combines_facets_safe_exclusions_and_monitor_res() {
        let q_safe = WorkshopBrowseQuery {
            search: "cyber punk".to_string(),
            sort: WorkshopSort::TopRated,
            tag: WorkshopTagFilter::Scene,
            maturity: WorkshopMaturity::Safe,
            period: WorkshopPeriod::Month,
            resolution: WorkshopResolution::PrimaryMonitor,
            genre: WorkshopGenre::AudioResponsive,
            exclude_apps: true,
            page: 2,
            source: WorkshopSourceMode::Explore,
        };
        let url_safe = q_safe.build_browse_url(Some((3440, 1440)));
        assert!(url_safe.contains("browsesort=toprated&actualsort=toprated"));
        assert!(url_safe.contains("section=readytouseitems&p=2"));
        assert!(url_safe.contains("&days=30"));
        assert!(url_safe.contains("searchtext=cyber%20punk"));
        assert!(url_safe.contains("requiredtags%5B%5D=Scene"));
        assert!(url_safe.contains("requiredtags%5B%5D=Ultrawide%203440%20x%201440"));
        assert!(url_safe.contains("requiredtags%5B%5D=Audio%20responsive"));
        assert!(url_safe.contains("excludedtags%5B%5D=Mature&excludedtags%5B%5D=Questionable"));
        assert!(url_safe.contains("excludedtags%5B%5D=Application"));

        let q_mature = WorkshopBrowseQuery {
            maturity: WorkshopMaturity::Mature,
            sort: WorkshopSort::MostRecent,
            period: WorkshopPeriod::Week,
            ..WorkshopBrowseQuery::default()
        };
        let url_m = q_mature.build_browse_url(None);
        assert!(url_m.contains("requiredtags%5B%5D=Mature"));
        assert!(!url_m.contains("days="));
    }

    #[test]
    fn filter_items_for_query_enforces_sfw_and_excludes_apps() {
        let mk = |id: &str, tags: &[&str]| WorkshopOnlineItem {
            published_file_id: id.to_string(),
            title: format!("Item {id}"),
            preview_url: String::new(),
            file_size_bytes: 1024,
            subscriptions: 10,
            favorited: 2,
            tags: tags.iter().map(|s| (*s).to_string()).collect(),
            kind_badge: "Scene".to_string(),
            local_dir: None,
            subscribed_in_acf: false,
            thumb_cache_path: PathBuf::from("/tmp/x.jpg"),
        };
        let items = vec![
            mk("1", &["Scene", "Everyone", "Anime"]),
            mk("2", &["Scene", "Mature", "Anime"]),
            mk("3", &["Application", "Everyone"]),
            mk("4", &["Scene", "Questionable"]),
        ];
        let q = WorkshopBrowseQuery::default();
        let filtered = filter_items_for_query(items, &q, false, None);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].published_file_id, "1");
    }

    #[test]
    fn thumb_url_rewrite_and_cache_prune_keep_disk_and_ram_bounded() {
        assert_eq!(
            workshop_card_thumb_url("https://images.steamusercontent.com/ugc/1/2/"),
            "https://images.steamusercontent.com/ugc/1/2/"
        );
        assert_eq!(
            workshop_card_thumb_url("https://evil.example/ugc/1/2/"),
            ""
        );

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("soberano-prune-test-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            fs::write(dir.join(format!("{i}.jpg")), b"thumb").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        prune_thumb_cache_in(&dir, 2);
        let remaining = fs::read_dir(&dir).unwrap().count();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(remaining, 2);

        let cfg = build_curl_thumb_batch_config(&[
            ("https://images.steamusercontent.com/a".to_string(), PathBuf::from("/tmp/1.jpg.tmp")),
            ("https://bad\ninject".to_string(), PathBuf::from("/tmp/2.jpg.tmp")),
        ]);
        assert!(cfg.contains("url = \"https://images.steamusercontent.com/a\""));
        assert!(!cfg.contains("inject"));
        assert_eq!(
            parse_curl_done_line("DONE:0:/tmp/1.jpg.tmp"),
            Some((0, "/tmp/1.jpg.tmp".to_string()))
        );
        assert_eq!(parse_curl_done_line("OTHER:x"), None);
    }

    #[test]
    fn parse_valve_ssr_browse_items_extracts_embedded_431960_results_and_skips_banned() {
        let inner = serde_json::json!({
            "queries": [
                {"state": {"data": null}},
                {"state": {"data": {"results": [
                    {
                        "publishedfileid": "3854448174",
                        "consumer_appid": 431960,
                        "banned": false,
                        "preview_url": "https://images.steamusercontent.com/ugc/1/2/",
                        "title": "SSR Card One",
                        "file_size": "5242880",
                        "subscriptions": 25000,
                        "favorited": 1200,
                        "tags": [{"tag": "Scene"}, {"tag": "Audio responsive"}]
                    },
                    {
                        "publishedfileid": "3854449999",
                        "consumer_appid": 431960,
                        "banned": true,
                        "title": "Banned Card"
                    },
                    {
                        "publishedfileid": "9999999",
                        "consumer_appid": 730,
                        "title": "Other Game"
                    }
                ]}}}
            ]
        });
        let outer = serde_json::json!({
            "route": "/workshop/browse",
            "queryData": inner.to_string(),
        });
        let html = format!(
            "<html><head></head><body><script type=\"application/json\" id=\"valve-ssr-data\" nonce=\"x\">{}</script></body></html>",
            outer
        );
        let parsed = parse_valve_ssr_browse_items(&html).expect("must extract SSR results");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].published_file_id, "3854448174");
        assert_eq!(parsed[0].title, "SSR Card One");
        assert_eq!(parsed[0].kind_badge, "Scene");
        assert_eq!(parsed[0].subscriptions, 25_000);
        assert!(parsed[0].has_tag("Audio responsive"));
    }

    #[test]
    fn query_disk_cache_honors_ttl_and_max_entries() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let cache_file = std::env::temp_dir().join(format!("soberano-qcache-{nanos}.json"));

        let mk_item = |id: &str| WorkshopOnlineItem {
            published_file_id: id.to_string(),
            title: format!("Item {id}"),
            preview_url: "https://images.steamusercontent.com/ugc/1/2/".to_string(),
            file_size_bytes: 2048,
            subscriptions: 42,
            favorited: 7,
            tags: vec!["Scene".to_string()],
            kind_badge: "Scene".to_string(),
            local_dir: None,
            subscribed_in_acf: false,
            thumb_cache_path: PathBuf::new(),
        };

        for p in 1..=5u32 {
            let q = WorkshopBrowseQuery { page: p, ..Default::default() };
            save_cached_query_items_at(&cache_file, &q, &[mk_item(&format!("10000{p}"))], 1_000);
        }

        let q1 = WorkshopBrowseQuery { page: 1, ..Default::default() };
        assert!(load_cached_query_items_at(&cache_file, &q1, 1_100).is_none(), "oldest query evicted");

        let q5 = WorkshopBrowseQuery { page: 5, ..Default::default() };
        let hit = load_cached_query_items_at(&cache_file, &q5, 1_000 + QUERY_DISK_CACHE_TTL_SECS)
            .expect("within TTL must hit");
        assert_eq!(hit[0].published_file_id, "100005");
        assert!(load_cached_query_items_at(&cache_file, &q5, 1_000 + QUERY_DISK_CACHE_TTL_SECS + 1).is_none(), "expired TTL must miss");

        let _ = fs::remove_file(&cache_file);
    }
}
