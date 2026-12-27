// language: Rust, file: src/coordinator.rs, target: soberano-audiod-rs
// Single-writer coordinator: validates RPCs, mutates the logical scene, drives the
// AudioBackend (PipeWire or Fake) and reconciles channels, routes, stream rules and defaults.
// No locks are held across backend awaits; the loop owns `&mut self` exclusively.

use crate::backend::{
    AudioBackend, BackendEvent, BackendNode, BackendPort, BackendSnapshot, ChannelSpec,
    DefaultKind, MicSpec,
};
use crate::ipc::RpcError;
use crate::model::*;
use crate::store::{
    ensure_scenes, load_config, load_scene_file, load_state, save_config, save_scene_file,
    save_state, scene_path, SavedChannelState, StateFile,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

const PENDING_TTL: Duration = Duration::from_secs(3);
const RECONCILE_DEBOUNCE: Duration = Duration::from_millis(50);
const RECONCILE_RETRY: Duration = Duration::from_millis(250);
/// How long a virtual node may stay in PipeWire `error` state before being recreated.
const NODE_HEAL_GRACE: Duration = Duration::from_secs(1);
/// Base delay between recreate attempts for a virtual node stuck in PipeWire `error` state
/// (doubles per consecutive failure up to `NODE_HEAL_MAX_COOLDOWN`).
const NODE_HEAL_COOLDOWN: Duration = Duration::from_secs(3);
const NODE_HEAL_MAX_COOLDOWN: Duration = Duration::from_secs(60);

pub struct CoordRequest {
    pub method: String,
    pub params: Value,
    pub reply: oneshot::Sender<Result<Value, RpcError>>,
}

#[derive(Debug, Clone)]
struct StreamTrack {
    applied_target: Option<u32>,
    dismissed: bool,
}

pub struct Coordinator {
    paths: crate::store::Paths,
    config: Config,
    scenes: BTreeMap<String, Scene>,
    active_scene: Scene,
    state: StateFile,
    snapshot: BackendSnapshot,
    backend: Arc<dyn AudioBackend>,
    events_tx: broadcast::Sender<Value>,
    pending_channel_creates: HashMap<String, Instant>,
    pending_mic_creates: HashMap<String, Instant>,
    pending_links: HashMap<(u32, u32), Instant>,
    pending_moves: HashMap<u32, (u32, Instant)>,
    pending_default: Option<(String, Instant)>,
    stream_tracks: HashMap<u32, StreamTrack>,
    /// Channels whose scene volume/mute were already pushed once after node creation.
    initialized_channels: HashSet<String>,
    /// Virtual mics whose scene volume/mute were already pushed once after node creation.
    initialized_mics: HashSet<String>,
    /// id -> (expires_at, last_fix_at): guard against WirePlumber resetting a brand-new
    /// node's volume to 100% shortly after it appears. Only active for a short window.
    recent_channels: HashMap<String, (Instant, Instant)>,
    /// Same guard for virtual mic nodes.
    recent_mics: HashMap<String, (Instant, Instant)>,
    /// Last (physical sink, physical source) pair evaluated for automatic profiles.
    profile_anchor: Option<(Option<String>, Option<String>)>,
    /// Re-entrancy guard while a profile loads a scene (apply_scene calls reconcile).
    applying_profile: bool,
    /// node.name -> first instant a virtual channel/mic node was seen in `error` state.
    node_failed_since: HashMap<String, Instant>,
    /// node.name -> last recreate attempt for a virtual channel/mic node in `error` state.
    node_heal_attempts: HashMap<String, Instant>,
    /// node.name -> consecutive recreate attempt count for exponential backoff.
    node_heal_counts: HashMap<String, u32>,
    last_fingerprint: Option<Value>,
    revision: u64,
}

fn opt_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn req_str(params: &Value, key: &str) -> Result<String, RpcError> {
    opt_str(params, key)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| RpcError::invalid_params(format!("missing or empty `{key}`")))
}

fn opt_u32(params: &Value, key: &str) -> Result<Option<u32>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .map(Some)
            .ok_or_else(|| {
                RpcError::invalid_params(format!("`{key}` must be a non-negative integer"))
            }),
        Some(Value::String(s)) => s.trim().parse::<u32>().map(Some).map_err(|_| {
            RpcError::invalid_params(format!("`{key}` must be a non-negative integer"))
        }),
        Some(_) => Err(RpcError::invalid_params(format!(
            "`{key}` must be an integer"
        ))),
    }
}

fn req_u32(params: &Value, key: &str) -> Result<u32, RpcError> {
    opt_u32(params, key)?.ok_or_else(|| RpcError::invalid_params(format!("missing `{key}`")))
}

fn opt_bool(params: &Value, key: &str) -> Option<bool> {
    params.get(key).and_then(|v| v.as_bool())
}

/// String array parameter, trimmed, non-empty, deduplicated preserving order.
fn opt_string_list(params: &Value, key: &str) -> Result<Vec<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out: Vec<String> = Vec::new();
            for item in items {
                let Some(s) = item.as_str() else {
                    return Err(RpcError::invalid_params(format!(
                        "`{key}` must be an array of strings"
                    )));
                };
                let t = s.trim();
                if t.is_empty() {
                    return Err(RpcError::invalid_params(format!(
                        "`{key}` entries cannot be empty"
                    )));
                }
                if !out.iter().any(|x| x == t) {
                    out.push(t.to_string());
                }
            }
            Ok(out)
        }
        Some(_) => Err(RpcError::invalid_params(format!(
            "`{key}` must be an array of strings"
        ))),
    }
}

fn opt_i32(params: &Value, key: &str) -> Result<Option<i32>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .map(Some)
            .ok_or_else(|| RpcError::invalid_params(format!("`{key}` must be an integer"))),
        Some(Value::String(s)) => s
            .trim()
            .parse::<i32>()
            .map(Some)
            .map_err(|_| RpcError::invalid_params(format!("`{key}` must be an integer"))),
        Some(_) => Err(RpcError::invalid_params(format!(
            "`{key}` must be an integer"
        ))),
    }
}

fn opt_volume(params: &Value, key: &str) -> Result<Option<f32>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            let v = n
                .as_f64()
                .ok_or_else(|| RpcError::invalid_params(format!("invalid `{key}`")))?
                as f32;
            if !v.is_finite() || v < 0.0 || v > MAX_VOLUME {
                return Err(RpcError::invalid_params(format!(
                    "`{key}` must be within 0.0..={MAX_VOLUME}"
                )));
            }
            Ok(Some(v))
        }
        Some(Value::String(s)) => {
            let v = parse_volume_arg(s).map_err(RpcError::invalid_params)?;
            Ok(Some(v))
        }
        Some(_) => Err(RpcError::invalid_params(format!(
            "`{key}` must be a number"
        ))),
    }
}

impl Coordinator {
    pub fn new(
        paths: crate::store::Paths,
        backend: Arc<dyn AudioBackend>,
        events_tx: broadcast::Sender<Value>,
    ) -> Result<Self, String> {
        let config = load_config(&paths.config_file).map_err(|e| format!("{e:#}"))?;
        let scenes = ensure_scenes(&paths.scenes_dir).map_err(|e| format!("{e:#}"))?;
        let mut state = load_state(&paths.state_file);
        let scene_id = state
            .active_scene
            .clone()
            .filter(|id| config.general.restore_last_scene && scenes.contains_key(id))
            .unwrap_or_else(|| config.general.default_scene.clone());
        let mut active_scene = scenes
            .get(&scene_id)
            .cloned()
            .or_else(|| scenes.values().next().cloned())
            .unwrap_or_else(builtin_default_scene);
        // Apply saved runtime channel state on top of the scene (volume/mute/target).
        for ch in &mut active_scene.channels {
            if let Some(saved) = state.channels.get(&ch.id) {
                ch.volume = clamp_volume(saved.volume);
                ch.mute = saved.mute;
                if !saved.target.trim().is_empty() {
                    ch.target = saved.target.clone();
                }
            }
        }
        state.active_scene = Some(active_scene.id.clone());
        Ok(Self {
            paths,
            config,
            scenes,
            active_scene,
            state,
            snapshot: BackendSnapshot::default(),
            backend,
            events_tx,
            pending_channel_creates: HashMap::new(),
            pending_mic_creates: HashMap::new(),
            pending_links: HashMap::new(),
            pending_moves: HashMap::new(),
            pending_default: None,
            stream_tracks: HashMap::new(),
            initialized_channels: HashSet::new(),
            initialized_mics: HashSet::new(),
            recent_channels: HashMap::new(),
            recent_mics: HashMap::new(),
            profile_anchor: None,
            applying_profile: false,
            node_failed_since: HashMap::new(),
            node_heal_attempts: HashMap::new(),
            node_heal_counts: HashMap::new(),
            last_fingerprint: None,
            revision: 0,
        })
    }

