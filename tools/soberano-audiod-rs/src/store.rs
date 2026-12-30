// language: Rust, file: src/store.rs, target: soberano-audiod-rs
// XDG paths, TOML config/scene loading and atomic state persistence.

use crate::model::{builtin_default_scene, validate_config, validate_scene, Config, Scene};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, DirBuilder, File};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub scenes_dir: PathBuf,
    pub state_dir: PathBuf,
    pub state_file: PathBuf,
    pub socket_file: PathBuf,
}

pub fn runtime_dir_from_env() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/soberano-audiod-{uid}"))
}

impl Paths {
    pub fn from_env() -> Self {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let config_home = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let state_home = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/state"));
        let runtime_dir = runtime_dir_from_env();
        Self::with_roots(
            config_home.join("soberano/audio"),
            state_home.join("soberano/audio"),
            runtime_dir,
        )
    }

    pub fn with_roots(config_dir: PathBuf, state_dir: PathBuf, runtime_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            scenes_dir: config_dir.join("scenes"),
            config_dir,
            state_file: state_dir.join("state.json"),
            state_dir,
            socket_file: runtime_dir.join("soberano-audiod.sock"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SavedChannelState {
    pub volume: f32,
    pub mute: bool,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StateFile {
    #[serde(default)]
    pub active_scene: Option<String>,
    #[serde(default)]
    pub last_hardware_sink: Option<String>,
    /// Runtime channel state (volume/mute/target) applied on top of the active scene at start.
    #[serde(default)]
    pub channels: BTreeMap<String, SavedChannelState>,
    /// Manual per-app routing overrides (key = `app_identity`; value = channel id or "default").
    #[serde(default)]
    pub app_overrides: BTreeMap<String, String>,
    /// Last channel an app was routed to (used when `general.remember_last_channel = true`).
    #[serde(default)]
    pub app_last_channel: BTreeMap<String, String>,
}

/// Write via a sibling temp file + fsync + rename so readers never see a partial file.
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("path {} has no parent", path.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("create dir {}", parent.display()))?;
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{}.tmp.{}.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        std::process::id(),
        seq
    ));
    let write_result = (|| -> Result<()> {
        let mut f = File::create(&tmp)
            .with_context(|| format!("create temp file {}", tmp.display()))?;
        f.write_all(data)
            .with_context(|| format!("write temp file {}", tmp.display()))?;
        f.sync_all()
            .with_context(|| format!("fsync temp file {}", tmp.display()))?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("rename {} -> {}", tmp.display(), path.display()));
    }
    // Best-effort directory fsync so the rename survives power loss.
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub fn load_config(path: &Path) -> Result<Config> {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let cfg: Config =
                toml::from_str(&raw).with_context(|| format!("parse config {}", path.display()))?;
            validate_config(&cfg).map_err(|e| anyhow!("invalid config {}: {e}", path.display()))?;
            Ok(cfg)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("read config {}", path.display())),
    }
}

pub fn save_config(path: &Path, cfg: &Config) -> Result<()> {
    validate_config(cfg).map_err(|e| anyhow!("invalid config: {e}"))?;
    let raw = toml::to_string_pretty(cfg).context("serialize config")?;
    atomic_write(path, raw.as_bytes())
}

