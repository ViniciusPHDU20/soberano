// language: Rust, file: src/backend/fake.rs, target: soberano-audiod-rs
// In-memory AudioBackend used by unit/integration tests without a running PipeWire.

use super::{
    AudioBackend, BackendError, BackendEvent, BackendLink, BackendNode, BackendPort,
    BackendSnapshot, ChannelSpec, DefaultKind, MicSpec,
};
use crate::model::{CHANNEL_NODE_PREFIX, MIC_NODE_PREFIX, NODE_GROUP, NULL_SINK_FACTORY};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;

const PHYSICAL_SINK: &str = "alsa_output.test.analog-stereo";
const PHYSICAL_SOURCE: &str = "alsa_input.test.analog-stereo";

#[derive(Debug, Default)]
struct FakeState {
    next_id: u32,
    nodes: Vec<BackendNode>,
    ports: Vec<BackendPort>,
    links: Vec<BackendLink>,
    default_configured_sink: Option<String>,
    default_effective_sink: Option<String>,
    default_configured_source: Option<String>,
    default_effective_source: Option<String>,
    metadata_targets: HashMap<u32, String>,
    metadata_object_targets: HashMap<u32, String>,
}

pub struct FakeBackend {
    state: Mutex<FakeState>,
    events: Mutex<Option<UnboundedSender<BackendEvent>>>,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeBackend {
    pub fn new() -> Self {
        let mut st = FakeState {
            next_id: 100,
            ..Default::default()
        };
        // One physical stereo sink + one physical stereo source.
        let sink_id = 50;
        st.nodes.push(BackendNode {
            id: sink_id,
            serial: 1000,
            node_name: PHYSICAL_SINK.to_string(),
            description: "Test Analog Stereo Output".to_string(),
            media_class: "Audio/Sink".to_string(),
            volume: 0.9,
            mute: false,
            is_virtual: false,
            factory_name: Some("api.alsa.pcm.sink".to_string()),
            state: "suspended".to_string(),
            priority: 1000,
            ..Default::default()
        });
        st.ports.push(BackendPort {
            id: 5001,
            node_id: sink_id,
            name: "playback_FL".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: 5002,
            node_id: sink_id,
            name: "playback_FR".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FR".to_string(),
        });
        st.ports.push(BackendPort {
            id: 5003,
            node_id: sink_id,
            name: "monitor_FL".to_string(),
            direction: "out".to_string(),
            is_monitor: true,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: 5004,
            node_id: sink_id,
            name: "monitor_FR".to_string(),
            direction: "out".to_string(),
            is_monitor: true,
            channel: "FR".to_string(),
        });

        let src_id = 51;
        st.nodes.push(BackendNode {
            id: src_id,
            serial: 1001,
            node_name: PHYSICAL_SOURCE.to_string(),
            description: "Test Analog Stereo Input".to_string(),
            media_class: "Audio/Source".to_string(),
            volume: 1.0,
            mute: false,
            is_virtual: false,
            factory_name: Some("api.alsa.pcm.source".to_string()),
            state: "suspended".to_string(),
            priority: 1000,
            ..Default::default()
        });
        st.ports.push(BackendPort {
            id: 5101,
            node_id: src_id,
            name: "capture_FL".to_string(),
            direction: "out".to_string(),
            is_monitor: false,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: 5102,
            node_id: src_id,
            name: "capture_FR".to_string(),
            direction: "out".to_string(),
            is_monitor: false,
            channel: "FR".to_string(),
        });

        st.default_configured_sink = Some(PHYSICAL_SINK.to_string());
        st.default_effective_sink = Some(PHYSICAL_SINK.to_string());
        st.default_configured_source = Some(PHYSICAL_SOURCE.to_string());
        st.default_effective_source = Some(PHYSICAL_SOURCE.to_string());

        Self {
            state: Mutex::new(st),
            events: Mutex::new(None),
        }
    }

    pub fn set_event_sender(&self, tx: UnboundedSender<BackendEvent>) {
        *self.events.lock().unwrap() = Some(tx);
    }

    /// Test hook: simulate a stale configured default sink (unplugged device) while the
    /// effective default points at a live node, as WirePlumber does on real hardware.
    pub fn set_default_sinks(&self, configured: Option<&str>, effective: Option<&str>) {
        let mut st = self.state.lock().unwrap();
        st.default_configured_sink = configured.map(str::to_string);
        st.default_effective_sink = effective.map(str::to_string);
        drop(st);
        self.notify();
    }

    /// Test hook: add a physical stereo sink with its own ports (routing/priority tests).
    pub fn add_physical_sink(&self, node_name: &str, description: &str, priority: i32) {
        let mut st = self.state.lock().unwrap();
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 3000 + id as u64,
            node_name: node_name.to_string(),
            description: description.to_string(),
            media_class: "Audio/Sink".to_string(),
            volume: 1.0,
            mute: false,
            is_virtual: false,
            factory_name: Some("api.alsa.pcm.sink".to_string()),
            state: "suspended".to_string(),
            priority,
            ..Default::default()
        });
        for (name, direction, is_monitor, channel) in [
            ("playback_FL", "in", false, "FL"),
            ("playback_FR", "in", false, "FR"),
            ("monitor_FL", "out", true, "FL"),
            ("monitor_FR", "out", true, "FR"),
        ] {
            let port_id = Self::alloc_port_id(&mut st);
            st.ports.push(BackendPort {
                id: port_id,
                node_id: id,
                name: name.to_string(),
                direction: direction.to_string(),
                is_monitor,
                channel: channel.to_string(),
            });
        }
        drop(st);
        self.notify();
    }

    /// Test hook: add a physical source (stereo by default, or mono with a single `capture_MONO`).
    pub fn add_physical_source(
        &self,
        node_name: &str,
        description: &str,
        priority: i32,
        mono: bool,
    ) {
        let mut st = self.state.lock().unwrap();
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 3500 + id as u64,
            node_name: node_name.to_string(),
            description: description.to_string(),
            media_class: "Audio/Source".to_string(),
            volume: 1.0,
            mute: false,
            is_virtual: false,
            factory_name: Some("api.alsa.pcm.source".to_string()),
            state: "suspended".to_string(),
            priority,
            ..Default::default()
        });
        let channels: &[(&str, &str)] = if mono {
            &[("capture_MONO", "MONO")]
        } else {
            &[("capture_FL", "FL"), ("capture_FR", "FR")]
        };
        for (name, channel) in channels {
            let port_id = Self::alloc_port_id(&mut st);
            st.ports.push(BackendPort {
                id: port_id,
                node_id: id,
                name: name.to_string(),
                direction: "out".to_string(),
                is_monitor: false,
                channel: channel.to_string(),
            });
        }
        drop(st);
        self.notify();
    }

    /// Test hook: remove any node by node.name (hotplug/unplug simulation).
    pub fn remove_node(&self, node_name: &str) {
        let mut st = self.state.lock().unwrap();
        let ids: Vec<u32> = st
            .nodes
            .iter()
            .filter(|n| n.node_name == node_name)
            .map(|n| n.id)
            .collect();
        for id in ids {
            Self::remove_channel_node(&mut st, id);
        }
        if st.default_effective_sink.as_deref() == Some(node_name) {
            st.default_effective_sink = None;
        }
        if st.default_effective_source.as_deref() == Some(node_name) {
            st.default_effective_source = None;
        }
        drop(st);
        self.notify();
    }

    /// Test hook: change a node's state (e.g. `suspended`/`running`) without removing it,
    /// simulating a device suspend/resume.
    pub fn set_node_state(&self, node_name: &str, state: &str) {
        let mut st = self.state.lock().unwrap();
        for n in st.nodes.iter_mut().filter(|n| n.node_name == node_name) {
            n.state = state.to_string();
        }
        drop(st);
        self.notify();
    }

    /// Test hook: simulate default source changes (configured vs effective, like WirePlumber).
    pub fn set_default_sources(&self, configured: Option<&str>, effective: Option<&str>) {
        let mut st = self.state.lock().unwrap();
        st.default_configured_source = configured.map(str::to_string);
        st.default_effective_source = effective.map(str::to_string);
        drop(st);
        self.notify();
    }

    pub fn notify(&self) {
        if let Some(tx) = self.events.lock().unwrap().as_ref() {
            let _ = tx.send(BackendEvent::Changed);
        }
    }

    fn alloc_id(st: &mut FakeState) -> u32 {
        let id = st.next_id;
        st.next_id += 1;
        id
    }

    fn alloc_port_id(st: &mut FakeState) -> u32 {
        let id = st.next_id + 10_000;
        st.next_id += 1;
        id
    }

    /// Simulate an application opening an output stream, auto-linked to the effective default sink.
    pub fn push_output_stream(&self, app_name: &str, binary: Option<&str>) -> u32 {
        let mut st = self.state.lock().unwrap();
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 2000 + id as u64,
            node_name: app_name.to_lowercase().replace(' ', "_"),
            description: app_name.to_string(),
            media_class: "Stream/Output/Audio".to_string(),
            app_name: Some(app_name.to_string()),
            binary: binary.map(|b| b.to_string()),
            media_name: Some(app_name.to_string()),
            client_id: Some(90),
            volume: 1.0,
            mute: false,
            is_virtual: false,
            factory_name: Some("client-node".to_string()),
            state: "running".to_string(),
            priority: 0,
        });
        let out_fl = Self::alloc_port_id(&mut st);
        let out_fr = Self::alloc_port_id(&mut st);
        st.ports.push(BackendPort {
            id: out_fl,
            node_id: id,
            name: "output_FL".to_string(),
            direction: "out".to_string(),
            is_monitor: false,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: out_fr,
            node_id: id,
            name: "output_FR".to_string(),
            direction: "out".to_string(),
            is_monitor: false,
            channel: "FR".to_string(),
        });
        // Auto-link to effective default sink, mirroring WirePlumber's policy.
        let default_sink = st
            .default_effective_sink
            .clone()
            .or_else(|| st.default_configured_sink.clone());
        if let Some(sink_name) = default_sink {
            if let Some(sink) = st.nodes.iter().find(|n| n.node_name == sink_name).cloned() {
                let targets: Vec<BackendPort> = st
                    .ports
                    .iter()
                    .filter(|p| p.node_id == sink.id && p.direction == "in" && !p.is_monitor)
                    .cloned()
                    .collect();
                for (i, out_port) in [out_fl, out_fr].iter().enumerate() {
                    let matching = targets
                        .iter()
                        .find(|tp| tp.channel == if i == 0 { "FL" } else { "FR" })
                        .or_else(|| targets.get(i))
                        .cloned();
                    if let Some(tp) = matching {
                        let link_id = Self::alloc_id(&mut st);
                        st.links.push(BackendLink {
                            id: link_id,
                            output_node: id,
                            output_port: *out_port,
                            input_node: tp.node_id,
                            input_port: tp.id,
                            state: "active".to_string(),
                        });
                    }
                }
            }
        }
        drop(st);
        self.notify();
        id
    }

    pub fn push_input_stream(&self, app_name: &str, binary: Option<&str>) -> u32 {
        let mut st = self.state.lock().unwrap();
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 3000 + id as u64,
            node_name: app_name.to_lowercase().replace(' ', "_"),
            description: app_name.to_string(),
            media_class: "Stream/Input/Audio".to_string(),
            app_name: Some(app_name.to_string()),
            binary: binary.map(|b| b.to_string()),
            media_name: Some(app_name.to_string()),
            client_id: Some(91),
            volume: 1.0,
            mute: false,
            is_virtual: false,
            factory_name: Some("client-node".to_string()),
            state: "running".to_string(),
            priority: 0,
        });
        let in_fl = Self::alloc_port_id(&mut st);
        let in_fr = Self::alloc_port_id(&mut st);
        st.ports.push(BackendPort {
            id: in_fl,
            node_id: id,
            name: "input_FL".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: in_fr,
            node_id: id,
            name: "input_FR".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FR".to_string(),
        });
        // Auto-link from the effective default source (WirePlumber capture policy).
        let default_source = st
            .default_effective_source
            .clone()
            .or_else(|| st.default_configured_source.clone());
        if let Some(src_name) = default_source {
            if let Some(src) = st
                .nodes
                .iter()
                .find(|n| n.node_name == src_name && n.is_source() && !n.is_mic())
                .cloned()
            {
                let outs: Vec<BackendPort> = st
                    .ports
                    .iter()
                    .filter(|p| p.node_id == src.id && p.direction == "out")
                    .cloned()
                    .collect();
                for (i, op) in outs.iter().enumerate() {
                    let target = if outs.len() == 1 {
                        Some(if i == 0 { in_fl } else { in_fr })
                    } else {
                        let chan = if i == 0 { "FL" } else { "FR" };
                        st.ports
                            .iter()
                            .find(|p| p.node_id == id && p.direction == "in" && p.channel == chan)
                            .map(|p| p.id)
                    };
                    if let Some(ip) = target {
                        let link_id = Self::alloc_id(&mut st);
                        st.links.push(BackendLink {
                            id: link_id,
                            output_node: src.id,
                            output_port: op.id,
                            input_node: id,
                            input_port: ip,
                            state: "active".to_string(),
                        });
                        if outs.len() == 1 {
                            // Mono source fans out to both stereo inputs.
                            let other = if ip == in_fl { in_fr } else { in_fl };
                            let link_id2 = Self::alloc_id(&mut st);
                            st.links.push(BackendLink {
                                id: link_id2,
                                output_node: src.id,
                                output_port: op.id,
                                input_node: id,
                                input_port: other,
                                state: "active".to_string(),
                            });
                            break;
                        }
                    }
                }
            }
        }
        drop(st);
        self.notify();
        id
    }

    pub fn remove_stream(&self, stream_id: u32) {
        let mut st = self.state.lock().unwrap();
        st.nodes.retain(|n| n.id != stream_id);
        st.ports.retain(|p| p.node_id != stream_id);
        st.links
            .retain(|l| l.output_node != stream_id && l.input_node != stream_id);
        st.metadata_targets.remove(&stream_id);
        st.metadata_object_targets.remove(&stream_id);
        drop(st);
        self.notify();
    }

    /// Simulate a user moving a stream manually (e.g. pavucontrol): relink + set target metadata.
    pub fn simulate_user_move(&self, stream_id: u32, target_node_id: u32) {
        let mut st = self.state.lock().unwrap();
        let _ = Self::relink_stream(&mut st, stream_id, target_node_id);
        let serial = st
            .nodes
            .iter()
            .find(|n| n.id == target_node_id)
            .map(|n| n.serial);
        st.metadata_targets
            .insert(stream_id, target_node_id.to_string());
        if let Some(serial) = serial {
            st.metadata_object_targets
                .insert(stream_id, serial.to_string());
        }
        drop(st);
        self.notify();
    }

    /// Simulate WirePlumber restoring a persisted `target` from `stream-properties`:
    /// the stream is linked to the target and only `target.object` (object.serial) is set.
    pub fn simulate_restored_target_object(&self, stream_id: u32, target_node_id: u32) {
        let mut st = self.state.lock().unwrap();
        let Some(serial) = st
            .nodes
            .iter()
            .find(|n| n.id == target_node_id)
            .map(|n| n.serial)
        else {
            return;
        };
        let _ = Self::relink_stream(&mut st, stream_id, target_node_id);
        st.metadata_targets.remove(&stream_id);
        st.metadata_object_targets
            .insert(stream_id, serial.to_string());
        drop(st);
        self.notify();
    }

    fn relink_stream(st: &mut FakeState, stream_id: u32, target_node_id: u32) -> bool {
        let Some(stream) = st.nodes.iter().find(|n| n.id == stream_id).cloned() else {
            return false;
        };
        if !st.nodes.iter().any(|n| n.id == target_node_id) {
            return false;
        }
        st.links.retain(|l| l.output_node != stream_id);
        let out_ports: Vec<BackendPort> = st
            .ports
            .iter()
            .filter(|p| p.node_id == stream_id && p.direction == "out")
            .cloned()
            .collect();
        let in_ports: Vec<BackendPort> = st
            .ports
            .iter()
            .filter(|p| p.node_id == target_node_id && p.direction == "in" && !p.is_monitor)
            .cloned()
            .collect();
        let mut made = false;
        for (i, op) in out_ports.iter().enumerate() {
            let matching = in_ports
                .iter()
                .find(|p| p.channel == op.channel)
                .or_else(|| in_ports.get(i))
                .cloned();
            if let Some(ip) = matching {
                let link_id = 7000 + st.next_id;
                st.next_id += 1;
                st.links.push(BackendLink {
                    id: link_id,
                    output_node: stream.id,
                    output_port: op.id,
                    input_node: target_node_id,
                    input_port: ip.id,
                    state: "active".to_string(),
                });
                made = true;
            }
        }
        made
    }

    fn remove_channel_node(st: &mut FakeState, node_id: u32) {
        st.nodes.retain(|n| n.id != node_id);
        let port_ids: Vec<u32> = st
            .ports
            .iter()
            .filter(|p| p.node_id == node_id)
            .map(|p| p.id)
            .collect();
        st.ports.retain(|p| p.node_id != node_id);
        st.links.retain(|l| {
            l.output_node != node_id
                && l.input_node != node_id
                && !port_ids.contains(&l.output_port)
                && !port_ids.contains(&l.input_port)
        });
    }
}

