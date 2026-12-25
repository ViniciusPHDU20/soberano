// language: Rust, file: src/backend/mod.rs, target: soberano-audiod-rs
// AudioBackend boundary: the coordinator only sees plain snapshots and commands, so the
// same logic runs against real PipeWire or the in-memory FakeBackend used by tests.

pub mod fake;
pub mod pipewire;

use crate::model::{CHANNEL_NODE_PREFIX, MIC_NODE_PREFIX, NULL_SINK_FACTORY};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultKind {
    Sink,
    Source,
}

impl DefaultKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sink => "sink",
            Self::Source => "source",
        }
    }
    pub fn metadata_key(self) -> &'static str {
        match self {
            Self::Sink => "default.configured.audio.sink",
            Self::Source => "default.configured.audio.source",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendNode {
    pub id: u32,
    pub serial: u64,
    pub node_name: String,
    pub description: String,
    pub media_class: String,
    pub app_name: Option<String>,
    pub binary: Option<String>,
    pub media_name: Option<String>,
    pub client_id: Option<u32>,
    /// Volume ratio (0.0..=1.5+), already cube-rooted from the SPA `channelVolumes` float.
    pub volume: f32,
    pub mute: bool,
    pub is_virtual: bool,
    pub factory_name: Option<String>,
    pub state: String,
    pub priority: i32,
}

impl BackendNode {
    pub fn is_sink(&self) -> bool {
        self.media_class == "Audio/Sink"
    }
    pub fn is_source(&self) -> bool {
        self.media_class == "Audio/Source" || self.media_class == "Audio/Source/Virtual"
    }
    /// PipeWire reports a node that failed to start as `"error: <message>"`.
    pub fn is_failed(&self) -> bool {
        self.state.starts_with("error")
    }
    pub fn is_output_stream(&self) -> bool {
        self.media_class == "Stream/Output/Audio"
    }
    pub fn is_input_stream(&self) -> bool {
        self.media_class == "Stream/Input/Audio"
    }
    pub fn is_channel(&self) -> bool {
        self.node_name.starts_with(CHANNEL_NODE_PREFIX)
            && self.media_class == "Audio/Sink"
            && self.factory_name.as_deref() == Some(NULL_SINK_FACTORY)
    }
    pub fn channel_id(&self) -> Option<&str> {
        if self.is_channel() {
            self.node_name.strip_prefix(CHANNEL_NODE_PREFIX)
        } else {
            None
        }
    }
    /// Virtual microphone source created by this daemon (`Audio/Source/Virtual`).
    pub fn is_mic(&self) -> bool {
        self.node_name.starts_with(MIC_NODE_PREFIX)
            && self.media_class == "Audio/Source/Virtual"
            && self.factory_name.as_deref() == Some(NULL_SINK_FACTORY)
    }
    pub fn mic_id(&self) -> Option<&str> {
        if self.is_mic() {
            self.node_name.strip_prefix(MIC_NODE_PREFIX)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendPort {
    pub id: u32,
    pub node_id: u32,
    pub name: String,
    /// "in" or "out".
    pub direction: String,
    pub is_monitor: bool,
    pub channel: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendLink {
    pub id: u32,
    pub output_node: u32,
    pub output_port: u32,
    pub input_node: u32,
    pub input_port: u32,
    pub state: String,
}

#[derive(Debug, Clone, Default)]
pub struct BackendSnapshot {
    pub nodes: Vec<BackendNode>,
    pub ports: Vec<BackendPort>,
    pub links: Vec<BackendLink>,
    pub default_configured_sink: Option<String>,
    pub default_effective_sink: Option<String>,
    pub default_configured_source: Option<String>,
    pub default_effective_source: Option<String>,
    /// `default` metadata `target.node` per subject (stream node id) as raw string values.
    pub metadata_targets: HashMap<u32, String>,
    /// `default` metadata `target.object` per subject as raw `object.serial` strings.
    /// WirePlumber restores persisted stream targets with this key, and it takes precedence
    /// over `target.node` in its linking policy.
    pub metadata_object_targets: HashMap<u32, String>,
    pub pw_version: Option<String>,
}

impl BackendSnapshot {
    pub fn node(&self, id: u32) -> Option<&BackendNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_by_name(&self, name: &str) -> Option<&BackendNode> {
        self.nodes.iter().find(|n| n.node_name == name)
    }
    pub fn channel_node(&self, channel_id: &str) -> Option<&BackendNode> {
        let name = format!("{CHANNEL_NODE_PREFIX}{channel_id}");
        self.nodes
            .iter()
            .find(|n| n.is_channel() && n.node_name == name)
    }
    pub fn mic_node(&self, mic_id: &str) -> Option<&BackendNode> {
        let name = format!("{MIC_NODE_PREFIX}{mic_id}");
        self.nodes
            .iter()
            .find(|n| n.is_mic() && n.node_name == name)
    }
    pub fn ports_of(&self, node_id: u32) -> impl Iterator<Item = &BackendPort> {
        self.ports.iter().filter(move |p| p.node_id == node_id)
    }
    /// Effective `default` metadata target for a stream, preferring `target.object`
    /// (`object.serial`) over `target.node` (node id), matching WirePlumber's precedence.
    pub fn metadata_target_node(&self, stream_id: u32) -> Option<u32> {
        if let Some(raw) = self.metadata_object_targets.get(&stream_id) {
            let serial = raw.parse::<u64>().ok()?;
            return self.nodes.iter().find(|n| n.serial == serial).map(|n| n.id);
        }
        self.metadata_targets
            .get(&stream_id)
            .and_then(|v| v.parse::<u32>().ok())
    }
}

#[derive(Debug, Clone)]
pub struct ChannelSpec {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    pub sample_rate: u32,
}

impl ChannelSpec {
    pub fn node_name(&self) -> String {
        format!("{CHANNEL_NODE_PREFIX}{}", self.id)
    }
}

#[derive(Debug, Clone)]
pub struct MicSpec {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    pub sample_rate: u32,
}

impl MicSpec {
    pub fn node_name(&self) -> String {
        format!("{MIC_NODE_PREFIX}{}", self.id)
    }
}

#[derive(Debug, Clone)]
pub enum BackendEvent {
    /// Something changed in the graph/metadata/params; coordinator should refresh.
    Changed,
    /// Non-fatal backend warning (e.g. PipeWire core error).
    Warning(String),
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct BackendError(pub String);

impl BackendError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

#[async_trait]
pub trait AudioBackend: Send + Sync {
    async fn snapshot(&self) -> Result<BackendSnapshot, BackendError>;
    async fn create_channel(&self, spec: ChannelSpec) -> Result<(), BackendError>;
    async fn destroy_channel(&self, node_name: &str) -> Result<(), BackendError>;
    async fn create_mic(&self, spec: MicSpec) -> Result<(), BackendError>;
    async fn destroy_mic(&self, node_name: &str) -> Result<(), BackendError>;
    async fn set_volume(&self, node_id: u32, ratio: f32) -> Result<(), BackendError>;
    async fn set_mute(&self, node_id: u32, mute: bool) -> Result<(), BackendError>;
    async fn set_default(&self, kind: DefaultKind, node_name: &str) -> Result<(), BackendError>;
    async fn move_stream(&self, stream_id: u32, target_node_id: u32) -> Result<(), BackendError>;
    /// Remove the `target.node` metadata entry so WirePlumber routes the stream by policy.
    async fn clear_stream_target(&self, stream_id: u32) -> Result<(), BackendError>;
    async fn create_link(&self, output_port: u32, input_port: u32) -> Result<(), BackendError>;
    async fn destroy_link(&self, link_id: u32) -> Result<(), BackendError>;
    async fn shutdown(&self) -> Result<(), BackendError>;
}

/// WirePlumber stores defaults in the `default` metadata as JSON `{"name":"..."}`.
pub fn parse_default_name(value: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    v.get("name")
        .and_then(|n| n.as_str())
        .map(|s| s.to_string())
}

/// Encode a default sink/source name the way WirePlumber expects it.
pub fn encode_default_name(name: &str) -> String {
    serde_json::json!({ "name": name }).to_string()
}