pub fn load_scene_file(path: &Path) -> Result<Scene> {
    let raw = fs::read_to_string(path).with_context(|| format!("read scene {}", path.display()))?;
    let scene: Scene =
        toml::from_str(&raw).with_context(|| format!("parse scene {}", path.display()))?;
    validate_scene(&scene).map_err(|e| anyhow!("invalid scene {}: {e}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("scene path {} has no stem", path.display()))?;
    if scene.id != stem {
        return Err(anyhow!(
            "scene {} declares id {:?} but file stem is {:?}",
            path.display(),
            scene.id,
            stem
        ));
    }
    Ok(scene)
}

pub fn save_scene_file(path: &Path, scene: &Scene) -> Result<()> {
    validate_scene(scene).map_err(|e| anyhow!("invalid scene: {e}"))?;
    let raw = toml::to_string_pretty(scene).context("serialize scene")?;
    atomic_write(path, raw.as_bytes())
}

pub fn scene_path(scenes_dir: &Path, id: &str) -> PathBuf {
    scenes_dir.join(format!("{id}.toml"))
}

pub fn load_scenes(scenes_dir: &Path) -> Result<BTreeMap<String, Scene>> {
    let mut out = BTreeMap::new();
    let entries = match fs::read_dir(scenes_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => {
            return Err(e).with_context(|| format!("read scenes dir {}", scenes_dir.display()))
        }
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let scene = load_scene_file(&path)?;
        out.insert(scene.id.clone(), scene);
    }
    Ok(out)
}

/// Load scenes, seeding `default.toml` from the built-in scene when the directory is empty.
pub fn ensure_scenes(scenes_dir: &Path) -> Result<BTreeMap<String, Scene>> {
    fs::create_dir_all(scenes_dir)
        .with_context(|| format!("create scenes dir {}", scenes_dir.display()))?;
    let mut scenes = load_scenes(scenes_dir)?;
    if scenes.is_empty() {
        let scene = builtin_default_scene();
        save_scene_file(&scene_path(scenes_dir, &scene.id), &scene)?;
        scenes.insert(scene.id.clone(), scene);
    }
    Ok(scenes)
}

pub fn load_state(path: &Path) -> StateFile {
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<StateFile>(&raw) {
            Ok(state) => state,
            Err(e) => {
                log::warn!(
                    "corrupt state JSON in {}: {e}; preserving backup and resetting to defaults",
                    path.display()
                );
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let backup = path.with_extension(format!("json.corrupt.{ts}"));
                if let Err(be) = fs::copy(path, &backup) {
                    log::warn!("failed to preserve corrupt state backup {}: {be}", backup.display());
                }
                StateFile::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => StateFile::default(),
        Err(e) => {
            log::warn!(
                "failed to read state file {}: {e}; continuing with defaults",
                path.display()
            );
            StateFile::default()
        }
    }
}

pub fn save_state(path: &Path, state: &StateFile) -> Result<()> {
    let raw = serde_json::to_vec_pretty(state).context("serialize state")?;
    atomic_write(path, &raw)
}

/// Create the runtime socket path's parent with strict 0700 permissions and owner verification.
pub fn prepare_socket_dir(socket: &Path) -> Result<()> {
    let Some(parent) = socket.parent() else {
        return Err(anyhow!("socket path {} has no parent", socket.display()));
    };
    if parent == Path::new("/tmp") || parent == Path::new("/") {
        return Err(anyhow!(
            "refusing to place audio socket directly in shared directory {}",
            parent.display()
        ));
    }
    let euid = unsafe { libc::geteuid() };
    let dedicated_fallback = PathBuf::from(format!("/tmp/soberano-audiod-{euid}"));
    match fs::symlink_metadata(parent) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(anyhow!(
                    "runtime socket dir {} must be a real directory (not symlink)",
                    parent.display()
                ));
            }
            if meta.uid() != euid {
                return Err(anyhow!(
                    "runtime socket dir {} is owned by uid {}, expected {}",
                    parent.display(),
                    meta.uid(),
                    euid
                ));
            }
            if meta.permissions().mode() & 0o777 != 0o700 {
                if parent == dedicated_fallback {
                    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                        .with_context(|| format!("tighten permissions on {}", parent.display()))?;
                } else {
                    return Err(anyhow!(
                        "refusing to chmod pre-existing non-private directory {} (mode {:04o}; expected 0700 or dedicated runtime dir)",
                        parent.display(),
                        meta.permissions().mode() & 0o777
                    ));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut builder = DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder
                .create(parent)
                .with_context(|| format!("create runtime dir {}", parent.display()))?;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .with_context(|| format!("set 0700 on {}", parent.display()))?;
        }
        Err(e) => {
            return Err(e).with_context(|| format!("stat runtime dir {}", parent.display()));
        }
    }
    let verified = fs::symlink_metadata(parent)
        .with_context(|| format!("verify runtime dir {}", parent.display()))?;
    if verified.file_type().is_symlink()
        || !verified.is_dir()
        || verified.uid() != euid
        || (verified.permissions().mode() & 0o777) != 0o700
    {
        return Err(anyhow!(
            "runtime socket dir {} failed final owner/mode 0700 verification",
            parent.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::builtin_default_scene;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "soberano-audiod-test-{name}-{}-{}",
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_roundtrip_scene() {
        let dir = temp_dir("scene");
        let scenes = dir.join("scenes");
        fs::create_dir_all(&scenes).unwrap();
        let scene = builtin_default_scene();
        let path = scene_path(&scenes, "default");
        save_scene_file(&path, &scene).unwrap();
        let loaded = load_scene_file(&path).unwrap();
        assert_eq!(scene, loaded);
        let map = load_scenes(&scenes).unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key("default"));
        // no leftover temp files
        let leftovers: Vec<_> = fs::read_dir(&scenes)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ensure_scenes_seeds_default() {
        let dir = temp_dir("seed");
        let scenes = dir.join("scenes");
        let map = ensure_scenes(&scenes).unwrap();
        assert!(map.contains_key("default"));
        assert!(scenes.join("default.toml").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scene_file_stem_must_match_id() {
        let dir = temp_dir("stem");
        let scene = builtin_default_scene();
        let wrong = dir.join("other.toml");
        save_scene_file(&wrong, &scene).unwrap();
        assert!(load_scene_file(&wrong).is_err());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_defaults_and_state() {
        let dir = temp_dir("config");
        let cfg = load_config(&dir.join("config.toml")).unwrap();
        assert_eq!(cfg.general.default_scene, "default");
        assert_eq!(cfg.general.sample_rate, 48_000);
        let state_path = dir.join("state.json");
        let st = StateFile {
            active_scene: Some("jogos".into()),
            last_hardware_sink: Some("alsa_output.x".into()),
            ..Default::default()
        };
        save_state(&state_path, &st).unwrap();
        let loaded = load_state(&state_path);
        assert_eq!(loaded.active_scene.as_deref(), Some("jogos"));
        assert_eq!(loaded.last_hardware_sink.as_deref(), Some("alsa_output.x"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_state_preserves_corrupt_file_and_handles_missing() {
        let dir = temp_dir("corrupt");
        let missing = dir.join("nope.json");
        assert!(load_state(&missing).active_scene.is_none());

        let bad = dir.join("state.json");
        fs::write(&bad, b"{ invalid json").unwrap();
        let loaded = load_state(&bad);
        assert!(loaded.active_scene.is_none());
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .collect();
        assert_eq!(backups.len(), 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prepare_socket_dir_creates_private_0700_and_rejects_shared_tmp_or_symlink() {
        assert!(prepare_socket_dir(Path::new("/tmp/soberano-audiod.sock")).is_err());

        let dir = temp_dir("sockdir");
        let priv_dir = dir.join("uid-private");
        let sock = priv_dir.join("soberano-audiod.sock");
        prepare_socket_dir(&sock).unwrap();
        let meta = fs::symlink_metadata(&priv_dir).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o700);

        let link = dir.join("symlink-dir");
        std::os::unix::fs::symlink(&priv_dir, &link).unwrap();
        assert!(prepare_socket_dir(&link.join("soberano-audiod.sock")).is_err());

        // Pre-existing non-private user directory MUST NOT have its mode mutated
        let preexisting = dir.join("user-0755");
        fs::create_dir_all(&preexisting).unwrap();
        fs::set_permissions(&preexisting, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(prepare_socket_dir(&preexisting.join("soberano-audiod.sock")).is_err());
        assert_eq!(
            fs::symlink_metadata(&preexisting).unwrap().permissions().mode() & 0o777,
            0o755
        );
        fs::remove_dir_all(&dir).ok();
    }
}