#[async_trait]
impl AudioBackend for FakeBackend {
    async fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        let st = self.state.lock().unwrap();
        let mut nodes = st.nodes.clone();
        nodes.sort_by_key(|n| n.id);
        let mut ports = st.ports.clone();
        ports.sort_by_key(|p| p.id);
        let mut links = st.links.clone();
        links.sort_by_key(|l| l.id);
        Ok(BackendSnapshot {
            nodes,
            ports,
            links,
            default_configured_sink: st.default_configured_sink.clone(),
            default_effective_sink: st.default_effective_sink.clone(),
            default_configured_source: st.default_configured_source.clone(),
            default_effective_source: st.default_effective_source.clone(),
            metadata_targets: st.metadata_targets.clone(),
            metadata_object_targets: st.metadata_object_targets.clone(),
            pw_version: Some("fake".to_string()),
        })
    }

    async fn create_channel(&self, spec: ChannelSpec) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let node_name = spec.node_name();
        if st
            .nodes
            .iter()
            .any(|n| n.node_name == node_name && n.is_channel())
        {
            return Ok(());
        }
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 4000 + id as u64,
            node_name: node_name.clone(),
            description: spec.name.clone(),
            media_class: "Audio/Sink".to_string(),
            volume: spec.volume,
            mute: spec.mute,
            is_virtual: true,
            factory_name: Some(NULL_SINK_FACTORY.to_string()),
            state: "suspended".to_string(),
            priority: 5,
            ..Default::default()
        });
        let playback_fl = Self::alloc_port_id(&mut st);
        let playback_fr = Self::alloc_port_id(&mut st);
        let monitor_fl = Self::alloc_port_id(&mut st);
        let monitor_fr = Self::alloc_port_id(&mut st);
        st.ports.push(BackendPort {
            id: playback_fl,
            node_id: id,
            name: "playback_FL".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: playback_fr,
            node_id: id,
            name: "playback_FR".to_string(),
            direction: "in".to_string(),
            is_monitor: false,
            channel: "FR".to_string(),
        });
        st.ports.push(BackendPort {
            id: monitor_fl,
            node_id: id,
            name: "monitor_FL".to_string(),
            direction: "out".to_string(),
            is_monitor: true,
            channel: "FL".to_string(),
        });
        st.ports.push(BackendPort {
            id: monitor_fr,
            node_id: id,
            name: "monitor_FR".to_string(),
            direction: "out".to_string(),
            is_monitor: true,
            channel: "FR".to_string(),
        });
        let _ = (NODE_GROUP, CHANNEL_NODE_PREFIX);
        drop(st);
        self.notify();
        Ok(())
    }

    async fn destroy_channel(&self, node_name: &str) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let ids: Vec<u32> = st
            .nodes
            .iter()
            .filter(|n| n.is_channel() && n.node_name == node_name)
            .map(|n| n.id)
            .collect();
        for id in ids {
            Self::remove_channel_node(&mut st, id);
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn create_mic(&self, spec: MicSpec) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let node_name = spec.node_name();
        if st
            .nodes
            .iter()
            .any(|n| n.node_name == node_name && n.is_mic())
        {
            return Ok(());
        }
        let id = Self::alloc_id(&mut st);
        st.nodes.push(BackendNode {
            id,
            serial: 4500 + id as u64,
            node_name: node_name.clone(),
            description: spec.name.clone(),
            media_class: "Audio/Source/Virtual".to_string(),
            volume: spec.volume,
            mute: spec.mute,
            is_virtual: true,
            factory_name: Some(NULL_SINK_FACTORY.to_string()),
            state: "suspended".to_string(),
            priority: 5,
            ..Default::default()
        });
        for (name, direction, is_monitor, channel) in [
            ("input_FL", "in", false, "FL"),
            ("input_FR", "in", false, "FR"),
            ("capture_FL", "out", true, "FL"),
            ("capture_FR", "out", true, "FR"),
        ] {
            let port_id = Self::alloc_port_id(&mut st);
            st.ports.push(BackendPort {
                id: port_id,
                node_id: id,
                name: name.to_string(),
                direction: direction.to_string(),
                is_monitor,
                channel: channel.to_string(),
            });
        }
        let _ = (NODE_GROUP, MIC_NODE_PREFIX);
        drop(st);
        self.notify();
        Ok(())
    }

    async fn destroy_mic(&self, node_name: &str) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let ids: Vec<u32> = st
            .nodes
            .iter()
            .filter(|n| n.is_mic() && n.node_name == node_name)
            .map(|n| n.id)
            .collect();
        for id in ids {
            Self::remove_channel_node(&mut st, id);
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn set_volume(&self, node_id: u32, ratio: f32) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let node = st
            .nodes
            .iter_mut()
            .find(|n| n.id == node_id)
            .ok_or_else(|| BackendError::new(format!("node {node_id} not found")))?;
        node.volume = ratio;
        Ok(())
    }

    async fn set_mute(&self, node_id: u32, mute: bool) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let node = st
            .nodes
            .iter_mut()
            .find(|n| n.id == node_id)
            .ok_or_else(|| BackendError::new(format!("node {node_id} not found")))?;
        node.mute = mute;
        Ok(())
    }

    async fn set_default(&self, kind: DefaultKind, node_name: &str) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        match kind {
            DefaultKind::Sink => {
                st.default_configured_sink = Some(node_name.to_string());
                st.default_effective_sink = Some(node_name.to_string());
            }
            DefaultKind::Source => {
                st.default_configured_source = Some(node_name.to_string());
                st.default_effective_source = Some(node_name.to_string());
            }
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn move_stream(&self, stream_id: u32, target_node_id: u32) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        if !Self::relink_stream(&mut st, stream_id, target_node_id) {
            return Err(BackendError::new(format!(
                "cannot move stream {stream_id} to node {target_node_id}"
            )));
        }
        let serial = st
            .nodes
            .iter()
            .find(|n| n.id == target_node_id)
            .map(|n| n.serial);
        st.metadata_targets
            .insert(stream_id, target_node_id.to_string());
        if let Some(serial) = serial {
            st.metadata_object_targets
                .insert(stream_id, serial.to_string());
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn clear_stream_target(&self, stream_id: u32) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        if !st.nodes.iter().any(|n| n.id == stream_id) {
            return Err(BackendError::new(format!("stream {stream_id} not found")));
        }
        st.metadata_targets.remove(&stream_id);
        st.metadata_object_targets.remove(&stream_id);
        let fallback = st
            .default_effective_sink
            .clone()
            .or_else(|| st.default_configured_sink.clone())
            .and_then(|name| st.nodes.iter().find(|n| n.node_name == name).map(|n| n.id));
        if let Some(sink_id) = fallback {
            let _ = Self::relink_stream(&mut st, stream_id, sink_id);
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn create_link(&self, output_port: u32, input_port: u32) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let out = st
            .ports
            .iter()
            .find(|p| p.id == output_port)
            .cloned()
            .ok_or_else(|| BackendError::new(format!("output port {output_port} not found")))?;
        let inp = st
            .ports
            .iter()
            .find(|p| p.id == input_port)
            .cloned()
            .ok_or_else(|| BackendError::new(format!("input port {input_port} not found")))?;
        if st
            .links
            .iter()
            .any(|l| l.output_port == output_port && l.input_port == input_port)
        {
            return Ok(());
        }
        let link_id = 8000 + Self::alloc_id(&mut st);
        st.links.push(BackendLink {
            id: link_id,
            output_node: out.node_id,
            output_port,
            input_node: inp.node_id,
            input_port,
            state: "active".to_string(),
        });
        drop(st);
        self.notify();
        Ok(())
    }

    async fn destroy_link(&self, link_id: u32) -> Result<(), BackendError> {
        let mut st = self.state.lock().unwrap();
        let before = st.links.len();
        st.links.retain(|l| l.id != link_id);
        if st.links.len() == before {
            return Err(BackendError::new(format!("link {link_id} not found")));
        }
        drop(st);
        self.notify();
        Ok(())
    }

    async fn shutdown(&self) -> Result<(), BackendError> {
        Ok(())
    }
}