    pub fn paths(&self) -> &crate::store::Paths {
        &self.paths
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub async fn run(
        mut self,
        mut rx: mpsc::Receiver<CoordRequest>,
        mut backend_events: mpsc::UnboundedReceiver<BackendEvent>,
        mut shutdown: watch::Receiver<bool>,
    ) {
        self.refresh_snapshot().await;
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let mut reconcile_deadline: Option<Instant> = None;
        loop {
            tokio::select! {
                req = rx.recv() => {
                    match req {
                        Some(req) => {
                            let CoordRequest { method, params, reply } = req;
                            let res = self.dispatch(&method, params).await;
                            let _ = reply.send(res);
                            reconcile_deadline = Some(Instant::now() + Duration::from_millis(10));
                        }
                        None => break,
                    }
                }
                ev = backend_events.recv() => {
                    match ev {
                        Some(BackendEvent::Changed) => {
                            self.refresh_snapshot().await;
                            reconcile_deadline = Some(Instant::now() + RECONCILE_DEBOUNCE);
                            self.publish_if_changed().await;
                        }
                        Some(BackendEvent::Warning(msg)) => log::warn!("backend: {msg}"),
                        None => break,
                    }
                }
                _ = tokio::time::sleep_until(tokio::time::Instant::from_std(
                    reconcile_deadline.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600))
                )), if reconcile_deadline.is_some() => {
                    reconcile_deadline = None;
                    self.refresh_snapshot().await;
                    self.reconcile().await;
                    self.refresh_snapshot().await;
                    self.publish_if_changed().await;
                    if self.has_pending() {
                        reconcile_deadline = Some(Instant::now() + RECONCILE_RETRY);
                    }
                }
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
        self.shutdown().await;
    }

    fn has_pending(&self) -> bool {
        !self.pending_channel_creates.is_empty()
            || !self.pending_mic_creates.is_empty()
            || !self.pending_links.is_empty()
            || !self.pending_moves.is_empty()
            || self.pending_default.is_some()
            || !self.recent_channels.is_empty()
            || !self.recent_mics.is_empty()
            || !self.node_failed_since.is_empty()
    }

    async fn refresh_snapshot(&mut self) {
        match self.backend.snapshot().await {
            Ok(snap) => self.snapshot = snap,
            Err(e) => log::warn!("snapshot: {e}"),
        }
    }

    fn persist_state(&mut self) {
        self.state.channels = self
            .active_scene
            .channels
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    SavedChannelState {
                        volume: c.volume,
                        mute: c.mute,
                        target: c.target.clone(),
                    },
                )
            })
            .collect();
        if let Err(e) = save_state(&self.paths.state_file, &self.state) {
            log::warn!("save state: {e:#}");
        }
    }

    fn maybe_autosave_scene(&mut self) {
        if !self.config.general.autosave_scene {
            return;
        }
        if let Err(e) = validate_scene(&self.active_scene) {
            log::warn!("autosave scene {:?}: {e}", self.active_scene.id);
            return;
        }
        let path = scene_path(&self.paths.scenes_dir, &self.active_scene.id);
        match save_scene_file(&path, &self.active_scene) {
            Ok(()) => {
                self.scenes
                    .insert(self.active_scene.id.clone(), self.active_scene.clone());
            }
            Err(e) => log::warn!("autosave scene {:?}: {e:#}", self.active_scene.id),
        }
    }

    /// Rescue live streams away from a virtual channel (or from all Soberano virtual
    /// channels/mics when `only_channel_id` is `None`, e.g. on graceful shutdown).
    /// Moves output streams explicitly to the hardware fallback sink before clearing
    /// `target.object`/`target.node` so WirePlumber both detaches the live stream
    /// immediately and drops any persisted `soberano.channel.*` route in `stream-properties`.
    async fn rescue_streams_from_channels(&mut self, only_channel_id: Option<&str>) {
        let fallback_id = self
            .hardware_fallback_sink_name()
            .and_then(|name| self.snapshot.node_by_name(&name).map(|n| n.id));
        let streams: Vec<BackendNode> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_output_stream() || n.is_input_stream())
            .cloned()
            .collect();
        for stream in streams {
            let linked_ch = if stream.is_output_stream() {
                self.stream_channel_id(stream.id)
            } else {
                None
            };
            let meta_target = self
                .snapshot
                .metadata_target_node(stream.id)
                .and_then(|nid| self.snapshot.node(nid));
            let matches_linked = match (only_channel_id, linked_ch.as_deref()) {
                (Some(want), Some(cur)) => cur == want,
                (None, Some(_)) => true,
                _ => false,
            };
            let matches_meta = match (only_channel_id, meta_target) {
                (Some(want), Some(node)) => node.channel_id() == Some(want),
                (None, Some(node)) => node.is_channel() || node.is_mic(),
                _ => false,
            };
            if !(matches_linked || matches_meta) {
                continue;
            }
            if stream.is_output_stream() && matches_linked {
                if let Some(hw_id) = fallback_id {
                    let _ = self.backend.move_stream(stream.id, hw_id).await;
                }
            }
            let _ = self.backend.clear_stream_target(stream.id).await;
            self.pending_moves.remove(&stream.id);
            self.stream_tracks.remove(&stream.id);
        }
    }

    fn first_physical_sink_name(&self) -> Option<String> {
        self.snapshot
            .nodes
            .iter()
            .filter(|n| n.is_sink() && !n.is_channel() && !n.is_failed())
            .max_by_key(|n| n.priority)
            .map(|n| n.node_name.clone())
    }

    /// Hardware sink to fall back to when a virtual channel is failed/unrouted or the
    /// current default is broken. Never returns a channel, virtual mic or errored node.
    fn hardware_fallback_sink_name(&self) -> Option<String> {
        let usable = |name: &String| {
            self.snapshot
                .node_by_name(name)
                .map(|n| n.is_sink() && !n.is_channel() && !n.is_failed())
                .unwrap_or(false)
        };
        self.state
            .last_hardware_sink
            .clone()
            .filter(usable)
            .or_else(|| self.snapshot.default_effective_sink.clone().filter(usable))
            .or_else(|| self.snapshot.default_configured_sink.clone().filter(usable))
            .or_else(|| self.first_physical_sink_name())
    }

    /// True when a virtual channel has a live node outside PipeWire's `error` state and is
    /// linked to its hardware target. Unusable channels must never receive app streams or
    /// become the configured default sink.
    fn channel_usable(&self, channel_id: &str) -> bool {
        self.active_scene.channels.iter().any(|c| c.id == channel_id)
            && self
                .snapshot
                .channel_node(channel_id)
                .map(|n| !n.is_failed() && n.state != "creating")
                .unwrap_or(false)
            && self.channel_routed(channel_id)
    }

    /// True when either `default` metadata target key on the stream (`target.object` or
    /// `target.node`) is dangling or points to a failed/unrouted virtual channel, a virtual
    /// mic or an errored node. WirePlumber restores persisted stream routes with
    /// `target.object`, so checking only `target.node` leaves apps pinned to a dead channel.
    fn metadata_target_is_unusable(&self, stream_id: u32) -> bool {
        let usable_stream_target = |node_id: u32| -> bool {
            match self.snapshot.node(node_id) {
                None => false,
                Some(node) => {
                    if node.is_channel() {
                        let id = node.channel_id().unwrap_or("");
                        self.active_scene.channels.iter().any(|c| c.id == id)
                            && self.channel_usable(id)
                    } else {
                        !node.is_failed() && !node.is_mic()
                    }
                }
            }
        };
        let mut unusable = false;
        if let Some(raw) = self.snapshot.metadata_object_targets.get(&stream_id) {
            let resolved = raw
                .parse::<u64>()
                .ok()
                .and_then(|serial| self.snapshot.nodes.iter().find(|n| n.serial == serial))
                .map(|n| n.id);
            unusable |= resolved.map(|id| !usable_stream_target(id)).unwrap_or(true);
        }
        if let Some(raw) = self.snapshot.metadata_targets.get(&stream_id) {
            let resolved = raw.parse::<u32>().ok();
            unusable |= resolved.map(|id| !usable_stream_target(id)).unwrap_or(true);
        }
        unusable
    }

    /// Sink currently in use. WirePlumber keeps a stale `default.configured.audio.sink`
    /// when the configured device is unplugged while `default.audio.sink` tracks the
    /// device actually in use; prefer the effective name when it resolves to a known
    /// node so a stale configured name cannot hide the real hardware sink.
    fn current_default_sink(&self) -> Option<String> {
        let known = |name: &String| self.snapshot.node_by_name(name).is_some();
        self.snapshot
            .default_effective_sink
            .clone()
            .filter(known)
            .or_else(|| self.snapshot.default_configured_sink.clone().filter(known))
            .or_else(|| self.snapshot.default_effective_sink.clone())
            .or_else(|| self.snapshot.default_configured_sink.clone())
    }

    /// Physical sink currently selected as default (ignores our own virtual channel nodes).
    /// In channel-default mode the system default is a channel, so the "physical default"
    /// is the hardware sink that channel routes to (or the last hardware sink as fallback).
    fn physical_default_sink_name(&self) -> Option<String> {
        let usable = |name: &String| {
            self.snapshot
                .node_by_name(name)
                .map(|n| n.is_sink() && !n.is_channel() && !n.is_failed())
                .unwrap_or(false)
        };
        if let Some(name) = self.current_default_sink().filter(usable) {
            return Some(name);
        }
        let channel_target = self
            .current_default_sink()
            .and_then(|name| {
                name.strip_prefix(CHANNEL_NODE_PREFIX)
                    .map(|id| id.to_string())
            })
            .and_then(|id| self.active_scene.channels.iter().find(|c| c.id == id))
            .and_then(|ch| self.resolve_target_node(&ch.target))
            .map(|n| n.node_name.clone())
            .filter(usable);
        channel_target.or_else(|| self.state.last_hardware_sink.clone().filter(usable))
    }

    /// Physical source currently selected as default (never the virtual mic). Falls back
    /// to the highest-priority physical source when WirePlumber has no default configured
    /// (e.g. right after the previous default was unplugged).
    fn physical_default_source_name(&self) -> Option<String> {
        let usable = |name: &String| {
            self.snapshot
                .node_by_name(name)
                .map(|n| n.is_source() && !n.is_mic() && !n.is_failed())
                .unwrap_or(false)
        };
        self.snapshot
            .default_effective_source
            .clone()
            .filter(usable)
            .or_else(|| {
                self.snapshot
                    .default_configured_source
                    .clone()
                    .filter(usable)
            })
            .or_else(|| {
                self.snapshot
                    .nodes
                    .iter()
                    .filter(|n| n.is_source() && !n.is_mic() && !n.is_virtual && !n.is_failed())
                    .max_by_key(|n| n.priority)
                    .map(|n| n.node_name.clone())
            })
            .or_else(|| {
                self.snapshot
                    .nodes
                    .iter()
                    .filter(|n| n.is_source() && !n.is_mic() && !n.is_failed())
                    .max_by_key(|n| n.priority)
                    .map(|n| n.node_name.clone())
            })
    }

    /// Resolve a mic source spec: `auto` follows the physical default source; an explicit
    /// value can be a physical source node.name, a channel node.name
    /// (`soberano.channel.<id>`) or a channel id. Virtual mics are never accepted as sources.
    fn resolve_source_node(&self, source: &str) -> Option<&BackendNode> {
        if source.trim().is_empty() || source == "auto" {
            let eff = self
                .snapshot
                .default_effective_source
                .as_deref()
                .and_then(|name| self.snapshot.node_by_name(name))
                .filter(|n| n.is_source() && !n.is_mic() && !n.is_failed());
            eff.or_else(|| {
                self.snapshot
                    .default_configured_source
                    .as_deref()
                    .and_then(|name| self.snapshot.node_by_name(name))
                    .filter(|n| n.is_source() && !n.is_mic() && !n.is_failed())
            })
            .or_else(|| {
                self.snapshot
                    .nodes
                    .iter()
                    .filter(|n| n.is_source() && !n.is_mic() && !n.is_virtual && !n.is_failed())
                    .max_by_key(|n| n.priority)
            })
            .or_else(|| {
                self.snapshot
                    .nodes
                    .iter()
                    .filter(|n| n.is_source() && !n.is_mic() && !n.is_failed())
                    .max_by_key(|n| n.priority)
            })
        } else {
            self.snapshot
                .nodes
                .iter()
                .find(|n| {
                    (n.is_source() && !n.is_mic() && !n.is_failed() && n.node_name == source)
                        || (n.is_channel()
                            && !n.is_failed()
                            && (n.node_name == source || n.channel_id() == Some(source)))
                })
                .or_else(|| {
                    let want = strip_pw_node_suffix(source);
                    self.snapshot
                        .nodes
                        .iter()
                        .filter(|n| {
                            n.is_source()
                                && !n.is_mic()
                                && !n.is_failed()
                                && strip_pw_node_suffix(&n.node_name) == want
                        })
                        .max_by_key(|n| n.priority)
                })
        }
    }

    /// All sources feeding a virtual mic: primary `source` + `mix` entries, resolved and
    /// deduplicated by node id. Order follows the config (primary first).
    fn resolve_mic_sources(&self, mic: &MicConfig) -> Vec<&BackendNode> {
        let mut out: Vec<&BackendNode> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        if let Some(n) = self.resolve_source_node(&mic.source) {
            if seen.insert(n.id) {
                out.push(n);
            }
        }
        for extra in &mic.mix {
            if let Some(n) = self.resolve_source_node(extra) {
                if seen.insert(n.id) {
                    out.push(n);
                }
            }
        }
        out
    }

    fn mic_has_link_from(&self, mic_id: &str, source_node_id: u32) -> bool {
        let Some(mic_node) = self.snapshot.mic_node(mic_id) else {
            return false;
        };
        self.snapshot
            .links
            .iter()
            .any(|l| l.input_node == mic_node.id && l.output_node == source_node_id)
    }

    fn resolve_target_node(&self, target: &str) -> Option<&BackendNode> {
        let is_physical_sink = |n: &BackendNode| n.is_sink() && !n.is_channel() && !n.is_failed();
        if target.trim().is_empty() || target == "auto" {
            let effective = self
                .snapshot
                .default_effective_sink
                .as_deref()
                .and_then(|name| self.snapshot.node_by_name(name))
                .filter(|n| is_physical_sink(n));
            effective
                .or_else(|| {
                    self.snapshot
                        .default_configured_sink
                        .as_deref()
                        .and_then(|name| self.snapshot.node_by_name(name))
                        .filter(|n| is_physical_sink(n))
                })
                // In channel-default mode the effective sink is the channel itself; route
                // "auto" back to the hardware sink that was the default before, not to
                // whichever physical sink happens to have the highest priority.
                .or_else(|| {
                    self.state
                        .last_hardware_sink
                        .as_deref()
                        .and_then(|name| self.snapshot.node_by_name(name))
                        .filter(|n| is_physical_sink(n))
                })
                .or_else(|| {
                    self.snapshot
                        .nodes
                        .iter()
                        .filter(|n| is_physical_sink(n))
                        .max_by_key(|n| n.priority)
                })
        } else {
            self.snapshot
                .nodes
                .iter()
                .find(|n| is_physical_sink(n) && n.node_name == target)
                .or_else(|| {
                    let want = strip_pw_node_suffix(target);
                    self.snapshot
                        .nodes
                        .iter()
                        .filter(|n| {
                            is_physical_sink(n) && strip_pw_node_suffix(&n.node_name) == want
                        })
                        .max_by_key(|n| n.priority)
                })
        }
    }

    fn desired_links(&self) -> HashSet<(u32, u32)> {
        let mut desired = HashSet::new();
        for ch in &self.active_scene.channels {
            let Some(ch_node) = self
                .snapshot
                .channel_node(&ch.id)
                .filter(|n| !n.is_failed())
            else {
                continue;
            };
            let Some(target) = self.resolve_target_node(&ch.target) else {
                continue;
            };
            let outs: Vec<&crate::backend::BackendPort> = self
                .snapshot
                .ports_of(ch_node.id)
                .filter(|p| p.direction == "out")
                .collect();
            let ins: Vec<&crate::backend::BackendPort> = self
                .snapshot
                .ports_of(target.id)
                .filter(|p| p.direction == "in" && !p.is_monitor)
                .collect();
            if ins.is_empty() {
                continue;
            }
            for (i, out) in outs.iter().enumerate() {
                let channel = out.channel.trim();
                let matched = if !channel.is_empty() {
                    ins.iter().find(|p| p.channel.eq_ignore_ascii_case(channel))
                } else {
                    None
                }
                .or_else(|| {
                    ins.iter()
                        .find(|p| p.name.ends_with(channel) && !channel.is_empty())
                })
                .or_else(|| ins.get(i))
                .or_else(|| ins.first());
                if let Some(inp) = matched {
                    desired.insert((out.id, inp.id));
                }
            }
        }
        desired
    }

    /// Links feeding each virtual mic: every resolved source's output ports (`capture_*` for
    /// physical sources, `monitor_*` for channels) -> mic `input_*`. A mono source fans out
    /// to both stereo inputs; multiple sources linked to the same input are summed by PipeWire.
    fn desired_mic_links(&self) -> HashSet<(u32, u32)> {
        let mut desired = HashSet::new();
        for mic in &self.active_scene.mics {
            let Some(mic_node) = self.snapshot.mic_node(&mic.id).filter(|n| !n.is_failed()) else {
                continue;
            };
            let ins: Vec<&BackendPort> = self
                .snapshot
                .ports_of(mic_node.id)
                .filter(|p| p.direction == "in")
                .collect();
            if ins.is_empty() {
                continue;
            }
            for src in self.resolve_mic_sources(mic) {
                if src.id == mic_node.id {
                    continue;
                }
                let outs: Vec<&BackendPort> = self
                    .snapshot
                    .ports_of(src.id)
                    .filter(|p| p.direction == "out")
                    .collect();
                if outs.is_empty() {
                    continue;
                }
                for (i, inp) in ins.iter().enumerate() {
                    let channel = inp.channel.trim();
                    let matched = if !channel.is_empty() {
                        outs.iter()
                            .find(|p| p.channel.eq_ignore_ascii_case(channel))
                    } else {
                        None
                    }
                    .or_else(|| {
                        outs.iter()
                            .find(|p| p.name.ends_with(channel) && !channel.is_empty())
                    })
                    .or_else(|| outs.get(i))
                    .or_else(|| outs.first());
                    if let Some(out) = matched {
                        desired.insert((out.id, inp.id));
                    }
                }
            }
        }
        desired
    }

    /// True when the virtual mic has at least one link from any of its resolved sources.
    fn mic_linked(&self, mic_id: &str) -> bool {
        let Some(mic_node) = self.snapshot.mic_node(mic_id) else {
            return false;
        };
        let Some(mic) = self.active_scene.mics.iter().find(|m| m.id == mic_id) else {
            return false;
        };
        self.resolve_mic_sources(mic).iter().any(|src| {
            src.id != mic_node.id
                && self
                    .snapshot
                    .links
                    .iter()
                    .any(|l| l.input_node == mic_node.id && l.output_node == src.id)
        })
    }

    fn channel_routed(&self, channel_id: &str) -> bool {
        let Some(ch_node) = self
            .snapshot
            .channel_node(channel_id)
            .filter(|n| !n.is_failed())
        else {
            return false;
        };
        let out_ports: HashSet<u32> = self
            .snapshot
            .ports_of(ch_node.id)
            .filter(|p| p.direction == "out")
            .map(|p| p.id)
            .collect();
        self.snapshot.links.iter().any(|l| {
            out_ports.contains(&l.output_port)
                && !l.state.starts_with("error")
                && self
                    .snapshot
                    .node(l.input_node)
                    .map(|n| n.is_sink() && !n.is_channel() && !n.is_failed())
                    .unwrap_or(false)
        })
    }

    fn stream_channel_id(&self, stream_id: u32) -> Option<String> {
        for link in &self.snapshot.links {
            if link.output_node == stream_id {
                if let Some(node) = self.snapshot.node(link.input_node) {
                    if let Some(id) = node.channel_id() {
                        return Some(id.to_string());
                    }
                }
            }
        }
        None
    }

    async fn reconcile(&mut self) {
        let now = Instant::now();
        self.pending_channel_creates
            .retain(|_, t| now.duration_since(*t) < PENDING_TTL);
        self.pending_mic_creates
            .retain(|_, t| now.duration_since(*t) < PENDING_TTL);
        self.pending_links
            .retain(|_, t| now.duration_since(*t) < PENDING_TTL);
        self.pending_moves
            .retain(|_, (_, t)| now.duration_since(*t) < PENDING_TTL);
        if let Some((_, t)) = &self.pending_default {
            if now.duration_since(*t) >= PENDING_TTL {
                self.pending_default = None;
            }
        }

        // 0. Track and self-heal virtual nodes stuck in PipeWire `error` state.
        self.recover_failed_nodes(now).await;

        // 1. Destroy channels that exist in PipeWire but are no longer in the active scene.
        let scene_ids: HashSet<String> = self
            .active_scene
            .channels
            .iter()
            .map(|c| c.id.clone())
            .collect();
        let stale: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_channel())
            .filter_map(|n| n.channel_id().map(|s| s.to_string()))
            .filter(|id| !scene_ids.contains(id))
            .collect();
        let mut destroyed_nodes: HashSet<u32> = HashSet::new();
        for id in stale {
            let node_name = format!("{CHANNEL_NODE_PREFIX}{id}");
            if let Some(node) = self.snapshot.channel_node(&id) {
                destroyed_nodes.insert(node.id);
            }
            if let Err(e) = self.backend.destroy_channel(&node_name).await {
                log::warn!("destroy channel {id}: {e}");
            }
        }

        // 1b. Destroy virtual mics that are no longer in the active scene.
        let mic_ids: HashSet<String> = self
            .active_scene
            .mics
            .iter()
            .map(|m| m.id.clone())
            .collect();
        let stale_mics: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_mic())
            .filter_map(|n| n.mic_id().map(|s| s.to_string()))
            .filter(|id| !mic_ids.contains(id))
            .collect();
        for id in stale_mics {
            let node_name = format!("{MIC_NODE_PREFIX}{id}");
            if let Some(node) = self.snapshot.mic_node(&id) {
                destroyed_nodes.insert(node.id);
            }
            if let Err(e) = self.backend.destroy_mic(&node_name).await {
                log::warn!("destroy mic {id}: {e}");
            }
        }

        // 2. Create missing channel nodes.
        let existing_channels: HashSet<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_channel())
            .map(|n| n.node_name.clone())
            .collect();
        for ch in &self.active_scene.channels {
            let node_name = ch.node_name();
            if existing_channels.contains(&node_name) {
                continue;
            }
            if self.pending_channel_creates.contains_key(&ch.id) {
                continue;
            }
            let spec = ChannelSpec {
                id: ch.id.clone(),
                name: display_channel_name(ch),
                volume: clamp_volume(ch.volume),
                mute: ch.mute,
                sample_rate: self.config.general.sample_rate,
            };
            match self.backend.create_channel(spec).await {
                Ok(()) => {
                    self.pending_channel_creates.insert(ch.id.clone(), now);
                }
                Err(e) => log::warn!("create channel {}: {}", ch.id, e),
            }
        }

        // 2a. Create missing virtual mic nodes.
        let existing_mics: HashSet<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_mic())
            .map(|n| n.node_name.clone())
            .collect();
        for mic in &self.active_scene.mics {
            let node_name = mic.node_name();
            if existing_mics.contains(&node_name) || self.pending_mic_creates.contains_key(&mic.id)
            {
                continue;
            }
            let spec = MicSpec {
                id: mic.id.clone(),
                name: display_mic_name(mic),
                volume: clamp_volume(mic.volume),
                mute: mic.mute,
                sample_rate: self.config.general.sample_rate,
            };
            match self.backend.create_mic(spec).await {
                Ok(()) => {
                    self.pending_mic_creates.insert(mic.id.clone(), now);
                }
                Err(e) => log::warn!("create mic {}: {}", mic.id, e),
            }
        }

        // 2b. Push the scene's volume/mute once to each freshly created channel node. The
        // adapter's inner node does not exist yet at `create_object` time, so a Props write
        // sent immediately after creation is dropped by the server; wait for the global.
        self.initialized_channels
            .retain(|id| scene_ids.contains(id));
        let mut init_actions: Vec<(String, u32, f32, bool)> = Vec::new();
        for ch in &self.active_scene.channels {
            if self.initialized_channels.contains(&ch.id)
                || self.pending_channel_creates.contains_key(&ch.id)
            {
                continue;
            }
            if let Some(node) = self
                .snapshot
                .channel_node(&ch.id)
                .filter(|n| !n.is_failed())
            {
                init_actions.push((ch.id.clone(), node.id, clamp_volume(ch.volume), ch.mute));
            }
        }
        for (id, node_id, volume, mute) in init_actions {
            if let Err(e) = self.backend.set_volume(node_id, volume).await {
                log::warn!("init volume {id}: {e}");
            }
            if let Err(e) = self.backend.set_mute(node_id, mute).await {
                log::warn!("init mute {id}: {e}");
            }
            self.initialized_channels.insert(id.clone());
            self.recent_channels
                .insert(id, (now + Duration::from_secs(2), now));
        }

        // 2c. WirePlumber may overwrite a brand-new node's volume with the default 100% a
        // moment after creation. For a short window, re-apply the scene's current volume/mute
        // whenever the node diverges from it (the scene is the source of truth).
        self.recent_channels
            .retain(|id, (expires, _)| *expires > now && scene_ids.contains(id));
        let mut fixes: Vec<(String, u32, f32, bool)> = Vec::new();
        for ch in &self.active_scene.channels {
            let Some((_, last_fix)) = self.recent_channels.get(&ch.id) else {
                continue;
            };
            if now.duration_since(*last_fix) < Duration::from_millis(100) {
                continue;
            }
            let Some(node) = self
                .snapshot
                .channel_node(&ch.id)
                .filter(|n| !n.is_failed())
            else {
                continue;
            };
            let volume = clamp_volume(ch.volume);
            if (node.volume - volume).abs() > 0.01 || node.mute != ch.mute {
                fixes.push((ch.id.clone(), node.id, volume, ch.mute));
            }
        }
        for (id, node_id, volume, mute) in fixes {
            if let Err(e) = self.backend.set_volume(node_id, volume).await {
                log::warn!("fix volume {id}: {e}");
            }
            if let Err(e) = self.backend.set_mute(node_id, mute).await {
                log::warn!("fix mute {id}: {e}");
            }
            if let Some((_, last_fix)) = self.recent_channels.get_mut(&id) {
                *last_fix = now;
            }
        }

        // 2d. Same one-shot init + short guard window for freshly created virtual mics.
        self.initialized_mics.retain(|id| mic_ids.contains(id));
        let mut mic_init_actions: Vec<(String, u32, f32, bool)> = Vec::new();
        for mic in &self.active_scene.mics {
            if self.initialized_mics.contains(&mic.id)
                || self.pending_mic_creates.contains_key(&mic.id)
            {
                continue;
            }
            if let Some(node) = self.snapshot.mic_node(&mic.id).filter(|n| !n.is_failed()) {
                mic_init_actions.push((
                    mic.id.clone(),
                    node.id,
                    clamp_volume(mic.volume),
                    mic.mute,
                ));
            }
        }
        for (id, node_id, volume, mute) in mic_init_actions {
            if let Err(e) = self.backend.set_volume(node_id, volume).await {
                log::warn!("init mic volume {id}: {e}");
            }
            if let Err(e) = self.backend.set_mute(node_id, mute).await {
                log::warn!("init mic mute {id}: {e}");
            }
            self.initialized_mics.insert(id.clone());
            self.recent_mics
                .insert(id, (now + Duration::from_secs(2), now));
        }
        self.recent_mics
            .retain(|id, (expires, _)| *expires > now && mic_ids.contains(id));
        let mut mic_fixes: Vec<(String, u32, f32, bool)> = Vec::new();
        for mic in &self.active_scene.mics {
            let Some((_, last_fix)) = self.recent_mics.get(&mic.id) else {
                continue;
            };
            if now.duration_since(*last_fix) < Duration::from_millis(100) {
                continue;
            }
            let Some(node) = self.snapshot.mic_node(&mic.id).filter(|n| !n.is_failed()) else {
                continue;
            };
            let volume = clamp_volume(mic.volume);
            if (node.volume - volume).abs() > 0.01 || node.mute != mic.mute {
                mic_fixes.push((mic.id.clone(), node.id, volume, mic.mute));
            }
        }
        for (id, node_id, volume, mute) in mic_fixes {
            if let Err(e) = self.backend.set_volume(node_id, volume).await {
                log::warn!("fix mic volume {id}: {e}");
            }
            if let Err(e) = self.backend.set_mute(node_id, mute).await {
                log::warn!("fix mic mute {id}: {e}");
            }
            if let Some((_, last_fix)) = self.recent_mics.get_mut(&id) {
                *last_fix = now;
            }
        }

        // 3. Reconcile channel -> hardware and physical source -> virtual mic links.
        let mut desired = self.desired_links();
        desired.extend(self.desired_mic_links());
        let links_snapshot = self.snapshot.links.clone();
        for link in &links_snapshot {
            // The channel node was destroyed above; its links die with it server-side, so
            // don't send a redundant destroy_link (it would only log "no global").
            if destroyed_nodes.contains(&link.output_node)
                || destroyed_nodes.contains(&link.input_node)
            {
                continue;
            }
            let out_is_channel = self
                .snapshot
                .node(link.output_node)
                .map(|n| n.is_channel())
                .unwrap_or(false);
            let in_is_mic = self
                .snapshot
                .node(link.input_node)
                .map(|n| n.is_mic())
                .unwrap_or(false);
            if (out_is_channel || in_is_mic)
                && !desired.contains(&(link.output_port, link.input_port))
            {
                if let Err(e) = self.backend.destroy_link(link.id).await {
                    log::warn!("destroy stale link {}: {}", link.id, e);
                }
            }
        }
        let existing_pairs: HashSet<(u32, u32)> = self
            .snapshot
            .links
            .iter()
            .map(|l| (l.output_port, l.input_port))
            .collect();
        for (out_port, in_port) in &desired {
            if existing_pairs.contains(&(*out_port, *in_port)) {
                continue;
            }
            if self.pending_links.contains_key(&(*out_port, *in_port)) {
                continue;
            }
            match self.backend.create_link(*out_port, *in_port).await {
                Ok(()) => {
                    self.pending_links.insert((*out_port, *in_port), now);
                }
                Err(e) => log::warn!("create link {out_port} -> {in_port}: {e}"),
            }
        }
        self.pending_links
            .retain(|k, _| !existing_pairs.contains(k));
        let existing_names: HashSet<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_channel())
            .map(|n| n.node_name.clone())
            .collect();
        self.pending_channel_creates
            .retain(|id, _| !existing_names.contains(&format!("{CHANNEL_NODE_PREFIX}{id}")));
        let existing_mic_names: HashSet<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_mic())
            .map(|n| n.node_name.clone())
            .collect();
        self.pending_mic_creates
            .retain(|id, _| !existing_mic_names.contains(&format!("{MIC_NODE_PREFIX}{id}")));

        // 4. Enforce default sink mode (hardware fail-safe vs channel) BEFORE routing
        // streams, so a failed channel is no longer the default when targets are cleared.
        self.reconcile_default(now).await;

        // 5. Apply app routing rules to live output streams.
        self.reconcile_streams(now).await;

        // 6. Apply automatic profiles when the physical default pair changed.
        self.check_profile_triggers().await;
    }

    /// Detect virtual channel/mic nodes stuck in PipeWire `error` state (for example
    /// `start node error -22` / `-EINVAL` from the adapter before format negotiation).
    /// Tracks them for the degraded status and recreates them after a grace period so a
    /// stubborn node cannot stay dead for the rest of the session. Stream/default
    /// fail-safes run independently in `reconcile_streams`/`reconcile_default`.
    async fn recover_failed_nodes(&mut self, now: Instant) {
        let mut active_names: HashSet<String> = HashSet::new();
        let mut failed: Vec<(String, String, bool)> = Vec::new();
        let mut healthy_names: HashSet<String> = HashSet::new();
        for ch in &self.active_scene.channels {
            let name = ch.node_name();
            active_names.insert(name.clone());
            if let Some(node) = self.snapshot.channel_node(&ch.id) {
                if node.is_failed() {
                    failed.push((name, ch.id.clone(), true));
                } else {
                    healthy_names.insert(name);
                }
            }
        }
        for mic in &self.active_scene.mics {
            let name = mic.node_name();
            active_names.insert(name.clone());
            if let Some(node) = self.snapshot.mic_node(&mic.id) {
                if node.is_failed() {
                    failed.push((name, mic.id.clone(), false));
                } else {
                    healthy_names.insert(name);
                }
            }
        }
        let failed_names: HashSet<String> = failed.iter().map(|(n, _, _)| n.clone()).collect();
        self.node_failed_since
            .retain(|name, _| failed_names.contains(name));
        // Keep the last recreate timestamp while the scene still owns the node, even if it
        // looked healthy briefly; a quick healthy→error flap must respect the cooldown.
        self.node_heal_attempts
            .retain(|name, _| active_names.contains(name));
        self.node_heal_counts
            .retain(|name, _| active_names.contains(name));
        for name in &healthy_names {
            // Reset exponential backoff once a node is running outside error state with links.
            let id_routed = name
                .strip_prefix(CHANNEL_NODE_PREFIX)
                .map(|id| self.channel_routed(id))
                .or_else(|| {
                    name.strip_prefix(MIC_NODE_PREFIX)
                        .map(|id| self.mic_linked(id))
                })
                .unwrap_or(false);
            if id_routed {
                self.node_heal_counts.remove(name);
            }
        }

        for (name, id, is_channel) in failed {
            let diag_state = if is_channel {
                self.snapshot
                    .channel_node(&id)
                    .map(|n| (n.state.clone(), self.snapshot.ports_of(n.id).count()))
            } else {
                self.snapshot
                    .mic_node(&id)
                    .map(|n| (n.state.clone(), self.snapshot.ports_of(n.id).count()))
            };
            let diag_target = if is_channel {
                self.active_scene
                    .channels
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| self.resolve_target_node(&c.target))
                    .map(|n| n.node_name.clone())
            } else {
                self.active_scene
                    .mics
                    .iter()
                    .find(|m| m.id == id)
                    .and_then(|m| self.resolve_source_node(&m.source))
                    .map(|n| n.node_name.clone())
            };
            let since = *self.node_failed_since.entry(name.clone()).or_insert_with(|| {
                let kind = if is_channel { "channel" } else { "mic" };
                log::warn!(
                    "{kind} {id:?}: virtual node {name} entered PipeWire error ({:?}, ports={}, target={:?}); streams fall back to hardware",
                    diag_state.as_ref().map(|(s, _)| s.as_str()).unwrap_or("error"),
                    diag_state.as_ref().map(|(_, p)| *p).unwrap_or(0),
                    diag_target
                );
                now
            });
            if now.duration_since(since) < NODE_HEAL_GRACE {
                continue;
            }
            let attempts = self.node_heal_counts.get(&name).copied().unwrap_or(0);
            let cooldown = (NODE_HEAL_COOLDOWN * 2u32.saturating_pow(attempts.min(4)))
                .min(NODE_HEAL_MAX_COOLDOWN);
            if let Some(last) = self.node_heal_attempts.get(&name) {
                if now.duration_since(*last) < cooldown {
                    continue;
                }
            }
            let kind = if is_channel { "channel" } else { "mic" };
            log::warn!(
                "{kind} {id:?}: recreating failed virtual node {name} (attempt {}, next cooldown {:?})",
                attempts + 1,
                (NODE_HEAL_COOLDOWN * 2u32.saturating_pow((attempts + 1).min(4)))
                    .min(NODE_HEAL_MAX_COOLDOWN)
            );
            let res = if is_channel {
                self.initialized_channels.remove(&id);
                self.recent_channels.remove(&id);
                self.pending_channel_creates.remove(&id);
                self.backend.destroy_channel(&name).await
            } else {
                self.initialized_mics.remove(&id);
                self.recent_mics.remove(&id);
                self.pending_mic_creates.remove(&id);
                self.backend.destroy_mic(&name).await
            };
            if let Err(e) = res {
                log::warn!("recreate {kind} {id:?} ({name}): {e}");
            }
            // Keep the cooldown marker even if the node vanished: if the recreated node
            // fails again immediately we back off exponentially before destroying again.
            self.node_heal_attempts.insert(name.clone(), now);
            self.node_heal_counts.insert(name, attempts.saturating_add(1));
        }
    }

    /// Load the scene matching the current physical default sink/source pair when that pair
    /// changed since the last evaluation. The first evaluation (startup) only records the
    /// anchor so a manual scene choice is never overwritten on boot.
    async fn check_profile_triggers(&mut self) {
        if self.applying_profile {
            return;
        }
        let sink = self.physical_default_sink_name();
        let source = self.physical_default_source_name();
        let anchor = (sink.clone(), source.clone());
        if self.profile_anchor.is_none() {
            self.profile_anchor = Some(anchor);
            return;
        }
        if self.profile_anchor.as_ref() == Some(&anchor) {
            return;
        }
        self.profile_anchor = Some(anchor);
        let Some(profile) =
            match_profile(&self.config.profiles, sink.as_deref(), source.as_deref()).cloned()
        else {
            return;
        };
        if profile.scene == self.active_scene.id {
            return;
        }
        let scene = if let Some(scene) = self.scenes.get(&profile.scene).cloned() {
            Some(scene)
        } else {
            let path = scene_path(&self.paths.scenes_dir, &profile.scene);
            match load_scene_file(&path) {
                Ok(scene) => {
                    self.scenes.insert(scene.id.clone(), scene.clone());
                    Some(scene)
                }
                Err(e) => {
                    log::warn!("profile scene {:?}: {e:#}", profile.scene);
                    None
                }
            }
        };
        let Some(scene) = scene else {
            return;
        };
        log::info!(
            "profile: loading scene {:?} for sink={:?} source={:?}",
            profile.scene,
            sink,
            source
        );
        let payload = json!({
            "jsonrpc": "2.0",
            "method": "profile.applied",
            "params": {
                "scene": profile.scene,
                "sink": sink,
                "source": source,
                "priority": profile.priority,
            },
        });
        let _ = self.events_tx.send(payload);
        self.applying_profile = true;
        self.apply_scene(scene).await;
        self.applying_profile = false;
    }

    /// Channel chosen for an output stream: persistent manual override > enabled app rule
    /// (priority, then scene order) > remembered last channel (opt-in).
    fn resolve_stream_channel(&self, stream: &BackendNode) -> Option<String> {
        // Only route to channels present in the scene whose node is alive AND linked to
        // its hardware target. A failed/unrouted channel must never capture app streams.
        let exists = |id: &str| {
            self.active_scene.channels.iter().any(|c| c.id == id) && self.channel_usable(id)
        };
        let key = app_identity(stream.binary.as_deref(), stream.app_name.as_deref());
        if let Some(k) = &key {
            if let Some(ov) = self.state.app_overrides.get(k) {
                if ov == "default" || ov.trim().is_empty() {
                    return None;
                }
                return if exists(ov) { Some(ov.clone()) } else { None };
            }
        }
        if let Some(ch) = match_app(
            &self.active_scene.apps,
            stream.binary.as_deref(),
            stream.app_name.as_deref(),
        ) {
            if exists(ch) {
                return Some(ch.to_string());
            }
        }
        if self.config.general.remember_last_channel {
            if let Some(k) = &key {
                if let Some(ch) = self.state.app_last_channel.get(k) {
                    if exists(ch) {
                        return Some(ch.clone());
                    }
                }
            }
        }
        None
    }

    async fn reconcile_streams(&mut self, now: Instant) {
        let live_ids: HashSet<u32> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_output_stream())
            .map(|n| n.id)
            .collect();
        self.stream_tracks.retain(|id, _| live_ids.contains(id));
        self.pending_moves
            .retain(|id, (_, t)| live_ids.contains(id) && now.duration_since(*t) < PENDING_TTL);

        let streams: Vec<BackendNode> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_output_stream())
            .cloned()
            .collect();
        let mut to_move: Vec<(u32, u32)> = Vec::new();
        let mut updates: Vec<(u32, StreamTrack)> = Vec::new();
        let mut clear_pending: Vec<u32> = Vec::new();
        let mut override_updates: Vec<(String, String)> = Vec::new();
        let mut last_updates: Vec<(String, String)> = Vec::new();

        for stream in streams {
            let current_channel = self.stream_channel_id(stream.id);
            let current_unusable = current_channel
                .as_deref()
                .map(|id| !self.channel_usable(id))
                .unwrap_or(false);
            // WirePlumber restores persisted routes through target.object; check both keys
            // (object supersedes node id in its policy) and treat dangling targets as dead.
            let meta_target_unusable = self.metadata_target_is_unusable(stream.id);
            if current_unusable || meta_target_unusable {
                // Fail-safe: a stream pinned/attached to a failed, unrouted or stale virtual
                // channel never stays muted there. Move it to hardware (if still attached to
                // the broken channel) and clear target.node so WirePlumber follows policy
                // again instead of persisting the dead channel target.
                let fallback_id = self
                    .hardware_fallback_sink_name()
                    .and_then(|name| self.snapshot.node_by_name(&name).map(|n| n.id));
                if current_unusable {
                    if let Some(hw_id) = fallback_id {
                        if let Err(e) = self.backend.move_stream(stream.id, hw_id).await {
                            log::warn!(
                                "fail-safe move stream {} -> hardware {hw_id}: {e}",
                                stream.id
                            );
                        }
                    }
                }
                if let Err(e) = self.backend.clear_stream_target(stream.id).await {
                    log::warn!("fail-safe clear target stream {}: {e}", stream.id);
                } else {
                    self.pending_moves.remove(&stream.id);
                    self.stream_tracks.remove(&stream.id);
                }
                continue;
            }
            let app_key = app_identity(stream.binary.as_deref(), stream.app_name.as_deref());
            let rule_channel = self.resolve_stream_channel(&stream);
            if let (Some(rule), Some(key)) = (&rule_channel, &app_key) {
                if self.config.general.remember_last_channel {
                    last_updates.push((key.clone(), rule.clone()));
                }
            }
            let target_node_id = rule_channel
                .as_deref()
                .and_then(|id| self.snapshot.channel_node(id))
                .map(|n| n.id);
            let pending_target = self.pending_moves.get(&stream.id).map(|(t, _)| *t);
            let meta_target = self.snapshot.metadata_target_node(stream.id);

            match self.stream_tracks.get(&stream.id).cloned() {
                None => {
                    if let (Some(rule), Some(target_id)) = (&rule_channel, target_node_id) {
                        if current_channel.as_deref() != Some(rule.as_str())
                            && pending_target != Some(target_id)
                        {
                            to_move.push((stream.id, target_id));
                        }
                        updates.push((
                            stream.id,
                            StreamTrack {
                                applied_target: Some(target_id),
                                dismissed: false,
                            },
                        ));
                    } else {
                        updates.push((
                            stream.id,
                            StreamTrack {
                                applied_target: None,
                                dismissed: false,
                            },
                        ));
                    }
                }
                Some(mut track) => {
                    let Some(rule) = rule_channel else {
                        if track.applied_target.is_some() || track.dismissed {
                            track.applied_target = None;
                            track.dismissed = false;
                            updates.push((stream.id, track));
                        }
                        continue;
                    };
                    let Some(target_id) = target_node_id else {
                        continue;
                    };
                    if current_channel.as_deref() == Some(rule.as_str()) {
                        clear_pending.push(stream.id);
                        if track.applied_target != Some(target_id) || track.dismissed {
                            track.applied_target = Some(target_id);
                            track.dismissed = false;
                            updates.push((stream.id, track));
                        }
                        continue;
                    }
                    if track.dismissed {
                        continue;
                    }
                    if track.applied_target == Some(target_id) {
                        if let Some(meta) = meta_target {
                            if meta != target_id {
                                // The user moved this stream by hand after we routed it: respect it
                                // and persist the choice as a per-app override. Checked even while
                                // our own move is still pending, otherwise a quick manual move
                                // right after assignment is overwritten.
                                track.dismissed = true;
                                updates.push((stream.id, track));
                                if let Some(key) = &app_key {
                                    let cur = current_channel
                                        .clone()
                                        .filter(|c| {
                                            self.active_scene.channels.iter().any(|ch| ch.id == *c)
                                        })
                                        .unwrap_or_else(|| "default".to_string());
                                    override_updates.push((key.clone(), cur));
                                }
                                continue;
                            }
                        }
                    }
                    if pending_target == Some(target_id) {
                        continue;
                    }
                    to_move.push((stream.id, target_id));
                    track.applied_target = Some(target_id);
                    track.dismissed = false;
                    updates.push((stream.id, track));
                }
            }
        }
        let mut state_changed = false;
        for (key, value) in override_updates {
            if self.state.app_overrides.get(&key).map(|v| v.as_str()) != Some(value.as_str()) {
                self.state.app_overrides.insert(key, value);
                state_changed = true;
            }
        }
        if self.config.general.remember_last_channel {
            for (key, value) in last_updates {
                if self.state.app_last_channel.get(&key).map(|v| v.as_str()) != Some(value.as_str())
                {
                    self.state.app_last_channel.insert(key, value);
                    state_changed = true;
                }
            }
        }
        if state_changed {
            self.persist_state();
        }
        for id in clear_pending {
            self.pending_moves.remove(&id);
        }
        for (id, track) in updates {
            self.stream_tracks.insert(id, track);
        }
        for (stream_id, target_id) in to_move {
            match self.backend.move_stream(stream_id, target_id).await {
                Ok(()) => {
                    self.pending_moves.insert(stream_id, (target_id, now));
                }
                Err(e) => log::warn!("move stream {stream_id} -> {target_id}: {e}"),
            }
        }
    }

    async fn reconcile_default(&mut self, now: Instant) {
        let mode = self
            .active_scene
            .default_sink_mode
            .unwrap_or(self.config.general.default_sink_mode);
        let current = self.current_default_sink();
        let current_is_channel = current
            .as_deref()
            .map(|name| {
                self.snapshot
                    .node_by_name(name)
                    .map(|n| n.is_channel())
                    .unwrap_or_else(|| name.starts_with(CHANNEL_NODE_PREFIX))
            })
            .unwrap_or(false);
        let current_failed = current
            .as_deref()
            .and_then(|name| self.snapshot.node_by_name(name))
            .map(|n| n.is_failed())
            .unwrap_or(false);
        if let Some(cur) = &current {
            if let Some(node) = self.snapshot.node_by_name(cur) {
                if node.is_sink()
                    && !node.is_channel()
                    && !node.is_failed()
                    && self.state.last_hardware_sink.as_deref() != Some(cur.as_str())
                {
                    self.state.last_hardware_sink = Some(cur.clone());
                    self.persist_state();
                }
            }
        }
        let healthy_default_channel = self
            .active_scene
            .default_channel
            .as_deref()
            .filter(|id| {
                self.active_scene.channels.iter().any(|c| c.id == **id) && self.channel_usable(id)
            })
            .and_then(|id| self.snapshot.channel_node(id))
            .map(|n| n.node_name.clone());
        let desired_name: Option<String> = match mode {
            DefaultSinkMode::Hardware => {
                if current_is_channel || current_failed {
                    self.hardware_fallback_sink_name()
                } else {
                    None
                }
            }
            DefaultSinkMode::Channel => {
                if let Some(name) = healthy_default_channel {
                    (current.as_deref() != Some(name.as_str())).then_some(name)
                } else if current_is_channel || current_failed {
                    // Requested channel failed or is not routed to hardware: fall back to a
                    // physical sink instead of keeping the whole system on a dead sink.
                    self.hardware_fallback_sink_name()
                } else {
                    None
                }
            }
        };
        let Some(name) = desired_name else {
            return;
        };
        if let Some((pending_name, _)) = &self.pending_default {
            if pending_name == &name {
                return;
            }
        }
        match self.backend.set_default(DefaultKind::Sink, &name).await {
            Ok(()) => {
                self.snapshot.default_configured_sink = Some(name.clone());
                self.pending_default = Some((name, now));
            }
            Err(e) => log::warn!("set default sink {name}: {e}"),
        }
    }

    async fn apply_scene_params(&mut self) {
        let channels = self.active_scene.channels.clone();
        for ch in channels {
            let Some(node) = self.snapshot.channel_node(&ch.id).map(|n| n.id) else {
                continue;
            };
            let current = self.snapshot.node(node).cloned();
            if let Some(cur) = current {
                if (cur.volume - ch.volume).abs() > 0.005 {
                    if let Err(e) = self.backend.set_volume(node, clamp_volume(ch.volume)).await {
                        log::warn!("set volume {}: {}", ch.id, e);
                    }
                }
                if cur.mute != ch.mute {
                    if let Err(e) = self.backend.set_mute(node, ch.mute).await {
                        log::warn!("set mute {}: {}", ch.id, e);
                    }
                }
            }
        }
        self.refresh_snapshot().await;
    }

    async fn wait_for_channel_node(&mut self, channel_id: &str, timeout: Duration) -> Option<u32> {
        let deadline = Instant::now() + timeout;
        loop {
            self.refresh_snapshot().await;
            if let Some(node) = self.snapshot.channel_node(channel_id) {
                return Some(node.id);
            }
            if Instant::now() >= deadline {
                return None;
            }
            self.reconcile().await;
            // *The node appears on the next PipeWire registry cycle (usually <1 ms). Poll
            //  at 2 ms for the first 40 ms instead of a flat 20 ms so channel creation does
            //  not pay an avoidable scheduler tick; back off to 20 ms after that.*
            let elapsed =
                timeout.saturating_sub(deadline.saturating_duration_since(Instant::now()));
            let pause = if elapsed < Duration::from_millis(40) {
                Duration::from_millis(2)
            } else {
                Duration::from_millis(20)
            };
            tokio::time::sleep(pause).await;
        }
    }

    async fn wait_for_mic_node(&mut self, mic_id: &str, timeout: Duration) -> Option<u32> {
        let deadline = Instant::now() + timeout;
        loop {
            self.refresh_snapshot().await;
            if let Some(node) = self.snapshot.mic_node(mic_id) {
                return Some(node.id);
            }
            if Instant::now() >= deadline {
                return None;
            }
            self.reconcile().await;
            let elapsed =
                timeout.saturating_sub(deadline.saturating_duration_since(Instant::now()));
            let pause = if elapsed < Duration::from_millis(40) {
                Duration::from_millis(2)
            } else {
                Duration::from_millis(20)
            };
            tokio::time::sleep(pause).await;
        }
    }

    // ----- summaries -----

    fn channel_summary(&self, ch: &ChannelConfig) -> Value {
        let node = self.snapshot.channel_node(&ch.id);
        let volume = node.map(|n| n.volume).unwrap_or(ch.volume);
        let mute = node.map(|n| n.mute).unwrap_or(ch.mute);
        let resolved = self.resolve_target_node(&ch.target);
        json!({
            "id": ch.id,
            "name": display_channel_name(ch),
            "node_id": node.map(|n| n.id),
            "node_name": ch.node_name(),
            "target": ch.target,
            "resolved_target": resolved.map(|n| n.node_name.clone()),
            "resolved_target_id": resolved.map(|n| n.id),
            "routed": self.channel_routed(&ch.id),
            "failed": node.map(|n| n.is_failed()).unwrap_or(false),
            "volume": volume,
            "volume_percent": volume_to_percent(volume),
            "mute": mute,
        })
    }

    fn channels_json(&self) -> Vec<Value> {
        self.active_scene
            .channels
            .iter()
            .map(|c| self.channel_summary(c))
            .collect()
    }

    fn mic_summary(&self, mic: &MicConfig) -> Value {
        let node = self.snapshot.mic_node(&mic.id);
        let volume = node.map(|n| n.volume).unwrap_or(mic.volume);
        let mute = node.map(|n| n.mute).unwrap_or(mic.mute);
        let resolved = self.resolve_source_node(&mic.source);
        let resolved_mix: Vec<Value> = mic
            .mix
            .iter()
            .map(|entry| {
                let src = self.resolve_source_node(entry);
                json!({
                    "source": entry,
                    "resolved": src.map(|n| n.node_name.clone()),
                    "node_id": src.map(|n| n.id),
                    "linked": src
                        .map(|n| self.mic_has_link_from(&mic.id, n.id))
                        .unwrap_or(false),
                })
            })
            .collect();
        let resolved_sources: Vec<Value> = self
            .resolve_mic_sources(mic)
            .iter()
            .map(|n| {
                json!({
                    "node_name": n.node_name,
                    "node_id": n.id,
                    "linked": self.mic_has_link_from(&mic.id, n.id),
                })
            })
            .collect();
        json!({
            "id": mic.id,
            "name": display_mic_name(mic),
            "node_id": node.map(|n| n.id),
            "node_name": mic.node_name(),
            "source": mic.source,
            "mix": mic.mix,
            "resolved_source": resolved.map(|n| n.node_name.clone()),
            "resolved_source_id": resolved.map(|n| n.id),
            "resolved_mix": resolved_mix,
            "resolved_sources": resolved_sources,
            "linked": self.mic_linked(&mic.id),
            "failed": node.map(|n| n.is_failed()).unwrap_or(false),
            "volume": volume,
            "volume_percent": volume_to_percent(volume),
            "mute": mute,
        })
    }

    fn mics_json(&self) -> Vec<Value> {
        self.active_scene
            .mics
            .iter()
            .map(|m| self.mic_summary(m))
            .collect()
    }

    fn profiles_json(&self) -> Vec<Value> {
        let sink = self.physical_default_sink_name();
        let source = self.physical_default_source_name();
        self.config
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| {
                json!({
                    "index": i,
                    "scene": p.scene,
                    "sink": p.sink,
                    "source": p.source,
                    "priority": p.priority,
                    "matched": profile_matches(p, sink.as_deref(), source.as_deref()),
                    "scene_exists": self.scenes.contains_key(&p.scene)
                        || scene_path(&self.paths.scenes_dir, &p.scene).exists(),
                })
            })
            .collect()
    }

    fn streams_json(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for node in &self.snapshot.nodes {
            if !(node.is_output_stream() || node.is_input_stream()) {
                continue;
            }
            let channel = if node.is_output_stream() {
                self.stream_channel_id(node.id)
            } else {
                None
            };
            let target_node = self.snapshot.metadata_target_node(node.id);
            out.push(json!({
                "id": node.id,
                "serial": node.serial,
                "app_name": node.app_name,
                "binary": node.binary,
                "media_name": node.media_name,
                "media_class": node.media_class,
                "is_input": node.is_input_stream(),
                "channel": channel,
                "target_node": target_node,
                "volume": node.volume,
                "volume_percent": volume_to_percent(node.volume),
                "mute": node.mute,
                "state": node.state,
            }));
        }
        out
    }

    fn devices_json(&self) -> Vec<Value> {
        let default_sink = self
            .snapshot
            .default_effective_sink
            .clone()
            .or_else(|| self.snapshot.default_configured_sink.clone());
        let default_source = self
            .snapshot
            .default_effective_source
            .clone()
            .or_else(|| self.snapshot.default_configured_source.clone());
        let mut out = Vec::new();
        for node in &self.snapshot.nodes {
            let kind = if node.is_channel() {
                "channel"
            } else if node.is_mic() {
                "mic"
            } else if node.is_sink() {
                "sink"
            } else if node.is_source() {
                "source"
            } else {
                continue;
            };
            let is_default = match kind {
                "source" => default_source.as_deref() == Some(node.node_name.as_str()),
                _ => default_sink.as_deref() == Some(node.node_name.as_str()),
            };
            let channel_id = node.channel_id();
            let (target, resolved_target, routed) = match channel_id {
                Some(id) => {
                    let ch = self.active_scene.channels.iter().find(|c| c.id == id);
                    let resolved = ch.and_then(|c| self.resolve_target_node(&c.target));
                    (
                        ch.map(|c| c.target.clone()),
                        resolved.map(|n| n.node_name.clone()),
                        self.channel_routed(id),
                    )
                }
                None => (None, None, false),
            };
            out.push(json!({
                "kind": kind,
                "id": node.id,
                "node_name": node.node_name,
                "description": node.description,
                "media_class": node.media_class,
                "volume": node.volume,
                "volume_percent": volume_to_percent(node.volume),
                "mute": node.mute,
                "is_default": is_default,
                "is_virtual": node.is_virtual,
                "state": node.state,
                "priority": node.priority,
                "channel_id": channel_id,
                "mic_id": node.mic_id(),
                "is_mic": node.is_mic(),
                "target": target,
                "resolved_target": resolved_target,
                "routed": routed,
            }));
        }
        out
    }

    fn scene_dirty(&self) -> bool {
        match self.scenes.get(&self.active_scene.id) {
            Some(saved) => saved != &self.active_scene,
            None => true,
        }
    }

    fn status_json(&self) -> Value {
        let default_sink = self
            .snapshot
            .default_effective_sink
            .as_deref()
            .or(self.snapshot.default_configured_sink.as_deref())
            .and_then(|name| self.snapshot.node_by_name(name))
            .map(|n| {
                json!({
                    "id": n.id,
                    "node_name": n.node_name,
                    "description": n.description,
                    "is_channel": n.is_channel(),
                })
            });
        let default_source = self
            .snapshot
            .default_effective_source
            .as_deref()
            .or(self.snapshot.default_configured_source.as_deref())
            .and_then(|name| self.snapshot.node_by_name(name))
            .map(|n| {
                json!({
                    "id": n.id,
                    "node_name": n.node_name,
                    "description": n.description,
                })
            });
        let mode = self
            .active_scene
            .default_sink_mode
            .unwrap_or(self.config.general.default_sink_mode);
        let streams = self.streams_json();
        let apps: Vec<Value> = streams
            .iter()
            .filter(|s| s["is_input"] == json!(false))
            .cloned()
            .collect();
        let degraded = self.active_scene.channels.iter().any(|c| {
            self.snapshot
                .channel_node(&c.id)
                .map(|n| n.is_failed())
                .unwrap_or(false)
        }) || self.active_scene.mics.iter().any(|m| {
            self.snapshot
                .mic_node(&m.id)
                .map(|n| n.is_failed())
                .unwrap_or(false)
        });
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "pipewire_version": self.snapshot.pw_version,
            "active_scene": self.active_scene.id,
            "scene_name": display_scene_name(&self.active_scene),
            "scene_dirty": self.scene_dirty(),
            "degraded": degraded,
            "default_sink_mode": mode.as_str(),
            "default_channel": self.active_scene.default_channel,
            "default_sink": default_sink,
            "default_source": default_source,
            "channels": self.channels_json(),
            "mics": self.mics_json(),
            "apps": apps,
            "profiles": self.profiles_json(),
            "overrides": self.state.app_overrides,
            "last_channels": self.state.app_last_channel,
            "remember_last_channel": self.config.general.remember_last_channel,
            "revision": self.revision,
        })
    }

    fn fingerprint(&self) -> Value {
        let mut fp = json!({
            "status": self.status_json(),
            "devices": self.devices_json(),
            "streams": self.streams_json(),
            "scene_dirty": self.scene_dirty(),
        });
        // The revision field is part of status_json but must not affect the fingerprint.
        if let Some(obj) = fp.get_mut("status").and_then(|s| s.as_object_mut()) {
            obj.remove("revision");
        }
        fp
    }

    async fn publish_if_changed(&mut self) {
        let fp = self.fingerprint();
        if self.last_fingerprint.as_ref() == Some(&fp) {
            return;
        }
        let changes = compute_changes(self.last_fingerprint.as_ref(), &fp);
        self.last_fingerprint = Some(fp);
        self.revision += 1;
        let default_sink = self
            .snapshot
            .default_effective_sink
            .clone()
            .or_else(|| self.snapshot.default_configured_sink.clone());
        let default_source = self
            .snapshot
            .default_effective_source
            .clone()
            .or_else(|| self.snapshot.default_configured_source.clone());
        let payload = json!({
            "jsonrpc": "2.0",
            "method": "state.changed",
            "params": {
                "revision": self.revision,
                "active_scene": self.active_scene.id,
                "scene_name": display_scene_name(&self.active_scene),
                "default_sink": default_sink,
                "default_source": default_source,
                "changes": changes,
                "timestamp_ms": now_ms(),
            },
        });
        let _ = self.events_tx.send(payload);
    }

    // ----- RPC dispatch -----

    async fn dispatch(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "status.get" => {
                self.refresh_snapshot().await;
                Ok(self.status_json())
            }
            "devices.list" => {
                self.refresh_snapshot().await;
                Ok(json!({ "devices": self.devices_json() }))
            }
            "streams.list" => {
                self.refresh_snapshot().await;
                Ok(json!({ "streams": self.streams_json() }))
            }
            // *Single-round-trip snapshot for the GUI: same shapes as status.get,
            //  devices.list, streams.list and scene.list nested under one object.*
            "snapshot.get" => {
                self.refresh_snapshot().await;
                let devices = json!({ "devices": self.devices_json() });
                let streams = json!({ "streams": self.streams_json() });
                let scenes = self.rpc_scene_list();
                let mics = json!({ "mics": self.mics_json() });
                Ok(json!({
                    "status": self.status_json(),
                    "devices": devices,
                    "streams": streams,
                    "scenes": scenes,
                    "mics": mics,
                }))
            }
            "channel.list" => {
                self.refresh_snapshot().await;
                Ok(json!({ "channels": self.channels_json() }))
            }
            "channel.create" => self.rpc_channel_create(params).await,
            "channel.update" => self.rpc_channel_update(params).await,
            "channel.remove" => self.rpc_channel_remove(params).await,
            "channel.set_volume" => self.rpc_channel_set_volume(params).await,
            "channel.set_mute" => self.rpc_channel_set_mute(params).await,
            "channel.set_target" => self.rpc_channel_set_target(params).await,
            "mic.list" => {
                self.refresh_snapshot().await;
                Ok(json!({ "mics": self.mics_json() }))
            }
            "mic.create" => self.rpc_mic_create(params).await,
            "mic.update" => self.rpc_mic_update(params).await,
            "mic.remove" => self.rpc_mic_remove(params).await,
            "mic.set_volume" => self.rpc_mic_set_volume(params).await,
            "mic.set_mute" => self.rpc_mic_set_mute(params).await,
            "mic.set_source" => self.rpc_mic_set_source(params).await,
            "mic.set_mix" => self.rpc_mic_set_mix(params).await,
            "profile.list" => Ok(json!({ "profiles": self.profiles_json() })),
            "profile.add" => self.rpc_profile_add(params).await,
            "profile.remove" => self.rpc_profile_remove(params).await,
            "app.assign" => self.rpc_app_assign(params).await,
            "app.override" => self.rpc_app_override(params).await,
            "app.clear_override" => self.rpc_app_clear_override(params).await,
            "app.unassign" => self.rpc_app_unassign(params).await,
            "app.set_volume" => self.rpc_app_set_volume(params).await,
            "app.set_mute" => self.rpc_app_set_mute(params).await,
            "default.set" => self.rpc_default_set(params).await,
            "scene.list" => Ok(self.rpc_scene_list()),
            "scene.load" => self.rpc_scene_load(params).await,
            "scene.save" => self.rpc_scene_save(params).await,
            "scene.delete" => self.rpc_scene_delete(params).await,
            "scene.duplicate" => self.rpc_scene_duplicate(params).await,
            other => Err(RpcError::method_not_found(format!(
                "unknown method `{other}`"
            ))),
        }
    }

    async fn rpc_channel_create(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        if !is_valid_slug(&id) {
            return Err(RpcError::invalid_params(format!(
                "channel id must match [a-z0-9_-]+ (1..=48 chars), got {id:?}"
            )));
        }
        if self.active_scene.channels.iter().any(|c| c.id == id) {
            return Err(RpcError::app(format!("channel {id:?} already exists")));
        }
        let name = opt_str(&params, "name").unwrap_or_else(|| id.clone());
        let target = opt_str(&params, "target").unwrap_or_else(|| "auto".to_string());
        if target.trim().is_empty() {
            return Err(RpcError::invalid_params("`target` cannot be empty"));
        }
        let volume = clamp_volume(opt_volume(&params, "volume")?.unwrap_or(1.0));
        let mute = opt_bool(&params, "mute").unwrap_or(false);
        let ch = ChannelConfig {
            id,
            name,
            target,
            volume,
            mute,
        };
        self.active_scene.channels.push(ch.clone());
        self.persist_state();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.wait_for_channel_node(&ch.id, Duration::from_millis(800))
            .await;
        // Run one more reconcile once the node appears so links are created immediately.
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "channel": self.channel_summary(&ch) }))
    }

    async fn rpc_channel_update(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let name = opt_str(&params, "name");
        let target = opt_str(&params, "target");
        let volume = opt_volume(&params, "volume")?;
        let mute = opt_bool(&params, "mute");
        let idx = self
            .active_scene
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| RpcError::app(format!("channel {id:?} not found")))?;
        if let Some(n) = name {
            self.active_scene.channels[idx].name = n;
        }
        if let Some(t) = target {
            if t.trim().is_empty() {
                return Err(RpcError::invalid_params("`target` cannot be empty"));
            }
            self.active_scene.channels[idx].target = t;
        }
        if let Some(v) = volume {
            self.active_scene.channels[idx].volume = clamp_volume(v);
        }
        if let Some(m) = mute {
            self.active_scene.channels[idx].mute = m;
        }
        self.persist_state();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        if let Some(node) = self.snapshot.channel_node(&id).map(|n| n.id) {
            let ch = self.active_scene.channels[idx].clone();
            let _ = self.backend.set_volume(node, clamp_volume(ch.volume)).await;
            let _ = self.backend.set_mute(node, ch.mute).await;
            self.refresh_snapshot().await;
        }
        self.publish_if_changed().await;
        let ch = self.active_scene.channels[idx].clone();
        Ok(json!({ "channel": self.channel_summary(&ch) }))
    }

    async fn rpc_channel_remove(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let idx = self
            .active_scene
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| RpcError::app(format!("channel {id:?} not found")))?;
        // Rescue streams off the channel before removing/destroying its node so WirePlumber
        // immediately moves active playback back to hardware and clears target metadata.
        self.refresh_snapshot().await;
        self.rescue_streams_from_channels(Some(&id)).await;
        self.active_scene.channels.remove(idx);
        self.active_scene.apps.retain(|r| r.channel != id);
        if self.active_scene.default_channel.as_deref() == Some(id.as_str()) {
            self.active_scene.default_channel =
                self.active_scene.channels.first().map(|c| c.id.clone());
        }
        self.state.channels.remove(&id);
        self.state.app_overrides.retain(|_, v| v != &id);
        self.state.app_last_channel.retain(|_, v| v != &id);
        self.stream_tracks.clear();
        self.pending_moves.clear();
        self.persist_state();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "removed": id }))
    }

    async fn rpc_channel_set_volume(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let volume = opt_volume(&params, "volume")?
            .ok_or_else(|| RpcError::invalid_params("missing `volume`"))?;
        let idx = self
            .active_scene
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| RpcError::app(format!("channel {id:?} not found")))?;
        self.active_scene.channels[idx].volume = clamp_volume(volume);
        if let Some(node) = self.snapshot.channel_node(&id).map(|n| n.id) {
            if let Err(e) = self.backend.set_volume(node, clamp_volume(volume)).await {
                return Err(RpcError::app(format!("set volume: {e}")));
            }
        } else {
            self.reconcile().await;
            if let Some(node) = self
                .wait_for_channel_node(&id, Duration::from_millis(500))
                .await
            {
                let _ = self.backend.set_volume(node, clamp_volume(volume)).await;
            }
        }
        self.persist_state();
        self.maybe_autosave_scene();
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let ch = self.active_scene.channels[idx].clone();
        Ok(json!({ "channel": self.channel_summary(&ch) }))
    }

    async fn rpc_channel_set_mute(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let idx = self
            .active_scene
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| RpcError::app(format!("channel {id:?} not found")))?;
        let mute = match opt_bool(&params, "mute") {
            Some(m) => m,
            None => match opt_str(&params, "mode") {
                Some(mode) => parse_on_off(&mode, self.active_scene.channels[idx].mute)
                    .map_err(RpcError::invalid_params)?,
                None => return Err(RpcError::invalid_params("missing `mute`")),
            },
        };
        self.active_scene.channels[idx].mute = mute;
        if let Some(node) = self.snapshot.channel_node(&id).map(|n| n.id) {
            if let Err(e) = self.backend.set_mute(node, mute).await {
                return Err(RpcError::app(format!("set mute: {e}")));
            }
        } else {
            self.reconcile().await;
            if let Some(node) = self
                .wait_for_channel_node(&id, Duration::from_millis(500))
                .await
            {
                let _ = self.backend.set_mute(node, mute).await;
            }
        }
        self.persist_state();
        self.maybe_autosave_scene();
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let ch = self.active_scene.channels[idx].clone();
        Ok(json!({ "channel": self.channel_summary(&ch) }))
    }

    async fn rpc_channel_set_target(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let target = req_str(&params, "target")?;
        let idx = self
            .active_scene
            .channels
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| RpcError::app(format!("channel {id:?} not found")))?;
        if target != "auto" && self.resolve_target_node(&target).is_none() {
            return Err(RpcError::app(format!(
                "sink {target:?} not found (use `auto` or an existing Audio/Sink node.name)"
            )));
        }
        self.active_scene.channels[idx].target = target;
        self.pending_links.clear();
        self.persist_state();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let ch = self.active_scene.channels[idx].clone();
        Ok(json!({ "channel": self.channel_summary(&ch) }))
    }

    async fn rpc_mic_create(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        if !is_valid_slug(&id) {
            return Err(RpcError::invalid_params(format!(
                "mic id must match [a-z0-9_-]+ (1..=48 chars), got {id:?}"
            )));
        }
        if self.active_scene.mics.iter().any(|m| m.id == id) {
            return Err(RpcError::app(format!("mic {id:?} already exists")));
        }
        let name = opt_str(&params, "name").unwrap_or_else(|| id.clone());
        let source = opt_str(&params, "source").unwrap_or_else(|| "auto".to_string());
        if source.trim().is_empty() {
            return Err(RpcError::invalid_params("`source` cannot be empty"));
        }
        let volume = clamp_volume(opt_volume(&params, "volume")?.unwrap_or(1.0));
        let mute = opt_bool(&params, "mute").unwrap_or(false);
        let mix = opt_string_list(&params, "mix")?;
        for entry in &mix {
            self.validate_mic_source_ref(entry)?;
        }
        let mic = MicConfig {
            id,
            name,
            source,
            mix,
            volume,
            mute,
        };
        self.active_scene.mics.push(mic.clone());
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.wait_for_mic_node(&mic.id, Duration::from_millis(800))
            .await;
        // *The node appeared in the snapshot; run one more reconcile so its source links
        //  exist before the summary is computed and returned.*
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    async fn rpc_mic_update(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let name = opt_str(&params, "name");
        let source = opt_str(&params, "source");
        let mix = match params.get("mix") {
            None | Some(Value::Null) => None,
            Some(_) => Some(opt_string_list(&params, "mix")?),
        };
        let volume = opt_volume(&params, "volume")?;
        let mute = opt_bool(&params, "mute");
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        if let Some(n) = name {
            self.active_scene.mics[idx].name = n;
        }
        let mut links_changed = false;
        if let Some(src) = source {
            if src.trim().is_empty() {
                return Err(RpcError::invalid_params("`source` cannot be empty"));
            }
            self.active_scene.mics[idx].source = src;
            links_changed = true;
        }
        if let Some(list) = mix {
            for entry in &list {
                self.validate_mic_source_ref(entry)?;
            }
            self.active_scene.mics[idx].mix = list;
            links_changed = true;
        }
        if let Some(v) = volume {
            self.active_scene.mics[idx].volume = clamp_volume(v);
        }
        if let Some(m) = mute {
            self.active_scene.mics[idx].mute = m;
        }
        if links_changed {
            self.pending_links.clear();
        }
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        if let Some(node) = self.snapshot.mic_node(&id).map(|n| n.id) {
            let mic = self.active_scene.mics[idx].clone();
            let _ = self
                .backend
                .set_volume(node, clamp_volume(mic.volume))
                .await;
            let _ = self.backend.set_mute(node, mic.mute).await;
            self.refresh_snapshot().await;
        }
        self.publish_if_changed().await;
        let mic = self.active_scene.mics[idx].clone();
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    async fn rpc_mic_remove(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        self.active_scene.mics.remove(idx);
        self.pending_mic_creates.remove(&id);
        self.initialized_mics.remove(&id);
        self.recent_mics.remove(&id);
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "removed": id }))
    }

    async fn rpc_mic_set_volume(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let volume = opt_volume(&params, "volume")?
            .ok_or_else(|| RpcError::invalid_params("missing `volume`"))?;
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        self.active_scene.mics[idx].volume = clamp_volume(volume);
        if let Some(node) = self.snapshot.mic_node(&id).map(|n| n.id) {
            if let Err(e) = self.backend.set_volume(node, clamp_volume(volume)).await {
                return Err(RpcError::app(format!("set mic volume: {e}")));
            }
        } else {
            self.reconcile().await;
            if let Some(node) = self
                .wait_for_mic_node(&id, Duration::from_millis(500))
                .await
            {
                let _ = self.backend.set_volume(node, clamp_volume(volume)).await;
            }
        }
        self.maybe_autosave_scene();
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let mic = self.active_scene.mics[idx].clone();
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    async fn rpc_mic_set_mute(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        let mute = match opt_bool(&params, "mute") {
            Some(m) => m,
            None => match opt_str(&params, "mode") {
                Some(mode) => parse_on_off(&mode, self.active_scene.mics[idx].mute)
                    .map_err(RpcError::invalid_params)?,
                None => return Err(RpcError::invalid_params("missing `mute`")),
            },
        };
        self.active_scene.mics[idx].mute = mute;
        if let Some(node) = self.snapshot.mic_node(&id).map(|n| n.id) {
            if let Err(e) = self.backend.set_mute(node, mute).await {
                return Err(RpcError::app(format!("set mic mute: {e}")));
            }
        } else {
            self.reconcile().await;
            if let Some(node) = self
                .wait_for_mic_node(&id, Duration::from_millis(500))
                .await
            {
                let _ = self.backend.set_mute(node, mute).await;
            }
        }
        self.maybe_autosave_scene();
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let mic = self.active_scene.mics[idx].clone();
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    async fn rpc_mic_set_source(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let source = req_str(&params, "source")?;
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        if source != "auto" {
            self.validate_mic_source_ref(&source)?;
        }
        self.active_scene.mics[idx].source = source;
        self.pending_links.clear();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let mic = self.active_scene.mics[idx].clone();
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    async fn rpc_mic_set_mix(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let list = if params.get("sources").is_some() {
            opt_string_list(&params, "sources")?
        } else if params.get("mix").is_some() {
            opt_string_list(&params, "mix")?
        } else {
            return Err(RpcError::invalid_params("missing `mix`/`sources` array"));
        };
        let idx = self
            .active_scene
            .mics
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| RpcError::app(format!("mic {id:?} not found")))?;
        for entry in &list {
            self.validate_mic_source_ref(entry)?;
        }
        self.active_scene.mics[idx].mix = list;
        self.pending_links.clear();
        self.maybe_autosave_scene();
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        let mic = self.active_scene.mics[idx].clone();
        Ok(json!({ "mic": self.mic_summary(&mic) }))
    }

    /// Validate an explicit mic source/mix entry: `auto` is only valid for the primary
    /// `source`; otherwise it must resolve to a physical source or a configured channel.
    fn validate_mic_source_ref(&self, entry: &str) -> Result<(), RpcError> {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return Err(RpcError::invalid_params("mic source cannot be empty"));
        }
        if trimmed == "auto" {
            return Ok(());
        }
        if self.resolve_source_node(trimmed).is_some()
            || self.active_scene.channels.iter().any(|c| c.id == trimmed)
        {
            return Ok(());
        }
        Err(RpcError::app(format!(
            "source {entry:?} not found (use `auto`, a physical Audio/Source node.name, or a channel id / `soberano.channel.<id>`)"
        )))
    }

    async fn rpc_profile_add(&mut self, params: Value) -> Result<Value, RpcError> {
        let scene = req_str(&params, "scene")?;
        if !is_valid_slug(&scene) {
            return Err(RpcError::invalid_params(format!(
                "scene must be a slug ([a-z0-9_-]+), got {scene:?}"
            )));
        }
        let sink = opt_str(&params, "sink").filter(|s| !s.trim().is_empty());
        let source = opt_str(&params, "source").filter(|s| !s.trim().is_empty());
        if sink.is_none() && source.is_none() {
            return Err(RpcError::invalid_params(
                "profile needs sink and/or source glob",
            ));
        }
        let priority = opt_i32(&params, "priority")?.unwrap_or(0);
        self.config.profiles.push(ProfileConfig {
            scene,
            sink,
            source,
            priority,
        });
        validate_config(&self.config).map_err(RpcError::invalid_params)?;
        save_config(&self.paths.config_file, &self.config)
            .map_err(|e| RpcError::app(format!("{e:#}")))?;
        self.publish_if_changed().await;
        Ok(json!({ "profiles": self.profiles_json() }))
    }

    async fn rpc_profile_remove(&mut self, params: Value) -> Result<Value, RpcError> {
        let index = req_u32(&params, "index")? as usize;
        if index >= self.config.profiles.len() {
            return Err(RpcError::app(format!("profile index {index} out of range")));
        }
        self.config.profiles.remove(index);
        save_config(&self.paths.config_file, &self.config)
            .map_err(|e| RpcError::app(format!("{e:#}")))?;
        self.publish_if_changed().await;
        Ok(json!({ "removed": index, "profiles": self.profiles_json() }))
    }

    async fn rpc_app_assign(&mut self, params: Value) -> Result<Value, RpcError> {
        let channel_id = req_str(&params, "channel")?;
        if !self
            .active_scene
            .channels
            .iter()
            .any(|c| c.id == channel_id)
        {
            return Err(RpcError::app(format!("channel {channel_id:?} not found")));
        }
        let stream_id_param = opt_u32(&params, "stream_id")?;
        let match_param = opt_str(&params, "match").or_else(|| opt_str(&params, "app"));
        let priority_opt = opt_i32(&params, "priority")?;
        self.refresh_snapshot().await;
        let target_node = self
            .snapshot
            .channel_node(&channel_id)
            .filter(|_| self.channel_usable(&channel_id))
            .map(|n| n.id);
        let mut moved_stream: Option<u32> = None;
        let mut rule_added = false;
        let mut rule_updated = false;

        // Resolve live streams to move: move every matching output stream (including
        // sibling streams from the same multi-stream game/app, e.g. audio stream #1 & #2).
        let stream_node: Option<BackendNode> = if let Some(sid) = stream_id_param {
            self.snapshot
                .nodes
                .iter()
                .find(|n| n.id == sid && (n.is_output_stream() || n.is_input_stream()))
                .cloned()
        } else if let Some(m) = &match_param {
            self.snapshot
                .nodes
                .iter()
                .filter(|n| n.is_output_stream())
                .find(|n| stream_matches(n, m))
                .cloned()
        } else {
            None
        };
        let mut streams_to_move: Vec<BackendNode> = Vec::new();
        if let Some(primary) = &stream_node {
            streams_to_move.push(primary.clone());
            if primary.is_output_stream() {
                if let Some(pkey) =
                    app_identity(primary.binary.as_deref(), primary.app_name.as_deref())
                {
                    for other in self
                        .snapshot
                        .nodes
                        .iter()
                        .filter(|n| n.is_output_stream() && n.id != primary.id)
                    {
                        if app_identity(other.binary.as_deref(), other.app_name.as_deref())
                            .as_deref()
                            == Some(pkey.as_str())
                        {
                            streams_to_move.push(other.clone());
                        }
                    }
                }
            }
        } else if let Some(m) = &match_param {
            streams_to_move = self
                .snapshot
                .nodes
                .iter()
                .filter(|n| n.is_output_stream() && stream_matches(n, m))
                .cloned()
                .collect();
        }

        if !streams_to_move.is_empty() {
            let mut target_id_opt = target_node;
            if target_id_opt.is_none() {
                self.reconcile().await;
                target_id_opt = self
                    .wait_for_channel_node(&channel_id, Duration::from_millis(800))
                    .await;
            }
            // Never move a live stream into a failed/unrouted virtual channel; the rule is
            // still persisted and reconcile applies it automatically once the channel heals.
            let target_id_opt = target_id_opt.filter(|_| self.channel_usable(&channel_id));
            if let Some(target_id) = target_id_opt {
                for stream in &streams_to_move {
                    if let Err(e) = self.backend.move_stream(stream.id, target_id).await {
                        return Err(RpcError::app(format!("move stream {}: {e}", stream.id)));
                    }
                    if moved_stream.is_none() {
                        moved_stream = Some(stream.id);
                    }
                    self.pending_moves
                        .insert(stream.id, (target_id, Instant::now()));
                    self.stream_tracks.insert(
                        stream.id,
                        StreamTrack {
                            applied_target: Some(target_id),
                            dismissed: false,
                        },
                    );
                }
            }
        }

        // Persist a rule on the active scene using the stream identity (or the match string).
        let (match_binary, match_name) = match (&stream_node, &match_param) {
            (Some(stream), _) => {
                if let Some(bin) = stream.binary.clone().filter(|b| !b.is_empty()) {
                    (Some(bin), None)
                } else if let Some(name) = stream.app_name.clone().filter(|a| !a.is_empty()) {
                    (None, Some(name))
                } else {
                    (match_param.clone(), None)
                }
            }
            (None, Some(m)) => (Some(m.clone()), None),
            (None, None) => (None, None),
        };
        let mut keys: Vec<String> = Vec::new();
        if let Some(stream) = &stream_node {
            if let Some(k) = app_identity(stream.binary.as_deref(), stream.app_name.as_deref()) {
                keys.push(k);
            }
        }
        if let Some(m) = &match_param {
            let k = m.trim().to_ascii_lowercase();
            if !k.is_empty() {
                keys.push(k);
            }
        }
        keys.sort();
        keys.dedup();
        if match_binary.is_some() || match_name.is_some() {
            // Update an existing rule with the same matchers instead of stacking duplicates
            // (otherwise the old rule would keep winning with equal priority).
            if let Some(existing) = self
                .active_scene
                .apps
                .iter_mut()
                .find(|r| r.match_binary == match_binary && r.match_name == match_name)
            {
                let mut changed = false;
                if existing.channel != channel_id {
                    existing.channel = channel_id.clone();
                    changed = true;
                }
                if let Some(p) = priority_opt {
                    if existing.priority != p {
                        existing.priority = p;
                        changed = true;
                    }
                }
                if !existing.enabled {
                    existing.enabled = true;
                    changed = true;
                }
                rule_updated = changed;
            } else {
                self.active_scene.apps.push(AppRule {
                    match_binary,
                    match_name,
                    channel: channel_id.clone(),
                    priority: priority_opt.unwrap_or(0),
                    enabled: true,
                });
                rule_added = true;
            }
            // Explicit assignment wins over any manual override; remember the channel if opted in.
            let mut state_changed = false;
            for key in &keys {
                if self.state.app_overrides.remove(key).is_some() {
                    state_changed = true;
                }
                if self.config.general.remember_last_channel
                    && self.state.app_last_channel.get(key).map(|v| v.as_str())
                        != Some(channel_id.as_str())
                {
                    self.state
                        .app_last_channel
                        .insert(key.clone(), channel_id.clone());
                    state_changed = true;
                }
            }
            if state_changed {
                self.persist_state();
            }
            // New/updated rule: clear dismissals so existing streams are re-evaluated.
            self.stream_tracks
                .retain(|_, t| t.applied_target.is_some() && !t.dismissed);
        }
        self.maybe_autosave_scene();
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({
            "stream_id": moved_stream,
            "channel": channel_id,
            "channel_routed": self.channel_usable(&channel_id),
            "rule_added": rule_added,
            "rule_updated": rule_updated,
            "priority": priority_opt,
            "rules": self.active_scene.apps.len(),
        }))
    }

    async fn rpc_app_unassign(&mut self, params: Value) -> Result<Value, RpcError> {
        let stream_id_param = opt_u32(&params, "stream_id")?;
        let match_param = opt_str(&params, "match").or_else(|| opt_str(&params, "app"));
        self.refresh_snapshot().await;

        let mut target_streams: Vec<BackendNode> = Vec::new();
        if let Some(sid) = stream_id_param {
            if let Some(n) = self
                .snapshot
                .nodes
                .iter()
                .find(|n| n.id == sid && n.is_output_stream())
            {
                target_streams.push(n.clone());
            }
        } else if let Some(m) = &match_param {
            target_streams = self
                .snapshot
                .nodes
                .iter()
                .filter(|n| n.is_output_stream())
                .filter(|n| {
                    n.binary
                        .as_deref()
                        .map(|b| b.eq_ignore_ascii_case(m) || glob_match(m, b))
                        .unwrap_or(false)
                        || n.app_name
                            .as_deref()
                            .map(|a| a.eq_ignore_ascii_case(m) || glob_match(m, a))
                            .unwrap_or(false)
                        || n.node_name.to_lowercase().contains(&m.to_lowercase())
                })
                .cloned()
                .collect();
        }

        let fallback_id = self
            .hardware_fallback_sink_name()
            .and_then(|name| self.snapshot.node_by_name(&name).map(|n| n.id));
        // Include sibling streams sharing the same app identity when unassigning via stream_id
        // so multi-stream apps return completely to the hardware default sink.
        if let Some(primary) = target_streams.first().cloned() {
            if stream_id_param.is_some() {
                if let Some(pkey) =
                    app_identity(primary.binary.as_deref(), primary.app_name.as_deref())
                {
                    for other in self
                        .snapshot
                        .nodes
                        .iter()
                        .filter(|n| n.is_output_stream() && n.id != primary.id)
                    {
                        if app_identity(other.binary.as_deref(), other.app_name.as_deref())
                            .as_deref()
                            == Some(pkey.as_str())
                        {
                            target_streams.push(other.clone());
                        }
                    }
                }
            }
        }
        let mut moved = Vec::new();
        for stream in &target_streams {
            // Explicitly move live streams off any virtual channel onto the hardware sink
            // BEFORE clearing metadata; in WirePlumber 0.5 clearing target.* alone can leave
            // an already-running stream pinned to `soberano.channel.*` via stream-properties.
            if self.stream_channel_id(stream.id).is_some() {
                if let Some(hw_id) = fallback_id {
                    let _ = self.backend.move_stream(stream.id, hw_id).await;
                }
            }
            if let Err(e) = self.backend.clear_stream_target(stream.id).await {
                return Err(RpcError::app(format!("unassign stream {}: {e}", stream.id)));
            }
            self.pending_moves.remove(&stream.id);
            self.stream_tracks.remove(&stream.id);
            moved.push(stream.id);
        }

        let before = self.active_scene.apps.len();
        if let Some(sid) = stream_id_param {
            if let Some(stream) = self.snapshot.node(sid) {
                let bin = stream.binary.clone();
                let name = stream.app_name.clone();
                self.active_scene.apps.retain(|r| {
                    let bin_match = match (&r.match_binary, &bin) {
                        (Some(p), Some(b)) => p.eq_ignore_ascii_case(b),
                        _ => false,
                    };
                    let name_match = match (&r.match_name, &name) {
                        (Some(p), Some(a)) => p.eq_ignore_ascii_case(a),
                        _ => false,
                    };
                    !(bin_match || name_match)
                });
            }
        } else if let Some(m) = &match_param {
            let m_lower = m.to_lowercase();
            self.active_scene.apps.retain(|r| {
                let hit_bin = r
                    .match_binary
                    .as_deref()
                    .map(|p| {
                        p.eq_ignore_ascii_case(m) || glob_match(m, p) || p.to_lowercase() == m_lower
                    })
                    .unwrap_or(false);
                let hit_name = r
                    .match_name
                    .as_deref()
                    .map(|p| {
                        p.eq_ignore_ascii_case(m) || glob_match(m, p) || p.to_lowercase() == m_lower
                    })
                    .unwrap_or(false);
                !(hit_bin || hit_name)
            });
        }
        let rules_removed = before - self.active_scene.apps.len();
        // Unassign also drops any manual override / remembered channel for the app.
        let mut keys: Vec<String> = Vec::new();
        for stream in &target_streams {
            if let Some(k) = app_identity(stream.binary.as_deref(), stream.app_name.as_deref()) {
                keys.push(k);
            }
        }
        if let Some(m) = &match_param {
            let k = m.trim().to_ascii_lowercase();
            if !k.is_empty() {
                keys.push(k);
            }
        }
        if let Some(sid) = stream_id_param {
            if let Some(stream) = self.snapshot.node(sid) {
                if let Some(k) = app_identity(stream.binary.as_deref(), stream.app_name.as_deref())
                {
                    keys.push(k);
                }
            }
        }
        keys.sort();
        keys.dedup();
        let mut state_changed = false;
        for key in &keys {
            if self.state.app_overrides.remove(key).is_some() {
                state_changed = true;
            }
            if self.state.app_last_channel.remove(key).is_some() {
                state_changed = true;
            }
        }
        if state_changed {
            self.persist_state();
        }
        if rules_removed > 0 {
            self.maybe_autosave_scene();
        }
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({
            "stream_ids": moved,
            "rules_removed": rules_removed,
        }))
    }

    async fn rpc_app_override(&mut self, params: Value) -> Result<Value, RpcError> {
        let channel = req_str(&params, "channel")?;
        if channel != "default" && !self.active_scene.channels.iter().any(|c| c.id == channel) {
            return Err(RpcError::app(format!("channel {channel:?} not found")));
        }
        let stream_id_param = opt_u32(&params, "stream_id")?;
        let match_param = opt_str(&params, "match").or_else(|| opt_str(&params, "app"));
        if stream_id_param.is_none() && match_param.is_none() {
            return Err(RpcError::invalid_params("missing `stream_id` or `match`"));
        }
        self.refresh_snapshot().await;
        let mut target_streams: Vec<BackendNode> = Vec::new();
        if let Some(sid) = stream_id_param {
            if let Some(n) = self
                .snapshot
                .nodes
                .iter()
                .find(|n| n.id == sid && n.is_output_stream())
            {
                target_streams.push(n.clone());
            }
        } else if let Some(m) = &match_param {
            target_streams = self
                .snapshot
                .nodes
                .iter()
                .filter(|n| n.is_output_stream())
                .filter(|n| stream_matches(n, m))
                .cloned()
                .collect();
        }
        let mut moved = Vec::new();
        if channel == "default" {
            let fallback_id = self
                .hardware_fallback_sink_name()
                .and_then(|name| self.snapshot.node_by_name(&name).map(|n| n.id));
            for stream in &target_streams {
                if self.stream_channel_id(stream.id).is_some() {
                    if let Some(hw_id) = fallback_id {
                        let _ = self.backend.move_stream(stream.id, hw_id).await;
                    }
                }
                if let Err(e) = self.backend.clear_stream_target(stream.id).await {
                    return Err(RpcError::app(format!(
                        "clear stream target {}: {e}",
                        stream.id
                    )));
                }
                self.pending_moves.remove(&stream.id);
                self.stream_tracks.remove(&stream.id);
                moved.push(stream.id);
            }
        } else {
            let mut target_id = self.snapshot.channel_node(&channel).map(|n| n.id);
            if target_id.is_none() {
                self.reconcile().await;
                target_id = self
                    .wait_for_channel_node(&channel, Duration::from_millis(800))
                    .await;
            }
            let target_id = target_id
                .filter(|_| self.channel_usable(&channel))
                .ok_or_else(|| {
                    RpcError::app(format!(
                        "channel node {channel:?} is not available/routed to hardware yet"
                    ))
                })?;
            for stream in &target_streams {
                if let Err(e) = self.backend.move_stream(stream.id, target_id).await {
                    return Err(RpcError::app(format!("move stream {}: {e}", stream.id)));
                }
                self.pending_moves
                    .insert(stream.id, (target_id, Instant::now()));
                self.stream_tracks.insert(
                    stream.id,
                    StreamTrack {
                        applied_target: Some(target_id),
                        dismissed: false,
                    },
                );
                moved.push(stream.id);
            }
        }
        let mut keys: Vec<String> = Vec::new();
        for stream in &target_streams {
            if let Some(k) = app_identity(stream.binary.as_deref(), stream.app_name.as_deref()) {
                keys.push(k);
            }
        }
        if target_streams.is_empty() {
            if let Some(m) = &match_param {
                let k = m.trim().to_ascii_lowercase();
                if !k.is_empty() {
                    keys.push(k);
                }
            }
        }
        keys.sort();
        keys.dedup();
        if keys.is_empty() {
            return Err(RpcError::app("no matching stream found"));
        }
        let mut state_changed = false;
        for key in &keys {
            if self.state.app_overrides.get(key).map(|v| v.as_str()) != Some(channel.as_str()) {
                self.state
                    .app_overrides
                    .insert(key.clone(), channel.clone());
                state_changed = true;
            }
            if channel != "default"
                && self.config.general.remember_last_channel
                && self.state.app_last_channel.get(key).map(|v| v.as_str())
                    != Some(channel.as_str())
            {
                self.state
                    .app_last_channel
                    .insert(key.clone(), channel.clone());
                state_changed = true;
            }
        }
        if state_changed {
            self.persist_state();
        }
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({
            "stream_ids": moved,
            "channel": channel,
            "overrides": keys,
        }))
    }

    async fn rpc_app_clear_override(&mut self, params: Value) -> Result<Value, RpcError> {
        let stream_id_param = opt_u32(&params, "stream_id")?;
        let match_param = opt_str(&params, "match").or_else(|| opt_str(&params, "app"));
        if stream_id_param.is_none() && match_param.is_none() {
            return Err(RpcError::invalid_params("missing `stream_id` or `match`"));
        }
        self.refresh_snapshot().await;
        let mut keys: Vec<String> = Vec::new();
        let mut stream_ids: Vec<u32> = Vec::new();
        if let Some(sid) = stream_id_param {
            if let Some(n) = self.snapshot.node(sid) {
                if let Some(k) = app_identity(n.binary.as_deref(), n.app_name.as_deref()) {
                    keys.push(k);
                }
                stream_ids.push(sid);
            }
        }
        if let Some(m) = &match_param {
            let k = m.trim().to_ascii_lowercase();
            if !k.is_empty() {
                keys.push(k);
            }
            for n in self.snapshot.nodes.iter().filter(|n| n.is_output_stream()) {
                if stream_matches(n, m) {
                    if let Some(k) = app_identity(n.binary.as_deref(), n.app_name.as_deref()) {
                        keys.push(k);
                    }
                    stream_ids.push(n.id);
                }
            }
        }
        keys.sort();
        keys.dedup();
        stream_ids.sort();
        stream_ids.dedup();
        let mut removed = 0;
        for key in &keys {
            if self.state.app_overrides.remove(key).is_some() {
                removed += 1;
            }
        }
        for sid in &stream_ids {
            self.stream_tracks.remove(sid);
            self.pending_moves.remove(sid);
        }
        if removed > 0 {
            self.persist_state();
        }
        self.reconcile().await;
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({
            "removed": removed,
            "keys": keys,
            "stream_ids": stream_ids,
        }))
    }

    async fn rpc_app_set_volume(&mut self, params: Value) -> Result<Value, RpcError> {
        let stream_id = req_u32(&params, "stream_id")?;
        let volume = opt_volume(&params, "volume")?
            .ok_or_else(|| RpcError::invalid_params("missing `volume`"))?;
        let ratio = clamp_volume(volume);
        self.refresh_snapshot().await;
        if self.snapshot.node(stream_id).is_none() {
            return Err(RpcError::app(format!("stream {stream_id} not found")));
        }
        if let Err(e) = self.backend.set_volume(stream_id, ratio).await {
            return Err(RpcError::app(format!("set stream volume: {e}")));
        }
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "stream_id": stream_id, "volume": ratio }))
    }

    async fn rpc_app_set_mute(&mut self, params: Value) -> Result<Value, RpcError> {
        let stream_id = req_u32(&params, "stream_id")?;
        self.refresh_snapshot().await;
        let current = self
            .snapshot
            .node(stream_id)
            .map(|n| n.mute)
            .ok_or_else(|| RpcError::app(format!("stream {stream_id} not found")))?;
        let mute = match opt_bool(&params, "mute") {
            Some(m) => m,
            None => match opt_str(&params, "mode") {
                Some(mode) => parse_on_off(&mode, current).map_err(RpcError::invalid_params)?,
                None => return Err(RpcError::invalid_params("missing `mute`")),
            },
        };
        if let Err(e) = self.backend.set_mute(stream_id, mute).await {
            return Err(RpcError::app(format!("set stream mute: {e}")));
        }
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "stream_id": stream_id, "mute": mute }))
    }

    async fn rpc_default_set(&mut self, params: Value) -> Result<Value, RpcError> {
        let kind_str = opt_str(&params, "kind").unwrap_or_else(|| "sink".to_string());
        let kind = match kind_str.as_str() {
            "sink" => DefaultKind::Sink,
            "source" => DefaultKind::Source,
            other => {
                return Err(RpcError::invalid_params(format!(
                    "`kind` must be \"sink\" or \"source\", got {other:?}"
                )))
            }
        };
        self.refresh_snapshot().await;
        let node = if let Some(id) = opt_u32(&params, "id")? {
            self.snapshot.node(id).cloned()
        } else if let Some(name) = opt_str(&params, "name") {
            self.snapshot.node_by_name(&name).cloned()
        } else {
            None
        };
        let node = node.ok_or_else(|| RpcError::app("target device not found"))?;
        let valid = match kind {
            DefaultKind::Sink => node.is_sink(),
            DefaultKind::Source => node.is_source(),
        };
        if !valid {
            return Err(RpcError::app(format!(
                "{} is not a {}",
                node.node_name,
                kind.as_str()
            )));
        }
        if node.is_failed() {
            return Err(RpcError::app(format!(
                "{} is in PipeWire error state",
                node.node_name
            )));
        }
        if kind == DefaultKind::Sink && node.is_channel() {
            let id = node.channel_id().unwrap_or("").to_string();
            if !self.channel_usable(&id) {
                return Err(RpcError::app(format!(
                    "channel {id:?} is not routed to hardware yet"
                )));
            }
        }
        if let Err(e) = self.backend.set_default(kind, &node.node_name).await {
            return Err(RpcError::app(format!("set default: {e}")));
        }
        match kind {
            DefaultKind::Sink => {
                self.snapshot.default_configured_sink = Some(node.node_name.clone());
                if !node.is_channel() {
                    self.state.last_hardware_sink = Some(node.node_name.clone());
                    self.persist_state();
                }
            }
            DefaultKind::Source => {
                self.snapshot.default_configured_source = Some(node.node_name.clone());
            }
        }
        self.refresh_snapshot().await;
        self.publish_if_changed().await;
        Ok(json!({ "kind": kind.as_str(), "name": node.node_name }))
    }

    fn rpc_scene_list(&self) -> Value {
        let scenes: Vec<Value> = self
            .scenes
            .values()
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": display_scene_name(s),
                    "active": s.id == self.active_scene.id,
                    "channels": s.channels.len(),
                    "mics": s.mics.len(),
                    "apps": s.apps.len(),
                    "default_sink_mode": s.default_sink_mode.unwrap_or(self.config.general.default_sink_mode).as_str(),
                })
            })
            .collect();
        json!({ "scenes": scenes, "active_scene": self.active_scene.id })
    }

    async fn apply_scene(&mut self, scene: Scene) {
        self.active_scene = scene;
        self.state.active_scene = Some(self.active_scene.id.clone());
        self.state.channels = self
            .active_scene
            .channels
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    SavedChannelState {
                        volume: c.volume,
                        mute: c.mute,
                        target: c.target.clone(),
                    },
                )
            })
            .collect();
        self.stream_tracks.clear();
        self.pending_moves.clear();
        self.pending_links.clear();
        self.pending_default = None;
        self.initialized_channels.clear();
        self.recent_channels.clear();
        self.persist_state();
        // *Boxed to break the async recursion: reconcile -> check_profile_triggers ->
        //  apply_scene -> reconcile (guarded at runtime by `applying_profile`).*
        Box::pin(self.reconcile()).await;
        self.refresh_snapshot().await;
        self.apply_scene_params().await;
        self.publish_if_changed().await;
    }

    async fn rpc_scene_load(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        if !is_valid_slug(&id) {
            return Err(RpcError::invalid_params(format!("invalid scene id {id:?}")));
        }
        let path = scene_path(&self.paths.scenes_dir, &id);
        let scene = load_scene_file(&path).map_err(|e| RpcError::app(format!("{e:#}")))?;
        self.scenes.insert(id.clone(), scene.clone());
        self.apply_scene(scene).await;
        Ok(json!({ "loaded": id, "status": self.status_json() }))
    }

    async fn rpc_scene_save(&mut self, params: Value) -> Result<Value, RpcError> {
        let id_opt = opt_str(&params, "id");
        let name_opt = opt_str(&params, "name");
        let prev_id = self.active_scene.id.clone();
        let new_id = match id_opt {
            Some(id) => {
                if !is_valid_slug(&id) {
                    return Err(RpcError::invalid_params(format!("invalid scene id {id:?}")));
                }
                if id != prev_id {
                    self.active_scene.id = id.clone();
                    self.active_scene.name = name_opt.clone().unwrap_or_else(|| id.clone());
                } else if let Some(n) = name_opt {
                    self.active_scene.name = n;
                }
                id
            }
            None => {
                if let Some(n) = name_opt {
                    self.active_scene.name = n;
                }
                prev_id.clone()
            }
        };
        if let Some(prev) = self.scenes.get(&prev_id).cloned() {
            if prev_id != new_id && prev_id == self.active_scene.id {
                let _ = prev;
            }
        }
        validate_scene(&self.active_scene).map_err(RpcError::app)?;
        let path = scene_path(&self.paths.scenes_dir, &new_id);
        save_scene_file(&path, &self.active_scene).map_err(|e| RpcError::app(format!("{e:#}")))?;
        self.scenes
            .insert(new_id.clone(), self.active_scene.clone());
        self.state.active_scene = Some(new_id.clone());
        self.persist_state();
        self.publish_if_changed().await;
        Ok(json!({
            "id": new_id,
            "path": path.display().to_string(),
            "scene": self.active_scene,
        }))
    }

    async fn rpc_scene_delete(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        if !is_valid_slug(&id) {
            return Err(RpcError::invalid_params(format!("invalid scene id {id:?}")));
        }
        if id == self.active_scene.id {
            return Err(RpcError::app(
                "cannot delete the active scene; load another scene first",
            ));
        }
        if !self.scenes.contains_key(&id) {
            return Err(RpcError::app(format!("scene {id:?} not found")));
        }
        let path = scene_path(&self.paths.scenes_dir, &id);
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| RpcError::app(format!("remove {}: {e}", path.display())))?;
        }
        self.scenes.remove(&id);
        self.publish_if_changed().await;
        Ok(json!({ "deleted": id }))
    }

    async fn rpc_scene_duplicate(&mut self, params: Value) -> Result<Value, RpcError> {
        let id = req_str(&params, "id")?;
        let new_id = req_str(&params, "new_id")?;
        if !is_valid_slug(&new_id) {
            return Err(RpcError::invalid_params(format!(
                "invalid scene id {new_id:?}"
            )));
        }
        if self.scenes.contains_key(&new_id) {
            return Err(RpcError::app(format!("scene {new_id:?} already exists")));
        }
        let src = self
            .scenes
            .get(&id)
            .cloned()
            .ok_or_else(|| RpcError::app(format!("scene {id:?} not found")))?;
        let mut copy = src;
        copy.id = new_id.clone();
        copy.name = opt_str(&params, "name").unwrap_or_else(|| new_id.clone());
        validate_scene(&copy).map_err(RpcError::app)?;
        let path = scene_path(&self.paths.scenes_dir, &new_id);
        save_scene_file(&path, &copy).map_err(|e| RpcError::app(format!("{e:#}")))?;
        self.scenes.insert(new_id.clone(), copy);
        self.publish_if_changed().await;
        Ok(json!({ "id": new_id, "path": path.display().to_string() }))
    }

    async fn shutdown(&mut self) {
        log::info!("shutting down: rescuing streams, restoring defaults and removing virtual nodes");
        self.refresh_snapshot().await;
        // Rescue streams away from all Soberano virtual channels/mics and clear their
        // `target.object`/`target.node` metadata BEFORE destroying virtual nodes so
        // WirePlumber does not persist dangling `soberano.channel.*` routes across stop/reboot.
        self.rescue_streams_from_channels(None).await;
        // Restore the hardware default sink if a channel is currently the configured default.
        let current = self.current_default_sink();
        let current_is_channel = current
            .as_deref()
            .map(|name| {
                self.snapshot
                    .node_by_name(name)
                    .map(|n| n.is_channel())
                    .unwrap_or_else(|| name.starts_with(CHANNEL_NODE_PREFIX))
            })
            .unwrap_or(false);
        if current_is_channel {
            let restore = self
                .state
                .last_hardware_sink
                .clone()
                .filter(|name| {
                    self.snapshot
                        .node_by_name(name)
                        .map(|n| n.is_sink() && !n.is_channel())
                        .unwrap_or(false)
                })
                .or_else(|| self.first_physical_sink_name());
            if let Some(name) = restore {
                let _ = self.backend.set_default(DefaultKind::Sink, &name).await;
            }
        }
        // If the default source is one of our virtual mics, restore a physical source first.
        let current_source = self
            .snapshot
            .default_effective_source
            .clone()
            .or_else(|| self.snapshot.default_configured_source.clone());
        let source_is_mic = current_source
            .as_deref()
            .and_then(|name| self.snapshot.node_by_name(name))
            .map(|n| n.is_mic())
            .unwrap_or(false);
        if source_is_mic {
            let restore = self
                .snapshot
                .nodes
                .iter()
                .filter(|n| n.is_source() && !n.is_mic() && !n.is_virtual)
                .max_by_key(|n| n.priority)
                .map(|n| n.node_name.clone());
            if let Some(name) = restore {
                let _ = self.backend.set_default(DefaultKind::Source, &name).await;
            }
        }
        // Destroy every virtual channel node we own (links die with the node).
        let names: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_channel())
            .map(|n| n.node_name.clone())
            .collect();
        for name in names {
            let _ = self.backend.destroy_channel(&name).await;
        }
        // Destroy every virtual mic node we own.
        let mic_names: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .filter(|n| n.is_mic())
            .map(|n| n.node_name.clone())
            .collect();
        for name in mic_names {
            let _ = self.backend.destroy_mic(&name).await;
        }
        self.persist_state();
        let _ = self.backend.shutdown().await;
    }
}

