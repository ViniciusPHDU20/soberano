//! Multi-drive Steam library scanner, Proton/SteamLinuxRuntime discovery,
//! ELF/PE/Anti-Cheat/SteamStub DRM classifier, and per-game launch settings.

use crate::vdf;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Steam runtime/tool AppIDs hidden from the main game library unless searched explicitly.
const TOOL_APP_IDS: &[u32] = &[
    228980,  // Steamworks Common Redistributables
    1070560, // Steam Linux Runtime 1.0 (scout)
    1391110, // Steam Linux Runtime 2.0 (soldier)
    1628350, // Steam Linux Runtime 3.0 (sniper)
    1493710, // Proton Experimental
    1826330, // Proton EasyAntiCheat Runtime
    1161040, // Proton BattlEye Runtime
    2805730, // Proton 9.0
    3658110, // Proton 10.0
    4183110, // Proton 11.0 / SteamLinuxRuntime_4
    4628710, // Steam Linux Runtime 4
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchModePref {
    Auto,
    ProtonDirect,
    NativeLinux,
    SteamSilentBridge,
}

impl Default for LaunchModePref {
    fn default() -> Self {
        LaunchModePref::Auto
    }
}

impl LaunchModePref {
    pub fn label(self) -> &'static str {
        match self {
            LaunchModePref::Auto => "Auto (Híbrido Inteligente)",
            LaunchModePref::ProtonDirect => "Proton Direto (0% CEF)",
            LaunchModePref::NativeLinux => "Nativo Linux (0% CEF)",
            LaunchModePref::SteamSilentBridge => "Ponte Steam Silenciosa (DRM/AC)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedPlatform {
    LinuxNative,
    WindowsProton,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct SteamLibraryDrive {
    pub root: PathBuf,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub game_count: usize,
    pub used_by_games: u64,
}

#[derive(Debug, Clone)]
pub struct ProtonTool {
    pub id: String,
    pub name: String,
    pub proton_script: PathBuf,
    pub is_custom: bool,
}

#[derive(Debug, Clone)]
pub struct SteamRuntimeInfo {
    pub name: String,
    pub entry_point: PathBuf,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct SystemWrappers {
    pub steam_bin: Option<PathBuf>,
    pub mangohud: Option<PathBuf>,
    pub gamescope: Option<PathBuf>,
    pub gamemoderun: Option<PathBuf>,
    pub umu_run: Option<PathBuf>,
    pub wine: Option<PathBuf>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LocalAccountInfo {
    pub steam_id: u64,
    pub account_name: String,
    pub persona_name: String,
    pub most_recent: bool,
    pub timestamp: u64,
}

#[derive(Debug, Clone)]
pub struct AppCacheMeta {
    pub name: String,
    pub app_type: String,
    pub oslist: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LocalCloudEntry {
    pub filename: String,
    pub size: u64,
    pub timestamp: u64,
    pub sync_state: u32,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct GameEntry {
    pub app_id: u32,
    pub name: String,
    pub installed: bool,
    pub is_runtime_tool: bool,
    pub library_root: Option<PathBuf>,
    pub install_dir: Option<PathBuf>,
    pub size_on_disk: u64,
    pub build_id: u32,
    pub last_updated: u32,
    pub last_played: u32,
    pub playtime_minutes: u32,
    pub installed_depots: Vec<(u32, u64)>,
    pub platform: DetectedPlatform,
    pub anti_cheat: Option<String>,
    pub has_steam_drm: bool,
    pub has_steam_api: bool,
    pub detected_exe: Option<PathBuf>,
    pub local_cloud_files: usize,
}

impl GameEntry {
    pub fn recommended_mode(&self) -> LaunchModePref {
        if self.anti_cheat.is_some() || self.has_steam_drm || self.has_steam_api {
            return LaunchModePref::SteamSilentBridge;
        }
        match self.platform {
            DetectedPlatform::LinuxNative => LaunchModePref::NativeLinux,
            DetectedPlatform::WindowsProton => LaunchModePref::ProtonDirect,
            DetectedPlatform::Unknown => LaunchModePref::SteamSilentBridge,
        }
    }

    pub fn effective_mode(&self, cfg: &PerGameConfig) -> LaunchModePref {
        match cfg.launch_mode {
            LaunchModePref::Auto => self.recommended_mode(),
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SteamLayoutMode {
    Classic,
    Showcase,
    Compact,
    Shelf,
}

impl Default for SteamLayoutMode {
    fn default() -> Self {
        SteamLayoutMode::Classic
    }
}

impl SteamLayoutMode {
    pub fn slug(self) -> &'static str {
        match self {
            SteamLayoutMode::Classic => "classic",
            SteamLayoutMode::Showcase => "showcase",
            SteamLayoutMode::Compact => "compact",
            SteamLayoutMode::Shelf => "shelf",
        }
    }

    pub fn from_slug(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "showcase" | "vitrine" | "bigpicture" => SteamLayoutMode::Showcase,
            "compact" | "compacto" => SteamLayoutMode::Compact,
            "shelf" | "estante" => SteamLayoutMode::Shelf,
            _ => SteamLayoutMode::Classic,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            SteamLayoutMode::Classic => "Steam Clássico",
            SteamLayoutMode::Showcase => "Vitrine / Big Picture",
            SteamLayoutMode::Compact => "Compacto Hacker",
            SteamLayoutMode::Shelf => "Estante Fullscreen",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SteamLayoutMode::Classic => "Barra lateral de jogos + Hero detalhado, notícias, conquistas e Proton.",
            SteamLayoutMode::Showcase => "Estilo console / Big Picture com capas grandes em destaque e barra lateral recolhida.",
            SteamLayoutMode::Compact => "Máxima densidade de informação, lista lateral enxuta e espaçamentos curtos.",
            SteamLayoutMode::Shelf => "Foco total na grade vertical de capas em tela cheia com busca e coleções no topo.",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomGameArt {
    pub hero_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
}

fn default_card_scale() -> u32 {
    100
}
fn default_surface_opacity() -> u32 {
    86
}
fn default_true() -> bool {
    true
}

fn default_material() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SteamAppearanceConfig {
    pub layout: SteamLayoutMode,
    #[serde(default = "default_material")]
    pub material: String,
    #[serde(default = "default_card_scale")]
    pub card_scale: u32,
    #[serde(default = "default_surface_opacity")]
    pub surface_opacity: u32,
    #[serde(default = "default_true")]
    pub accent_glow: bool,
    #[serde(default = "default_true")]
    pub show_protondb: bool,
    #[serde(default = "default_true")]
    pub show_live_players: bool,
    #[serde(default = "default_true")]
    pub show_news_panel: bool,
    #[serde(default = "default_true")]
    pub show_achievements_panel: bool,
}

impl Default for SteamAppearanceConfig {
    fn default() -> Self {
        Self {
            layout: SteamLayoutMode::Classic,
            material: "auto".to_string(),
            card_scale: 100,
            surface_opacity: 86,
            accent_glow: true,
            show_protondb: true,
            show_live_players: true,
            show_news_panel: true,
            show_achievements_panel: true,
        }
    }
}

impl SteamAppearanceConfig {
    /// Pulls shared Soberano Studio (`soberano-theme-rs`) cache overrides if present.
    pub fn sync_from_shared_cache(&mut self) -> bool {
        let mut changed = false;
        if let Some(l) = soberano_theme_style::read_steam_layout_setting() {
            let parsed = SteamLayoutMode::from_slug(&l);
            if self.layout != parsed {
                self.layout = parsed;
                changed = true;
            }
        }
        if let Some(m) = soberano_theme_style::read_steam_material_setting() {
            if self.material != m {
                self.material = m;
                changed = true;
            }
        }
        if let Some(sc) = soberano_theme_style::read_steam_scale_setting() {
            if self.card_scale != sc {
                self.card_scale = sc;
                changed = true;
            }
        }
        if let Some(op) = soberano_theme_style::read_steam_opacity_setting() {
            if self.surface_opacity != op {
                self.surface_opacity = op;
                changed = true;
            }
        }
        changed
    }

    /// Writes appearance choices into the shared `~/.cache/soberano_steam_*.txt` bridge
    /// so `soberano-theme-rs` stays 100% synchronized.
    pub fn sync_to_shared_cache(&self) {
        let _ = soberano_theme_style::write_steam_layout_setting(self.layout.slug());
        let _ = soberano_theme_style::write_steam_material_setting(&self.material);
        let _ = soberano_theme_style::write_steam_scale_setting(self.card_scale);
        let _ = soberano_theme_style::write_steam_opacity_setting(self.surface_opacity);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PerGameConfig {
    pub favorite: bool,
    pub launch_mode: LaunchModePref,
    pub proton_id: String,
    pub mangohud: bool,
    pub proton_wayland: bool,
    pub gamescope: bool,
    pub gamemode: bool,
    #[serde(default = "default_true")]
    pub low_latency: bool,
    pub custom_args: String,
    pub custom_env: String,
}

impl Default for PerGameConfig {
    fn default() -> Self {
        Self {
            favorite: false,
            launch_mode: LaunchModePref::Auto,
            proton_id: String::new(),
            mangohud: false,
            proton_wayland: false,
            gamescope: false,
            gamemode: false,
            low_latency: true,
            custom_args: String::new(),
            custom_env: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SoberanoSteamConfig {
    pub default_proton_id: String,
    pub extra_libraries: Vec<PathBuf>,
    pub games: BTreeMap<u32, PerGameConfig>,
    pub wishlist: Vec<u32>,
    pub collections: BTreeMap<String, Vec<u32>>,
    pub custom_art: BTreeMap<u32, CustomGameArt>,
    pub appearance: SteamAppearanceConfig,
    #[serde(default = "default_true")]
    pub auto_shutdown_steam_bridge: bool,
}

impl Default for SoberanoSteamConfig {
    fn default() -> Self {
        Self {
            default_proton_id: String::new(),
            extra_libraries: Vec::new(),
            games: BTreeMap::new(),
            wishlist: Vec::new(),
            collections: BTreeMap::new(),
            custom_art: BTreeMap::new(),
            appearance: SteamAppearanceConfig::default(),
            auto_shutdown_steam_bridge: true,
        }
    }
}

impl SoberanoSteamConfig {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        base.join("soberano").join("steam-games.toml")
    }

    pub fn custom_art_dir() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = base.join("soberano").join("steam").join("custom-art");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn load() -> Self {
        let mut cfg: Self = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        cfg.appearance.sync_from_shared_cache();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        self.appearance.sync_to_shared_cache();
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
        }
        let raw = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, raw).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    pub fn game_cfg(&self, app_id: u32) -> PerGameConfig {
        self.games.get(&app_id).cloned().unwrap_or_default()
    }

    pub fn is_wishlisted(&self, app_id: u32) -> bool {
        self.wishlist.contains(&app_id)
    }

    pub fn toggle_wishlist(&mut self, app_id: u32) -> bool {
        if let Some(pos) = self.wishlist.iter().position(|&id| id == app_id) {
            self.wishlist.remove(pos);
            false
        } else {
            self.wishlist.insert(0, app_id);
            true
        }
    }

    pub fn toggle_collection_member(&mut self, name: &str, app_id: u32) -> bool {
        let entry = self.collections.entry(name.to_string()).or_default();
        if let Some(pos) = entry.iter().position(|&id| id == app_id) {
            entry.remove(pos);
            false
        } else {
            entry.push(app_id);
            true
        }
    }

    #[allow(dead_code)]
    pub fn collections_for_app(&self, app_id: u32) -> Vec<String> {
        self.collections
            .iter()
            .filter(|(_, ids)| ids.contains(&app_id))
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn import_custom_art(
        &mut self,
        app_id: u32,
        is_hero: bool,
        src: &Path,
    ) -> Result<PathBuf, String> {
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
            .unwrap_or("jpg");
        let kind = if is_hero { "hero" } else { "cover" };
        let dst = Self::custom_art_dir().join(format!("{app_id}_{kind}.{ext}"));
        fs::copy(src, &dst).map_err(|e| format!("Falha copiando arte: {e}"))?;
        let slot = self.custom_art.entry(app_id).or_default();
        if is_hero {
            slot.hero_path = Some(dst.clone());
        } else {
            slot.cover_path = Some(dst.clone());
        }
        Ok(dst)
    }

    pub fn custom_hero_for(&self, app_id: u32) -> Option<PathBuf> {
        self.custom_art
            .get(&app_id)
            .and_then(|a| a.hero_path.as_ref())
            .filter(|p| p.is_file())
            .cloned()
    }

    pub fn custom_cover_for(&self, app_id: u32) -> Option<PathBuf> {
        self.custom_art
            .get(&app_id)
            .and_then(|a| a.cover_path.as_ref())
            .filter(|p| p.is_file())
            .cloned()
    }
}

#[derive(Debug, Clone)]
pub struct LocalSteamEnvironment {
    pub steam_root: Option<PathBuf>,
    pub libraries: Vec<SteamLibraryDrive>,
    pub games: Vec<GameEntry>,
    pub accounts: Vec<LocalAccountInfo>,
    pub protons: Vec<ProtonTool>,
    pub runtimes: Vec<SteamRuntimeInfo>,
    pub wrappers: SystemWrappers,
    pub app_catalog: HashMap<u32, AppCacheMeta>,
    pub package_apps: HashMap<u32, Vec<u32>>,
}

pub fn find_steam_root() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("STEAM_ROOT") {
        let pb = PathBuf::from(p);
        if pb.join("steamapps").is_dir() {
            return Some(pb);
        }
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    for cand in [
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ] {
        if cand.join("steamapps").is_dir() {
            return Some(fs::canonicalize(&cand).unwrap_or(cand));
        }
    }
    None
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn detect_wrappers() -> SystemWrappers {
    SystemWrappers {
        steam_bin: find_in_path("steam"),
        mangohud: find_in_path("mangohud"),
        gamescope: find_in_path("gamescope"),
        gamemoderun: find_in_path("gamemoderun"),
        umu_run: find_in_path("umu-run"),
        wine: find_in_path("wine"),
    }
}

pub fn statvfs_space(path: &Path) -> (u64, u64) {
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc != 0 {
        return (0, 0);
    }
    let frsize = stat.f_frsize as u64;
    let total = (stat.f_blocks as u64).saturating_mul(frsize);
    let free = (stat.f_bavail as u64).saturating_mul(frsize);
    (total, free)
}

fn discover_library_roots(steam_root: Option<&Path>, extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut push_unique = |p: PathBuf| {
        if !p.join("steamapps").is_dir() {
            return;
        }
        let canon = fs::canonicalize(&p).unwrap_or(p);
        if seen.insert(canon.clone()) {
            roots.push(canon);
        }
    };

    if let Some(root) = steam_root {
        push_unique(root.to_path_buf());
        for rel in ["config/libraryfolders.vdf", "steamapps/libraryfolders.vdf"] {
            let vdf_path = root.join(rel);
            if let Ok(doc) = vdf::parse_file(&vdf_path) {
                if let Some(lf) = doc.get_obj("libraryfolders") {
                    for (_, v) in &lf.entries {
                        let p = v.as_str().or_else(|| v.as_obj().and_then(|o| o.get_str("path")));
                        if let Some(p_str) = p {
                            push_unique(PathBuf::from(p_str));
                        }
                    }
                }
            }
        }
    }
    for e in extra {
        push_unique(e.clone());
    }
    roots
}

fn read_local_accounts(steam_root: &Path) -> Vec<LocalAccountInfo> {
    let path = steam_root.join("config/loginusers.vdf");
    let Ok(doc) = vdf::parse_file(&path) else {
        return Vec::new();
    };
    let Some(users) = doc.get_obj("users") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (sid_str, val) in &users.entries {
        let Ok(steam_id) = sid_str.parse::<u64>() else {
            continue;
        };
        let Some(u) = val.as_obj() else { continue };
        out.push(LocalAccountInfo {
            steam_id,
            account_name: u.get_str("AccountName").unwrap_or("").to_string(),
            persona_name: u.get_str("PersonaName").unwrap_or("").to_string(),
            most_recent: u.get_str("MostRecent") == Some("1"),
            timestamp: u.get_u64("Timestamp").unwrap_or(0),
        });
    }
    out.sort_by(|a, b| {
        b.most_recent
            .cmp(&a.most_recent)
            .then_with(|| b.timestamp.cmp(&a.timestamp))
    });
    out
}

// ============================================================================
// Valve Binary VDF Parser (`appcache/appinfo.vdf` & `appcache/packageinfo.vdf`)
// ============================================================================

fn read_u32_le(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let slice = buf.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn read_u64_le(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let slice = buf.get(*pos..*pos + 8)?;
    *pos += 8;
    Some(u64::from_le_bytes(slice.try_into().ok()?))
}

fn read_cstr_lossy(buf: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    let rel = buf.get(start..)?.iter().position(|&b| b == 0)?;
    let s = String::from_utf8_lossy(&buf[start..start + rel]).into_owned();
    *pos = start + rel + 1;
    Some(s)
}

fn read_bvdf_key<'a>(buf: &[u8], pos: &mut usize, strtab: Option<&'a [String]>) -> Option<String> {
    if let Some(tbl) = strtab {
        let idx = read_u32_le(buf, pos)? as usize;
        Some(tbl.get(idx).cloned().unwrap_or_default())
    } else {
        read_cstr_lossy(buf, pos)
    }
}

/// Fast zero-allocation extractor for `common/{name,type,oslist}` inside an `appinfo.vdf` binary VDF record.
fn extract_appinfo_common(
    buf: &[u8],
    pos: &mut usize,
    strtab: Option<&[String]>,
    in_common: bool,
    depth: usize,
    meta: &mut AppCacheMeta,
) -> Option<()> {
    if depth > 12 {
        return None;
    }
    while *pos < buf.len() {
        let ty = *buf.get(*pos)?;
        *pos += 1;
        if ty == 0x08 {
            return Some(());
        }
        let key = read_bvdf_key(buf, pos, strtab)?;
        match ty {
            0x00 => {
                let enter_common = in_common || key.eq_ignore_ascii_case("common");
                extract_appinfo_common(buf, pos, strtab, enter_common, depth + 1, meta)?;
            }
            0x01 | 0x05 => {
                let val = read_cstr_lossy(buf, pos)?;
                if in_common {
                    if key.eq_ignore_ascii_case("name") && meta.name.is_empty() {
                        meta.name = val;
                    } else if key.eq_ignore_ascii_case("type") && meta.app_type.is_empty() {
                        meta.app_type = val.to_ascii_lowercase();
                    } else if key.eq_ignore_ascii_case("oslist") && meta.oslist.is_empty() {
                        meta.oslist = val.to_ascii_lowercase();
                    }
                }
            }
            0x02 | 0x03 | 0x04 | 0x06 => {
                if *pos + 4 > buf.len() {
                    return None;
                }
                *pos += 4;
            }
            0x07 => {
                if *pos + 8 > buf.len() {
                    return None;
                }
                *pos += 8;
            }
            _ => return None,
        }
    }
    Some(())
}

/// Fast extractor for `appids/{0..N}` inside a `packageinfo.vdf` binary VDF record.
fn extract_package_appids(
    buf: &[u8],
    pos: &mut usize,
    in_appids: bool,
    depth: usize,
    out: &mut Vec<u32>,
) -> Option<()> {
    if depth > 10 {
        return None;
    }
    while *pos < buf.len() {
        let ty = *buf.get(*pos)?;
        *pos += 1;
        if ty == 0x08 {
            return Some(());
        }
        let key = read_cstr_lossy(buf, pos)?;
        match ty {
            0x00 => {
                let enter = in_appids || key.eq_ignore_ascii_case("appids");
                extract_package_appids(buf, pos, enter, depth + 1, out)?;
            }
            0x01 | 0x05 => {
                let _ = read_cstr_lossy(buf, pos)?;
            }
            0x02 | 0x04 | 0x06 => {
                let v = read_u32_le(buf, pos)?;
                if in_appids && v > 0 {
                    out.push(v);
                }
            }
            0x03 => {
                if *pos + 4 > buf.len() {
                    return None;
                }
                *pos += 4;
            }
            0x07 => {
                if *pos + 8 > buf.len() {
                    return None;
                }
                *pos += 8;
            }
            _ => return None,
        }
    }
    Some(())
}

/// Parses Steam's local `appcache/appinfo.vdf` (v39/v40/v41) in ~10 ms for instant offline names & types.
pub fn parse_appinfo_vdf_bytes(buf: &[u8]) -> HashMap<u32, AppCacheMeta> {
    let mut map = HashMap::new();
    let mut pos = 0usize;
    let Some(magic) = read_u32_le(buf, &mut pos) else { return map };
    let Some(_universe) = read_u32_le(buf, &mut pos) else { return map };

    let (strtab, records_end, rec_hdr_len): (Option<Vec<String>>, usize, usize) = match magic {
        0x0756_4429 => {
            let Some(off_u64) = read_u64_le(buf, &mut pos) else { return map };
            let off = off_u64 as usize;
            if off >= buf.len() {
                return map;
            }
            let mut sp = off;
            let Some(count) = read_u32_le(buf, &mut sp) else { return map };
            let mut tbl = Vec::with_capacity((count as usize).min(65536));
            for _ in 0..count {
                match read_cstr_lossy(buf, &mut sp) {
                    Some(s) => tbl.push(s),
                    None => break,
                }
            }
            (Some(tbl), off, 60)
        }
        0x0756_4428 => (None, buf.len(), 60),
        0x0756_4427 => (None, buf.len(), 40),
        _ => return map,
    };

    while pos + 4 <= records_end {
        let Some(app_id) = read_u32_le(buf, &mut pos) else { break };
        if app_id == 0 {
            break;
        }
        let Some(size) = read_u32_le(buf, &mut pos) else { break };
        let rec_end = match pos.checked_add(size as usize) {
            Some(e) if e <= records_end => e,
            _ => break,
        };
        if let Some(bvdf_start) = pos.checked_add(rec_hdr_len) {
            if bvdf_start < rec_end {
                let mut rp = bvdf_start;
                let mut meta = AppCacheMeta {
                    name: String::new(),
                    app_type: String::new(),
                    oslist: String::new(),
                };
                if extract_appinfo_common(&buf[..rec_end], &mut rp, strtab.as_deref(), false, 0, &mut meta).is_some()
                    && !meta.name.is_empty()
                {
                    map.insert(app_id, meta);
                }
            }
        }
        pos = rec_end;
    }
    map
}

/// Parses Steam's local `appcache/packageinfo.vdf` (v39/v40) mapping `package_id -> Vec<app_id>`.
pub fn parse_packageinfo_vdf_bytes(buf: &[u8]) -> HashMap<u32, Vec<u32>> {
    let mut map = HashMap::new();
    let mut pos = 0usize;
    let Some(magic) = read_u32_le(buf, &mut pos) else { return map };
    let Some(_universe) = read_u32_le(buf, &mut pos) else { return map };
    let hdr_len = match magic {
        0x0656_5528 => 32usize, // sha1(20) + change_number(4) + pics_token(8)
        0x0656_5527 => 24usize, // sha1(20) + change_number(4)
        _ => return map,
    };
    while pos + 4 <= buf.len() {
        let Some(pkg_id) = read_u32_le(buf, &mut pos) else { break };
        if pkg_id == 0xFFFF_FFFF {
            break;
        }
        if pos + hdr_len > buf.len() {
            break;
        }
        pos += hdr_len;
        let mut app_ids = Vec::new();
        if extract_package_appids(buf, &mut pos, false, 0, &mut app_ids).is_none() {
            break;
        }
        if !app_ids.is_empty() {
            map.insert(pkg_id, app_ids);
        }
    }
    map
}

fn read_librarycache_appids(steam_root: &Path, steam_id: u64) -> HashSet<u32> {
    let account_id = (steam_id & 0xFFFF_FFFF) as u32;
    let dir = steam_root
        .join("userdata")
        .join(account_id.to_string())
        .join("config/librarycache");
    let mut ids = HashSet::new();
    let Ok(rd) = fs::read_dir(dir) else { return ids };
    for ent in rd.flatten() {
        let fname = ent.file_name().to_string_lossy().into_owned();
        if let Some(stem) = fname.strip_suffix(".json") {
            if let Ok(aid) = stem.parse::<u32>() {
                if aid > 0 {
                    ids.insert(aid);
                }
            }
        }
    }
    ids
}

pub fn platform_from_oslist(oslist: &str) -> DetectedPlatform {
    if oslist.contains("linux") {
        DetectedPlatform::LinuxNative
    } else if oslist.contains("windows") || oslist.is_empty() {
        DetectedPlatform::WindowsProton
    } else {
        DetectedPlatform::Unknown
    }
}

pub fn is_tool_or_runtime_app(app_id: u32, name: &str, app_type: &str) -> bool {
    if TOOL_APP_IDS.contains(&app_id) {
        return true;
    }
    if !app_type.is_empty() && app_type != "game" {
        return true;
    }
    name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks Common")
}

fn read_local_playtime(steam_root: &Path, steam_id: u64) -> HashMap<u32, (u32, u32)> {
    let account_id = (steam_id & 0xFFFF_FFFF) as u32;
    let path = steam_root
        .join("userdata")
        .join(account_id.to_string())
        .join("config/localconfig.vdf");
    let Ok(doc) = vdf::parse_file(&path) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    let apps = doc
        .get_obj("UserLocalConfigStore")
        .and_then(|o| o.get_obj("Software"))
        .and_then(|o| o.get_obj("Valve"))
        .and_then(|o| o.get_obj("Steam"))
        .and_then(|o| o.get_obj("apps"));
    if let Some(apps_obj) = apps {
        for (aid_s, val) in &apps_obj.entries {
            let Ok(aid) = aid_s.parse::<u32>() else { continue };
            let Some(ao) = val.as_obj() else { continue };
            let pt = ao.get_u32("Playtime").unwrap_or(0);
            let lp = ao.get_u32("LastPlayed").unwrap_or(0);
            map.insert(aid, (pt, lp));
        }
    }
    map
}

pub fn read_local_cloud_files(steam_root: &Path, steam_id: u64, app_id: u32) -> Vec<LocalCloudEntry> {
    let account_id = (steam_id & 0xFFFF_FFFF) as u32;
    let path = steam_root
        .join("userdata")
        .join(account_id.to_string())
        .join(app_id.to_string())
        .join("remotecache.vdf");
    let Ok(doc) = vdf::parse_file(&path) else {
        return Vec::new();
    };
    let Some(root) = doc.get_obj(&app_id.to_string()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (fname, val) in &root.entries {
        let Some(fo) = val.as_obj() else { continue };
        out.push(LocalCloudEntry {
            filename: fname.clone(),
            size: fo.get_u64("size").unwrap_or(0),
            timestamp: fo.get_u64("timestamp").unwrap_or(0),
            sync_state: fo.get_u32("syncstate").unwrap_or(0),
        });
    }
    out
}

fn discover_protons_and_runtimes(
    steam_root: Option<&Path>,
    libs: &[PathBuf],
) -> (Vec<ProtonTool>, Vec<SteamRuntimeInfo>) {
    let mut protons = Vec::new();
    let mut runtimes = Vec::new();
    let mut seen_p = HashSet::new();
    let mut seen_r = HashSet::new();

    // Custom compatibility tools first (Proton-CachyOS, GE-Proton, etc.)
    let mut compat_dirs = Vec::new();
    if let Some(sr) = steam_root {
        compat_dirs.push(sr.join("compatibilitytools.d"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        compat_dirs.push(home.join(".steam/root/compatibilitytools.d"));
        compat_dirs.push(PathBuf::from("/usr/share/steam/compatibilitytools.d"));
    }
    for cdir in compat_dirs {
        if let Ok(rd) = fs::read_dir(&cdir) {
            for ent in rd.flatten() {
                let p = ent.path();
                let script = p.join("proton");
                if script.is_file() {
                    let canon = fs::canonicalize(&script).unwrap_or(script);
                    if seen_p.insert(canon.clone()) {
                        let name = ent.file_name().to_string_lossy().into_owned();
                        protons.push(ProtonTool {
                            id: format!("custom:{name}"),
                            name,
                            proton_script: canon,
                            is_custom: true,
                        });
                    }
                }
            }
        }
    }

    // Official Protons & SteamLinuxRuntimes in all library steamapps/common dirs
    for lib in libs {
        let common = lib.join("steamapps/common");
        let Ok(rd) = fs::read_dir(&common) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() {
                continue;
            }
            let name = ent.file_name().to_string_lossy().into_owned();
            let proton_sh = p.join("proton");
            if proton_sh.is_file() {
                let canon = fs::canonicalize(&proton_sh).unwrap_or(proton_sh);
                if seen_p.insert(canon.clone()) {
                    protons.push(ProtonTool {
                        id: format!("steam:{name}"),
                        name: name.clone(),
                        proton_script: canon,
                        is_custom: false,
                    });
                }
            }
            let entry_pt = p.join("_v2-entry-point");
            if entry_pt.is_file() {
                let canon = fs::canonicalize(&entry_pt).unwrap_or(entry_pt);
                if seen_r.insert(canon.clone()) {
                    runtimes.push(SteamRuntimeInfo {
                        name,
                        entry_point: canon,
                    });
                }
            }
        }
    }

    // Prefer Proton-CachyOS / GE / Experimental / newest numeric version first
    protons.sort_by(|a, b| b.is_custom.cmp(&a.is_custom).then_with(|| b.name.cmp(&a.name)));
    // Prefer sniper > 4 > soldier
    runtimes.sort_by_key(|r| {
        if r.name.contains("sniper") {
            0
        } else if r.name.contains("_4") {
            1
        } else if r.name.contains("soldier") {
            2
        } else {
            3
        }
    });
    (protons, runtimes)
}

/// Inspects an installed game's directory (bounded <= 450 entries, depth <= 6) to detect ELF vs
/// Windows PE, EasyAntiCheat / BattlEye binaries, Steamworks `steam_api` libraries, and Valve
/// SteamStub `.bind` PE sections in <5 ms.
pub fn inspect_install_dir(
    dir: &Path,
) -> (DetectedPlatform, Option<String>, bool, bool, Option<PathBuf>) {
    let mut has_elf = false;
    let mut has_pe = false;
    let mut anti_cheat: Option<String> = None;
    let mut has_steam_drm = false;
    let mut has_steam_api = false;
    let mut best_elf: Option<(u64, PathBuf)> = None;
    let mut best_pe: Option<(u64, PathBuf)> = None;
    let mut budget: usize = 450;

    #[allow(clippy::too_many_arguments)]
    fn visit(
        cur: &Path,
        depth: usize,
        budget: &mut usize,
        has_elf: &mut bool,
        has_pe: &mut bool,
        anti_cheat: &mut Option<String>,
        has_steam_drm: &mut bool,
        has_steam_api: &mut bool,
        best_elf: &mut Option<(u64, PathBuf)>,
        best_pe: &mut Option<(u64, PathBuf)>,
    ) {
        if depth > 6 || *budget == 0 {
            return;
        }
        let Ok(rd) = fs::read_dir(cur) else { return };
        for ent in rd.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("easyanticheat") || name == "start_protected_game.exe" {
                *anti_cheat = Some("Easy Anti-Cheat".to_string());
            } else if name.contains("battleye")
                || name == "beclient_x64.dll"
                || name == "beservice.exe"
                || name == "grb_be.exe"
            {
                *anti_cheat = Some("BattlEye".to_string());
            } else if matches!(
                name.as_str(),
                "steam_api64.dll" | "steam_api.dll" | "libsteam_api.so" | "libsteam_api64.so"
            ) {
                *has_steam_api = true;
            }
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_dir() {
                if !matches!(
                    name.as_str(),
                    "redist"
                        | "_commonredist"
                        | "directx"
                        | "vcredist"
                        | "bundle"
                        | "bundles"
                        | "assets"
                        | "data"
                        | "content"
                        | "movies"
                        | "videos"
                        | "textures"
                        | "audio"
                        | "sound"
                        | "sounds"
                        | "maps"
                        | "levels"
                        | "locales"
                        | "localization"
                        | "projects"
                        | "workshop"
                        | "shader"
                        | "shaders"
                        | "streamingassets"
                        | "paks"
                        | "managed"
                        | "resources"
                        | "il2cpp_data"
                        | "mono"
                        | "monobleedingedge"
                ) {
                    visit(
                        &p,
                        depth + 1,
                        budget,
                        has_elf,
                        has_pe,
                        anti_cheat,
                        has_steam_drm,
                        has_steam_api,
                        best_elf,
                        best_pe,
                    );
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            if name.ends_with(".exe")
                && !name.contains("unins")
                && !name.contains("crash")
                && !name.contains("redist")
                && !name.contains("dxsetup")
                && !name.contains("vc_redist")
            {
                let Ok(meta) = ent.metadata() else { continue };
                let sz = meta.len();
                if sz < 64 {
                    continue;
                }
                if let Ok(mut f) = fs::File::open(&p) {
                    let mut hdr = [0u8; 4096];
                    if let Ok(n) = f.read(&mut hdr) {
                        if n >= 2 && &hdr[..2] == b"MZ" {
                            *has_pe = true;
                            if hdr[..n].windows(5).any(|w| w == b".bind") {
                                *has_steam_drm = true;
                            }
                            if best_pe.as_ref().map(|(b, _)| sz > *b).unwrap_or(true) {
                                *best_pe = Some((sz, p.clone()));
                            }
                        }
                    }
                }
            } else if (name.ends_with(".x86_64") || !name.contains('.'))
                && !name.ends_with(".so")
                && !name.contains("crash")
            {
                let Ok(meta) = ent.metadata() else { continue };
                let sz = meta.len();
                if sz < 64 || (meta.permissions().mode() & 0o111) == 0 {
                    continue;
                }
                if let Ok(mut f) = fs::File::open(&p) {
                    let mut magic = [0u8; 4];
                    if f.read_exact(&mut magic).is_ok() && &magic == b"\x7fELF" {
                        *has_elf = true;
                        if best_elf.as_ref().map(|(b, _)| sz > *b).unwrap_or(true) {
                            *best_elf = Some((sz, p.clone()));
                        }
                    }
                }
            }
        }
    }

    if dir.is_dir() {
        visit(
            dir,
            0,
            &mut budget,
            &mut has_elf,
            &mut has_pe,
            &mut anti_cheat,
            &mut has_steam_drm,
            &mut has_steam_api,
            &mut best_elf,
            &mut best_pe,
        );
    }

    if has_elf && !has_pe {
        (
            DetectedPlatform::LinuxNative,
            anti_cheat,
            has_steam_drm,
            has_steam_api,
            best_elf.map(|(_, p)| p),
        )
    } else if has_pe {
        (
            DetectedPlatform::WindowsProton,
            anti_cheat,
            has_steam_drm,
            has_steam_api,
            best_pe.map(|(_, p)| p),
        )
    } else if has_elf {
        (
            DetectedPlatform::LinuxNative,
            anti_cheat,
            has_steam_drm,
            has_steam_api,
            best_elf.map(|(_, p)| p),
        )
    } else {
        (
            DetectedPlatform::Unknown,
            anti_cheat,
            has_steam_drm,
            has_steam_api,
            None,
        )
    }
}

pub fn scan_local_environment(cfg: &SoberanoSteamConfig) -> LocalSteamEnvironment {
    let steam_root = find_steam_root();
    let lib_roots = discover_library_roots(steam_root.as_deref(), &cfg.extra_libraries);
    let accounts = steam_root
        .as_deref()
        .map(read_local_accounts)
        .unwrap_or_default();
    let saved_sid = crate::cm::load_saved_session().map(|s| s.steam_id).unwrap_or(0);
    let active_sid = if saved_sid > 0 {
        saved_sid
    } else {
        accounts.first().map(|a| a.steam_id).unwrap_or(0)
    };
    let playtime_map = steam_root
        .as_deref()
        .filter(|_| active_sid > 0)
        .map(|sr| read_local_playtime(sr, active_sid))
        .unwrap_or_default();
    let app_catalog = steam_root
        .as_deref()
        .and_then(|sr| fs::read(sr.join("appcache/appinfo.vdf")).ok())
        .map(|b| parse_appinfo_vdf_bytes(&b))
        .unwrap_or_default();
    let package_apps = steam_root
        .as_deref()
        .and_then(|sr| fs::read(sr.join("appcache/packageinfo.vdf")).ok())
        .map(|b| parse_packageinfo_vdf_bytes(&b))
        .unwrap_or_default();

    let (protons, runtimes) = discover_protons_and_runtimes(steam_root.as_deref(), &lib_roots);
    let wrappers = detect_wrappers();

    let mut libraries = Vec::new();
    let mut games = Vec::new();
    let mut seen_apps = HashSet::new();

    for root in &lib_roots {
        let (total_bytes, free_bytes) = statvfs_space(root);
        let steamapps = root.join("steamapps");
        let mut count = 0usize;
        let mut used = 0u64;

        if let Ok(rd) = fs::read_dir(&steamapps) {
            for ent in rd.flatten() {
                let fname = ent.file_name().to_string_lossy().into_owned();
                if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                    continue;
                }
                let Ok(doc) = vdf::parse_file(&ent.path()) else {
                    continue;
                };
                let Some(st) = doc.get_obj("AppState") else {
                    continue;
                };
                let Some(app_id) = st.get_u32("appid") else {
                    continue;
                };
                if !seen_apps.insert(app_id) {
                    continue;
                }
                let name = st
                    .get_str("name")
                    .unwrap_or("Steam App")
                    .to_string();
                let installdir_rel = st.get_str("installdir").unwrap_or("");
                let install_dir = if installdir_rel.is_empty() {
                    None
                } else {
                    Some(steamapps.join("common").join(installdir_rel))
                };
                let size_on_disk = st.get_u64("SizeOnDisk").unwrap_or(0);
                let build_id = st.get_u32("buildid").unwrap_or(0);
                let last_updated = st.get_u32("LastUpdated").unwrap_or(0);
                let mut last_played = st.get_u32("LastPlayed").unwrap_or(0);
                let mut playtime_minutes = 0u32;
                if let Some(&(pt, lp)) = playtime_map.get(&app_id) {
                    playtime_minutes = pt;
                    if lp > last_played {
                        last_played = lp;
                    }
                }
                let mut installed_depots = Vec::new();
                if let Some(dep_obj) = st.get_obj("InstalledDepots") {
                    for (dk, dv) in &dep_obj.entries {
                        if let (Ok(did), Some(gid)) =
                            (dk.parse::<u32>(), dv.as_obj().and_then(|o| o.get_u64("manifest")))
                        {
                            installed_depots.push((did, gid));
                        }
                    }
                }

                let is_runtime_tool = TOOL_APP_IDS.contains(&app_id)
                    || name.starts_with("Proton ")
                    || name.starts_with("Steam Linux Runtime")
                    || name.starts_with("Steamworks Common");

                let (mut platform, anti_cheat, has_steam_drm, has_steam_api, detected_exe) =
                    install_dir
                        .as_deref()
                        .map(inspect_install_dir)
                        .unwrap_or((DetectedPlatform::Unknown, None, false, false, None));

                if st
                    .get_obj("UserConfig")
                    .and_then(|u| u.get_str("platform_override_source"))
                    == Some("windows")
                {
                    platform = DetectedPlatform::WindowsProton;
                }

                let local_cloud_files = steam_root
                    .as_deref()
                    .filter(|_| active_sid > 0)
                    .map(|sr| read_local_cloud_files(sr, active_sid, app_id).len())
                    .unwrap_or(0);

                count += 1;
                used = used.saturating_add(size_on_disk);
                games.push(GameEntry {
                    app_id,
                    name,
                    installed: true,
                    is_runtime_tool,
                    library_root: Some(root.clone()),
                    install_dir,
                    size_on_disk,
                    build_id,
                    last_updated,
                    last_played,
                    playtime_minutes,
                    installed_depots,
                    platform,
                    anti_cheat,
                    has_steam_drm,
                    has_steam_api,
                    detected_exe,
                    local_cloud_files,
                });
            }
        }

        let label = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        libraries.push(SteamLibraryDrive {
            root: root.clone(),
            label,
            total_bytes,
            free_bytes,
            game_count: count,
            used_by_games: used,
        });
    }

    // Hydrate owned-but-uninstalled games instantly from the active account's local Steam cache
    // (`localconfig.vdf` ∪ `librarycache/*.json`, resolved against `appcache/appinfo.vdf` `type == "game"`).
    if let Some(sr) = steam_root.as_deref() {
        if active_sid > 0 && !app_catalog.is_empty() {
            let mut candidate_ids: HashSet<u32> = playtime_map.keys().copied().collect();
            candidate_ids.extend(read_librarycache_appids(sr, active_sid));
            for aid in candidate_ids {
                if seen_apps.contains(&aid) {
                    continue;
                }
                let Some(meta) = app_catalog.get(&aid) else { continue };
                if is_tool_or_runtime_app(aid, &meta.name, &meta.app_type) {
                    continue;
                }
                let (pt, lp) = playtime_map.get(&aid).copied().unwrap_or((0, 0));
                // Skip Steamworks SDK test app (Spacewar 480) unless actually played
                if aid == 480 && pt == 0 {
                    continue;
                }
                seen_apps.insert(aid);
                games.push(GameEntry {
                    app_id: aid,
                    name: meta.name.clone(),
                    installed: false,
                    is_runtime_tool: false,
                    library_root: None,
                    install_dir: None,
                    size_on_disk: 0,
                    build_id: 0,
                    last_updated: 0,
                    last_played: lp,
                    playtime_minutes: pt,
                    installed_depots: Vec::new(),
                    platform: platform_from_oslist(&meta.oslist),
                    anti_cheat: None,
                    has_steam_drm: false,
                    has_steam_api: false,
                    detected_exe: None,
                    local_cloud_files: 0,
                });
            }
        }
    }

    games.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| a.is_runtime_tool.cmp(&b.is_runtime_tool))
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    LocalSteamEnvironment {
        steam_root,
        libraries,
        games,
        accounts,
        protons,
        runtimes,
        wrappers,
        app_catalog,
        package_apps,
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_playtime(mins: u32) -> String {
    if mins == 0 {
        return "Nunca jogado".to_string();
    }
    if mins < 60 {
        return format!("{mins} min");
    }
    let hrs = mins as f64 / 60.0;
    format!("{hrs:.1} h")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_binary_appinfo_v41_and_packageinfo_v40() {
        // Build synthetic appinfo.vdf v41 with string table: ["appinfo", "common", "name", "type", "oslist"]
        let mut bvdf = Vec::new();
        bvdf.push(0x00);
        bvdf.extend_from_slice(&0u32.to_le_bytes()); // "appinfo"
        bvdf.push(0x00);
        bvdf.extend_from_slice(&1u32.to_le_bytes()); // "common"
        bvdf.push(0x01);
        bvdf.extend_from_slice(&2u32.to_le_bytes()); // "name"
        bvdf.extend_from_slice(b"Hollow Knight\0");
        bvdf.push(0x01);
        bvdf.extend_from_slice(&3u32.to_le_bytes()); // "type"
        bvdf.extend_from_slice(b"Game\0");
        bvdf.push(0x01);
        bvdf.extend_from_slice(&4u32.to_le_bytes()); // "oslist"
        bvdf.extend_from_slice(b"windows,linux\0");
        bvdf.push(0x08); // end common
        bvdf.push(0x08); // end appinfo
        bvdf.push(0x08); // end root

        let rec_size = (60 + bvdf.len()) as u32;
        let strtab_offset = (16 + 8 + rec_size as usize + 4) as u64;
        let mut ai = Vec::new();
        ai.extend_from_slice(&0x0756_4429u32.to_le_bytes());
        ai.extend_from_slice(&1u32.to_le_bytes());
        ai.extend_from_slice(&strtab_offset.to_le_bytes());
        ai.extend_from_slice(&367520u32.to_le_bytes());
        ai.extend_from_slice(&rec_size.to_le_bytes());
        ai.extend_from_slice(&[0u8; 60]);
        ai.extend_from_slice(&bvdf);
        ai.extend_from_slice(&0u32.to_le_bytes()); // terminator
        assert_eq!(ai.len() as u64, strtab_offset);
        ai.extend_from_slice(&5u32.to_le_bytes());
        for s in ["appinfo", "common", "name", "type", "oslist"] {
            ai.extend_from_slice(s.as_bytes());
            ai.push(0);
        }

        let catalog = parse_appinfo_vdf_bytes(&ai);
        let hk = catalog.get(&367520).expect("Hollow Knight parsed");
        assert_eq!(hk.name, "Hollow Knight");
        assert_eq!(hk.app_type, "game");
        assert_eq!(hk.oslist, "windows,linux");

        // Build synthetic packageinfo.vdf v40
        let mut pi = Vec::new();
        pi.extend_from_slice(&0x0656_5528u32.to_le_bytes());
        pi.extend_from_slice(&1u32.to_le_bytes());
        pi.extend_from_slice(&99999u32.to_le_bytes());
        pi.extend_from_slice(&[0u8; 32]);
        pi.push(0x00);
        pi.extend_from_slice(b"99999\0");
        pi.push(0x00);
        pi.extend_from_slice(b"appids\0");
        pi.push(0x02);
        pi.extend_from_slice(b"0\0");
        pi.extend_from_slice(&367520u32.to_le_bytes());
        pi.push(0x08);
        pi.push(0x08);
        pi.push(0x08);
        pi.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());

        let pkgs = parse_packageinfo_vdf_bytes(&pi);
        assert_eq!(pkgs.get(&99999), Some(&vec![367520]));
    }

    #[test]
    fn detects_steam_api_in_nested_unity_plugins_and_recommends_bridge() {
        let base = std::env::temp_dir().join(format!(
            "soberano_steam_test_api_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let plugins = base.join("Demo_Data/Plugins/x86_64");
        fs::create_dir_all(&plugins).unwrap();
        let mut pe = vec![0u8; 128];
        pe[0] = b'M';
        pe[1] = b'Z';
        fs::write(base.join("Demo.exe"), &pe).unwrap();
        fs::write(plugins.join("steam_api64.dll"), b"stub").unwrap();

        let (plat, ac, drm, api, exe) = inspect_install_dir(&base);
        assert_eq!(plat, DetectedPlatform::WindowsProton);
        assert!(ac.is_none());
        assert!(!drm);
        assert!(api);
        assert!(exe.is_some());

        let entry = GameEntry {
            app_id: 999,
            name: "Demo".into(),
            installed: true,
            is_runtime_tool: false,
            library_root: None,
            install_dir: Some(base.clone()),
            size_on_disk: 128,
            build_id: 0,
            last_updated: 0,
            last_played: 0,
            playtime_minutes: 0,
            installed_depots: Vec::new(),
            platform: plat,
            anti_cheat: ac,
            has_steam_drm: drm,
            has_steam_api: api,
            detected_exe: exe,
            local_cloud_files: 0,
        };
        assert_eq!(entry.recommended_mode(), LaunchModePref::SteamSilentBridge);

        // Removing steam_api64.dll switches recommendation back to 0% CEF ProtonDirect
        fs::remove_file(plugins.join("steam_api64.dll")).unwrap();
        let (plat2, _, _, api2, _) = inspect_install_dir(&base);
        assert_eq!(plat2, DetectedPlatform::WindowsProton);
        assert!(!api2);
        let mut entry2 = entry;
        entry2.has_steam_api = api2;
        assert_eq!(entry2.recommended_mode(), LaunchModePref::ProtonDirect);
        let _ = fs::remove_dir_all(&base);
    }
}