/// Human display name for a channel (falls back to id).
fn display_channel_name(ch: &ChannelConfig) -> String {
    if ch.name.trim().is_empty() {
        ch.id.clone()
    } else {
        ch.name.clone()
    }
}

/// Human display name for a scene (falls back to id).
fn display_scene_name(scene: &Scene) -> String {
    if scene.name.trim().is_empty() {
        scene.id.clone()
    } else {
        scene.name.clone()
    }
}

/// Human display name for a virtual mic (falls back to id).
fn display_mic_name(mic: &MicConfig) -> String {
    if mic.name.trim().is_empty() {
        mic.id.clone()
    } else {
        mic.name.clone()
    }
}

fn stream_matches(n: &BackendNode, m: &str) -> bool {
    let m_lower = m.to_lowercase();
    n.binary
        .as_deref()
        .map(|b| b.eq_ignore_ascii_case(m) || glob_match(m, b))
        .unwrap_or(false)
        || n.app_name
            .as_deref()
            .map(|a| a.eq_ignore_ascii_case(m) || glob_match(m, a))
            .unwrap_or(false)
        || n.node_name.to_lowercase().contains(&m_lower)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Human-readable list of what changed between two coordinator fingerprints.
fn compute_changes(prev: Option<&Value>, next: &Value) -> Vec<String> {
    let Some(prev) = prev else {
        return vec!["all".to_string()];
    };
    let mut out: Vec<String> = Vec::new();
    let ps = prev.get("status");
    let ns = next.get("status");
    let field =
        |v: Option<&Value>, key: &str| v.and_then(|s| s.get(key)).cloned().unwrap_or(Value::Null);
    if field(ps, "active_scene") != field(ns, "active_scene")
        || field(ps, "scene_name") != field(ns, "scene_name")
    {
        out.push("scene".to_string());
    }
    if field(ps, "default_sink") != field(ns, "default_sink")
        || field(ps, "default_sink_mode") != field(ns, "default_sink_mode")
    {
        out.push("default_sink".to_string());
    }
    if field(ps, "default_source") != field(ns, "default_source") {
        out.push("default_source".to_string());
    }
    if field(ps, "channels") != field(ns, "channels") {
        out.push("channels".to_string());
    }
    if field(ps, "mics") != field(ns, "mics") {
        out.push("mics".to_string());
    }
    if field(ps, "apps") != field(ns, "apps") {
        out.push("apps".to_string());
    }
    if field(ps, "overrides") != field(ns, "overrides") {
        out.push("overrides".to_string());
    }
    if field(ps, "profiles") != field(ns, "profiles") {
        out.push("profiles".to_string());
    }
    if prev.get("devices") != next.get("devices") {
        out.push("devices".to_string());
    }
    if prev.get("streams") != next.get("streams") {
        out.push("streams".to_string());
    }
    if prev.get("scene_dirty") != next.get("scene_dirty") {
        out.push("scene_dirty".to_string());
    }
    if out.is_empty() {
        out.push("status".to_string());
    }
    out
}
