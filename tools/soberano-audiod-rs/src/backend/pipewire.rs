// language: Rust, file: src/backend/pipewire.rs, target: soberano-audiod-rs
// Native PipeWire backend: dedicated thread owning MainLoopRc/ContextRc/CoreRc/RegistryRc.
// Validated against PipeWire 1.6.12 + WirePlumber 0.5.21 (see docs/spike-notes.md).
//
// *NodeInfo/PortInfo events are partial updates: only read props when the change mask
//  includes PROPS, otherwise a state-only event wipes node.name/media.class.*
// *Created adapter/link proxies MUST stay alive in managed_* lists: dropping the proxy
//  destroys the remote object (object.linger=false is the fail-safe on client death).*
// *All RefCell borrows are scoped before dropping proxies or calling back into PipeWire.*

use super::{
    encode_default_name, parse_default_name, AudioBackend, BackendError, BackendEvent, BackendLink,
    BackendNode, BackendPort, BackendSnapshot, ChannelSpec, DefaultKind, MicSpec,
};
use crate::model::{CHANNEL_NODE_PREFIX, NODE_GROUP, NULL_SINK_FACTORY};
use async_trait::async_trait;
use pipewire as pw;
use pw::core::CoreRc;
use pw::link::Link;
use pw::metadata::Metadata;
use pw::node::{Node, NodeChangeMask};
use pw::port::{Port, PortChangeMask};
use pw::proxy::ProxyT;
use pw::registry::RegistryRc;
use pw::spa::param::ParamType;
use pw::spa::pod::deserialize::PodDeserializer;
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{Pod, Property, Value, ValueArray};
use pw::spa::sys::{SPA_PARAM_Props, SPA_PROP_channelVolumes, SPA_PROP_mute};
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc as std_mpsc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc as tokio_mpsc, oneshot};

type Reply<T> = oneshot::Sender<Result<T, String>>;

enum PwCmd {
    Snapshot(Reply<BackendSnapshot>),
    CreateChannel {
        spec: ChannelSpec,
        reply: Reply<()>,
    },
    DestroyChannel {
        node_name: String,
        reply: Reply<()>,
    },
    CreateMic {
        spec: MicSpec,
        reply: Reply<()>,
    },
    DestroyMic {
        node_name: String,
        reply: Reply<()>,
    },
    SetVolume {
        node_id: u32,
        ratio: f32,
        reply: Reply<()>,
    },
    SetMute {
        node_id: u32,
        mute: bool,
        reply: Reply<()>,
    },
    SetDefault {
        kind: DefaultKind,
        name: String,
        reply: Reply<()>,
    },
    MoveStream {
        stream_id: u32,
        target_id: u32,
        reply: Reply<()>,
    },
    ClearStreamTarget {
        stream_id: u32,
        reply: Reply<()>,
    },
    CreateLink {
        output_port: u32,
        input_port: u32,
        reply: Reply<()>,
    },
    DestroyLink {
        link_id: u32,
        reply: Reply<()>,
    },
    Shutdown,
    ForceQuit,
}

struct ManagedNode {
    _proxy: Node,
    _listener: pw::node::NodeListener,
    _proxy_listener: pw::proxy::ProxyListener,
    name: String,
}

struct ManagedLink {
    proxy: Link,
    _listener: pw::link::LinkListener,
    _proxy_listener: pw::proxy::ProxyListener,
    output_port: u32,
    input_port: u32,
    global_id: Rc<Cell<Option<u32>>>,
}

struct PwState {
    mainloop: pw::main_loop::MainLoopRc,
    core: CoreRc,
    registry: RegistryRc,
    metadata: Option<Metadata>,
    _metadata_listener: Option<pw::metadata::MetadataListener>,
    _core_listener: Option<pw::core::Listener>,
    nodes: HashMap<u32, (Node, pw::node::NodeListener, BackendNode)>,
    ports: HashMap<u32, (Port, pw::port::PortListener, BackendPort)>,
    links: HashMap<u32, (Link, pw::link::LinkListener, BackendLink)>,
    /// subject -> key -> value, mirror of the `default` metadata.
    meta: HashMap<u32, HashMap<String, String>>,
    managed_nodes: Vec<ManagedNode>,
    managed_links: Vec<ManagedLink>,
    /// node.name -> (cubic volume, mute) applied when the adapter's inner node appears.
    pending_initial_props: HashMap<String, (f32, bool)>,
    /// Sync sequence awaited during graceful shutdown so queued metadata/default updates
    /// flush to PipeWire before `mainloop.quit()`.
    shutdown_sync_seq: Option<pw::spa::utils::result::AsyncSeq>,
    version: String,
    events: tokio_mpsc::UnboundedSender<BackendEvent>,
}

impl PwState {
    fn emit_changed(&self) {
        let _ = self.events.send(BackendEvent::Changed);
    }
}

fn dict_to_map(d: &pw::spa::utils::dict::DictRef) -> HashMap<String, String> {
    d.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn node_state_str(state: &pw::node::NodeState<'_>) -> String {
    match state {
        pw::node::NodeState::Error(e) => format!("error: {e}"),
        pw::node::NodeState::Creating => "creating".to_string(),
        pw::node::NodeState::Suspended => "suspended".to_string(),
        pw::node::NodeState::Idle => "idle".to_string(),
        pw::node::NodeState::Running => "running".to_string(),
    }
}

fn props_pod(volume: Option<f32>, mute: Option<bool>) -> Option<Vec<u8>> {
    let mut props: Vec<Property> = Vec::new();
    if let Some(v) = volume {
        props.push(Property::new(
            SPA_PROP_channelVolumes,
            Value::ValueArray(ValueArray::Float(vec![v, v])),
        ));
    }
    if let Some(m) = mute {
        props.push(Property::new(SPA_PROP_mute, Value::Bool(m)));
    }
    let obj = pw::spa::pod::Object {
        type_: pw::spa::utils::SpaTypes::ObjectParamProps.as_raw(),
        id: ParamType::Props.as_raw(),
        properties: props,
    };
    let val = Value::Object(obj);
    let Ok((cursor, _)) = PodSerializer::serialize(Cursor::new(Vec::new()), &val) else {
        return None;
    };
    Some(cursor.into_inner())
}

fn set_props(node: &Node, volume: Option<f32>, mute: Option<bool>) {
    let Some(bytes) = props_pod(volume, mute) else {
        return;
    };
    if let Some(pod) = Pod::from_bytes(&bytes) {
        node.set_param(ParamType::Props, 0, pod);
    }
}

fn parse_props(pod: &Pod) -> Option<(Option<f32>, Option<bool>)> {
    let Ok((_, value)) = PodDeserializer::deserialize_any_from(pod.as_bytes()) else {
        return None;
    };
    let Value::Object(obj) = value else {
        return None;
    };
    if obj.id != SPA_PARAM_Props {
        return None;
    }
    let mut vol = None;
    let mut mute = None;
    for p in &obj.properties {
        if p.key == SPA_PROP_channelVolumes {
            if let Value::ValueArray(ValueArray::Float(v)) = &p.value {
                let max = v.iter().copied().fold(0.0f32, f32::max);
                vol = Some(max.cbrt());
            }
        } else if p.key == SPA_PROP_mute {
            if let Value::Bool(b) = &p.value {
                mute = Some(*b);
            }
        }
    }
    Some((vol, mute))
}

fn build_snapshot(st: &PwState) -> BackendSnapshot {
    let mut nodes: Vec<BackendNode> = st.nodes.values().map(|(_, _, n)| n.clone()).collect();
    nodes.sort_by_key(|n| n.id);
    let mut ports: Vec<BackendPort> = st.ports.values().map(|(_, _, p)| p.clone()).collect();
    ports.sort_by_key(|p| p.id);
    let mut links: Vec<BackendLink> = st.links.values().map(|(_, _, l)| l.clone()).collect();
    links.sort_by_key(|l| l.id);

    let defaults = st.meta.get(&0);
    let get_default = |key: &str| -> Option<String> {
        defaults
            .and_then(|m| m.get(key))
            .and_then(|v| parse_default_name(v))
    };
    let mut metadata_targets = HashMap::new();
    let mut metadata_object_targets = HashMap::new();
    for (subject, props) in &st.meta {
        if *subject != 0 {
            if let Some(v) = props.get("target.node") {
                metadata_targets.insert(*subject, v.clone());
            }
            if let Some(v) = props.get("target.object") {
                metadata_object_targets.insert(*subject, v.clone());
            }
        }
    }
    BackendSnapshot {
        nodes,
        ports,
        links,
        default_configured_sink: get_default("default.configured.audio.sink"),
        default_effective_sink: get_default("default.audio.sink"),
        default_configured_source: get_default("default.configured.audio.source"),
        default_effective_source: get_default("default.audio.source"),
        metadata_targets,
        metadata_object_targets,
        pw_version: if st.version.is_empty() {
            None
        } else {
            Some(st.version.clone())
        },
    }
}

/// Virtual microphone source: `Audio/Source/Virtual` + `monitor.passthrough=true` gives the
/// node `input_FL/FR` (fed by links from the physical source) and `capture_FL/FR` outputs
/// that recording apps consume. Validated in the isolated PipeWire spike (1.6.12).
///
/// *`node.always-process` MUST stay false: in PipeWire it sets `want_driver=true`
///  (impl-node.c), so the adapter is started before its links negotiate a format and the
///  inner audioconvert fails Start with `-EINVAL` (`can't send command 2` / `start node
///  error -22`). The node only needs to run when a link exists; the graph drives it then.*
fn create_mic_props(spec: &MicSpec) -> pw::properties::PropertiesBox {
    pw::properties::properties! {
        "factory.name" => NULL_SINK_FACTORY,
        "media.class" => "Audio/Source/Virtual",
        "node.name" => spec.node_name(),
        "node.description" => format!("Soberano — {}", spec.name),
        "node.virtual" => "true",
        "node.always-process" => "false",
        "node.driver" => "false",
        "node.group" => NODE_GROUP,
        // *Use `audio.rate` (preferred rate) rather than `node.force-rate` so USB headsets
        //  that negotiate 44.1 kHz or renegotiate on wake do not fail adapter Start with
        //  `-22 (EINVAL)`.*
        "audio.rate" => spec.sample_rate.to_string(),
        "audio.channels" => "2",
        "audio.position" => "FL,FR",
        "monitor.passthrough" => "true",
        // *Makes the capture (monitor) outputs follow the node's channelVolumes/mute;
        //  without it the virtual mic always passes full-level audio.*
        "monitor.channel-volumes" => "true",
        "object.linger" => "false",
        "priority.session" => "5",
    }
}

fn create_adapter_props(spec: &ChannelSpec) -> pw::properties::PropertiesBox {
    pw::properties::properties! {
        "factory.name" => NULL_SINK_FACTORY,
        "media.class" => "Audio/Sink",
        "node.name" => spec.node_name(),
        "node.description" => format!("Soberano — {}", spec.name),
        "node.virtual" => "true",
        // See create_mic_props: always-process=true forces want_driver and makes the adapter
        // start before format negotiation, failing with -22 and leaving the sink dead.
        "node.always-process" => "false",
        "node.driver" => "false",
        "node.group" => NODE_GROUP,
        // *Use `audio.rate` (preferred rate) rather than `node.force-rate` so USB headsets
        //  that negotiate 44.1 kHz or renegotiate on wake do not fail adapter Start with
        //  `-22 (EINVAL)`.*
        "audio.rate" => spec.sample_rate.to_string(),
        "audio.channels" => "2",
        "audio.position" => "FL,FR",
        "monitor.channel-volumes" => "true",
        "object.linger" => "false",
        "priority.session" => "5",
    }
}

/// Drop a managed adapter proxy (channel or mic) and any managed links attached to its ports.
/// Dropping the proxy destroys the remote node (object.linger=false); PipeWire also tears
/// down the node's links server-side, so we only need to forget our local proxies.
fn destroy_managed_node(
    st_rc: &Rc<RefCell<PwState>>,
    node_name: &str,
    mic: bool,
) -> Result<(), String> {
    let node_id = {
        let st = st_rc.borrow();
        st.nodes
            .values()
            .find(|(_, _, n)| {
                if mic {
                    n.is_mic() && n.node_name == node_name
                } else {
                    n.is_channel() && n.node_name == node_name
                }
            })
            .map(|(_, _, n)| n.id)
    };
    let mut st = st_rc.borrow_mut();
    st.pending_initial_props.remove(node_name);
    let idx = st.managed_nodes.iter().position(|m| m.name == node_name);
    if let Some(nid) = node_id {
        let port_ids: Vec<u32> = st
            .ports
            .values()
            .filter(|(_, _, p)| p.node_id == nid)
            .map(|(_, _, p)| p.id)
            .collect();
        st.managed_links
            .retain(|l| !port_ids.contains(&l.output_port) && !port_ids.contains(&l.input_port));
    }
    if let Some(i) = idx {
        st.managed_nodes.remove(i);
        st.emit_changed();
    } else if let Some(nid) = node_id {
        // Orphaned virtual node not owned by this process's managed_nodes list: ask PipeWire
        // to destroy the global directly so stale virtual sinks cannot linger.
        let _ = st.registry.destroy_global(nid);
        st.emit_changed();
    }
    Ok(())
}

fn handle_cmd(st_rc: &Rc<RefCell<PwState>>, cmd: PwCmd) {
    match cmd {
        PwCmd::Snapshot(reply) => {
            let snap = build_snapshot(&st_rc.borrow());
            let _ = reply.send(Ok(snap));
        }
        PwCmd::CreateChannel { spec, reply } => {
            let node_name = spec.node_name();
            let res = (|| -> Result<(), String> {
                {
                    let st = st_rc.borrow();
                    if st.managed_nodes.iter().any(|m| m.name == node_name)
                        || st
                            .nodes
                            .values()
                            .any(|(_, _, n)| n.is_channel() && n.node_name == node_name)
                    {
                        return Ok(());
                    }
                }
                let core = st_rc.borrow().core.clone();
                let props = create_adapter_props(&spec);
                let proxy = core
                    .create_object::<Node>("adapter", &props)
                    .map_err(|e| format!("create adapter node: {e}"))?;
                // Try the initial Props right after creation, and also queue them for the
                // moment the adapter's inner node global shows up (the server drops a
                // set_param sent before that inner node exists).
                let cubic = spec.volume.clamp(0.0, 1.5).powi(3);
                set_props(&proxy, Some(cubic), Some(spec.mute));
                let listener = proxy.add_listener_local().info(|_| {}).register();
                let proxy_listener = proxy
                    .upcast_ref()
                    .add_listener_local()
                    .bound(|_id| {})
                    .register();
                {
                    let mut st = st_rc.borrow_mut();
                    st.pending_initial_props
                        .insert(node_name.clone(), (cubic, spec.mute));
                    st.managed_nodes.push(ManagedNode {
                        _proxy: proxy,
                        _listener: listener,
                        _proxy_listener: proxy_listener,
                        name: node_name.clone(),
                    });
                    st.emit_changed();
                }
                Ok(())
            })();
            let _ = reply.send(res);
        }
        PwCmd::DestroyChannel { node_name, reply } => {
            let res = destroy_managed_node(st_rc, &node_name, false);
            let _ = reply.send(res);
        }
        PwCmd::CreateMic { spec, reply } => {
            let node_name = spec.node_name();
            let res = (|| -> Result<(), String> {
                {
                    let st = st_rc.borrow();
                    if st.managed_nodes.iter().any(|m| m.name == node_name)
                        || st
                            .nodes
                            .values()
                            .any(|(_, _, n)| n.is_mic() && n.node_name == node_name)
                    {
                        return Ok(());
                    }
                }
                let core = st_rc.borrow().core.clone();
                let props = create_mic_props(&spec);
                let proxy = core
                    .create_object::<Node>("adapter", &props)
                    .map_err(|e| format!("create mic adapter node: {e}"))?;
                let cubic = spec.volume.clamp(0.0, 1.5).powi(3);
                set_props(&proxy, Some(cubic), Some(spec.mute));
                let listener = proxy.add_listener_local().info(|_| {}).register();
                let proxy_listener = proxy
                    .upcast_ref()
                    .add_listener_local()
                    .bound(|_id| {})
                    .register();
                {
                    let mut st = st_rc.borrow_mut();
                    st.pending_initial_props
                        .insert(node_name.clone(), (cubic, spec.mute));
                    st.managed_nodes.push(ManagedNode {
                        _proxy: proxy,
                        _listener: listener,
                        _proxy_listener: proxy_listener,
                        name: node_name.clone(),
                    });
                    st.emit_changed();
                }
                Ok(())
            })();
            let _ = reply.send(res);
        }
        PwCmd::DestroyMic { node_name, reply } => {
            let res = destroy_managed_node(st_rc, &node_name, true);
            let _ = reply.send(res);
        }
        PwCmd::SetVolume {
            node_id,
            ratio,
            reply,
        } => {
            let cubic = ratio.clamp(0.0, 1.5).powi(3);
            let res = {
                let st = st_rc.borrow();
                match st.nodes.get(&node_id) {
                    Some((node, _, _)) => {
                        set_props(node, Some(cubic), None);
                        Ok(())
                    }
                    None => Err(format!("node {node_id} not found")),
                }
            };
            if res.is_ok() {
                let mut st = st_rc.borrow_mut();
                if let Some((_, _, snap)) = st.nodes.get_mut(&node_id) {
                    snap.volume = ratio;
                }
                st.emit_changed();
            }
            let _ = reply.send(res);
        }
        PwCmd::SetMute {
            node_id,
            mute,
            reply,
        } => {
            let res = {
                let st = st_rc.borrow();
                match st.nodes.get(&node_id) {
                    Some((node, _, _)) => {
                        set_props(node, None, Some(mute));
                        Ok(())
                    }
                    None => Err(format!("node {node_id} not found")),
                }
            };
            if res.is_ok() {
                let mut st = st_rc.borrow_mut();
                if let Some((_, _, snap)) = st.nodes.get_mut(&node_id) {
                    snap.mute = mute;
                }
                st.emit_changed();
            }
            let _ = reply.send(res);
        }
        PwCmd::SetDefault { kind, name, reply } => {
            let res = {
                let mut st = st_rc.borrow_mut();
                let encoded = encode_default_name(&name);
                match st.metadata.as_ref() {
                    Some(meta) => {
                        meta.set_property(
                            0,
                            kind.metadata_key(),
                            Some("Spa:String:JSON"),
                            Some(&encoded),
                        );
                        st.meta
                            .entry(0)
                            .or_default()
                            .insert(kind.metadata_key().to_string(), encoded);
                        st.emit_changed();
                        Ok(())
                    }
                    None => Err("PipeWire metadata `default` is not bound".to_string()),
                }
            };
            let _ = reply.send(res);
        }
        PwCmd::MoveStream {
            stream_id,
            target_id,
            reply,
        } => {
            let res = {
                let mut st = st_rc.borrow_mut();
                let serial = st.nodes.get(&target_id).map(|(_, _, node)| node.serial);
                let Some(serial) = serial else {
                    let _ = reply.send(Err(format!("node {target_id} not found")));
                    return;
                };
                let id_value = target_id.to_string();
                let serial_value = serial.to_string();
                match st.metadata.as_ref() {
                    Some(meta) => {
                        // *WirePlumber's linking policy reads target.object (object.serial)
                        //  before target.node. Set both so an older restored target.object
                        //  cannot keep the stream pinned to the previous (possibly dead) node,
                        //  and clear_stream_target removes both.*
                        meta.set_property(
                            stream_id,
                            "target.object",
                            Some("Spa:Id"),
                            Some(&serial_value),
                        );
                        meta.set_property(
                            stream_id,
                            "target.node",
                            Some("Spa:Id"),
                            Some(&id_value),
                        );
                        let props = st.meta.entry(stream_id).or_default();
                        props.insert("target.object".to_string(), serial_value);
                        props.insert("target.node".to_string(), id_value);
                        st.emit_changed();
                        Ok(())
                    }
                    None => Err("PipeWire metadata `default` is not bound".to_string()),
                }
            };
            let _ = reply.send(res);
        }
        PwCmd::ClearStreamTarget { stream_id, reply } => {
            let res = {
                let mut st = st_rc.borrow_mut();
                match st.metadata.as_ref() {
                    Some(meta) => {
                        // WirePlumber saves the stream target on either key; clear both so
                        // the persisted `stream-properties` entry stops pointing at a dead
                        // virtual channel and target.object cannot keep overriding target.node.
                        meta.set_property(stream_id, "target.object", None, None);
                        meta.set_property(stream_id, "target.node", None, None);
                        if let Some(props) = st.meta.get_mut(&stream_id) {
                            props.remove("target.object");
                            props.remove("target.node");
                        }
                        st.emit_changed();
                        Ok(())
                    }
                    None => Err("PipeWire metadata `default` is not bound".to_string()),
                }
            };
            let _ = reply.send(res);
        }
        PwCmd::CreateLink {
            output_port,
            input_port,
            reply,
        } => {
            let res = (|| -> Result<(), String> {
                let (core, out, inp) =
                    {
                        let st = st_rc.borrow();
                        if st.links.values().any(|(_, _, l)| {
                            l.output_port == output_port && l.input_port == input_port
                        }) {
                            return Ok(());
                        }
                        (
                            st.core.clone(),
                            st.ports.get(&output_port).map(|(_, _, p)| p.clone()),
                            st.ports.get(&input_port).map(|(_, _, p)| p.clone()),
                        )
                    };
                let (Some(out), Some(inp)) = (out, inp) else {
                    return Err(format!(
                        "cannot link ports {output_port} -> {input_port}: port not found"
                    ));
                };
                let props = pw::properties::properties! {
                    "link.output.node" => out.node_id.to_string(),
                    "link.output.port" => out.id.to_string(),
                    "link.input.node" => inp.node_id.to_string(),
                    "link.input.port" => inp.id.to_string(),
                    "object.linger" => "false",
                };
                let proxy = core
                    .create_object::<Link>("link-factory", &props)
                    .map_err(|e| format!("create link: {e}"))?;
                let global_id: Rc<Cell<Option<u32>>> = Rc::new(Cell::new(None));
                let gid_bound = global_id.clone();
                let proxy_listener = proxy
                    .upcast_ref()
                    .add_listener_local()
                    .bound(move |id| gid_bound.set(Some(id)))
                    .register();
                let listener = proxy.add_listener_local().info(|_| {}).register();
                {
                    let mut st = st_rc.borrow_mut();
                    st.managed_links.push(ManagedLink {
                        proxy,
                        _listener: listener,
                        _proxy_listener: proxy_listener,
                        output_port,
                        input_port,
                        global_id,
                    });
                    st.emit_changed();
                }
                Ok(())
            })();
            let _ = reply.send(res);
        }
        PwCmd::DestroyLink { link_id, reply } => {
            let res = (|| -> Result<(), String> {
                let mut st = st_rc.borrow_mut();
                let idx = st.managed_links.iter().position(|l| {
                    l.global_id.get() == Some(link_id) || l.proxy.upcast_ref().id() == link_id
                });
                if let Some(i) = idx {
                    st.managed_links.remove(i);
                    st.emit_changed();
                    return Ok(());
                }
                let res = st.registry.destroy_global(link_id);
                let err = format!("destroy link {link_id}: {res:?}");
                if res.into_result().is_ok() {
                    st.emit_changed();
                    Ok(())
                } else {
                    Err(err)
                }
            })();
            let _ = reply.send(res);
        }
        PwCmd::Shutdown => {
            // Flush queued metadata/default/destroy messages with a PipeWire core.sync()
            // round-trip before quitting the mainloop. `PipeWireBackend::shutdown()`
            // follows up with `PwCmd::ForceQuit` after 400 ms if PipeWire is unresponsive.
            let mut st = st_rc.borrow_mut();
            match st.core.sync(0) {
                Ok(seq) => {
                    st.shutdown_sync_seq = Some(seq);
                }
                Err(_) => {
                    st.mainloop.quit();
                }
            }
        }
        PwCmd::ForceQuit => {
            st_rc.borrow().mainloop.quit();
        }
    }
}

fn pw_thread(
    cmd_rx: pw::channel::Receiver<PwCmd>,
    event_tx: tokio_mpsc::UnboundedSender<BackendEvent>,
    ready_tx: std_mpsc::SyncSender<Result<String, String>>,
) {
    pw::init();
    let mainloop = match pw::main_loop::MainLoopRc::new(None) {
        Ok(m) => m,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("main loop: {e}")));
            return;
        }
    };
    let context = match pw::context::ContextRc::new(&mainloop, None) {
        Ok(c) => c,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("context: {e}")));
            return;
        }
    };
    let core = match context.connect_rc(None) {
        Ok(c) => c,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("connect: {e}")));
            return;
        }
    };
    let registry = match core.get_registry_rc() {
        Ok(r) => r,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("registry: {e}")));
            return;
        }
    };

    let state = Rc::new(RefCell::new(PwState {
        mainloop: mainloop.clone(),
        core: core.clone(),
        registry: registry.clone(),
        metadata: None,
        _metadata_listener: None,
        _core_listener: None,
        nodes: HashMap::new(),
        ports: HashMap::new(),
        links: HashMap::new(),
        meta: HashMap::new(),
        managed_nodes: Vec::new(),
        managed_links: Vec::new(),
        pending_initial_props: HashMap::new(),
        shutdown_sync_seq: None,
        version: String::new(),
        events: event_tx.clone(),
    }));

    // Registry: bind every Node/Port/Link, plus the `default` Metadata object.
    let st = state.clone();
    let st_remove = state.clone();
    let reg_listener = registry
        .add_listener_local()
        .global(move |global| match global.type_ {
            ObjectType::Node => {
                let Ok(node) = st.borrow().registry.bind::<Node, _>(global) else {
                    return;
                };
                let id = global.id;
                let st_info = st.clone();
                let st_param = st.clone();
                let listener = node
                    .add_listener_local()
                    .info(move |info| {
                        let mask = info.change_mask();
                        let mut changed = false;
                        {
                            let mut s = st_info.borrow_mut();
                            if let Some(entry) = s.nodes.get_mut(&id) {
                                if mask.contains(NodeChangeMask::PROPS) {
                                    let props = info.props().map(dict_to_map).unwrap_or_default();
                                    let get = |k: &str| props.get(k).cloned();
                                    let old = &entry.2;
                                    let new = BackendNode {
                                        id,
                                        serial: get("object.serial")
                                            .and_then(|v| v.parse().ok())
                                            .unwrap_or(old.serial),
                                        node_name: get("node.name").unwrap_or_default(),
                                        description: get("node.description").unwrap_or_default(),
                                        media_class: get("media.class").unwrap_or_default(),
                                        app_name: get("application.name"),
                                        binary: get("application.process.binary"),
                                        media_name: get("media.name"),
                                        client_id: get("client.id").and_then(|v| v.parse().ok()),
                                        volume: old.volume,
                                        mute: old.mute,
                                        is_virtual: get("node.virtual")
                                            .map(|v| v == "true")
                                            .unwrap_or(false),
                                        factory_name: get("factory.name"),
                                        state: old.state.clone(),
                                        priority: get("priority.session")
                                            .and_then(|v| v.parse().ok())
                                            .unwrap_or(0),
                                    };
                                    changed = new.node_name != old.node_name
                                        || new.media_class != old.media_class
                                        || new.description != old.description
                                        || new.app_name != old.app_name
                                        || new.binary != old.binary
                                        || new.media_name != old.media_name
                                        || new.factory_name != old.factory_name;
                                    entry.2 = new;
                                }
                                if mask.contains(NodeChangeMask::STATE) {
                                    let new_state = node_state_str(&info.state());
                                    if new_state != entry.2.state {
                                        entry.2.state = new_state;
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if changed {
                            st_info.borrow().emit_changed();
                        }
                    })
                    .param(move |_seq, ptype, _index, _next, pod| {
                        if ptype != ParamType::Props {
                            return;
                        }
                        let Some(pod) = pod else { return };
                        let Some((vol, mute)) = parse_props(pod) else {
                            return;
                        };
                        let mut changed = false;
                        {
                            let mut s = st_param.borrow_mut();
                            if let Some(entry) = s.nodes.get_mut(&id) {
                                if let Some(v) = vol {
                                    if (v - entry.2.volume).abs() > 0.001 {
                                        entry.2.volume = v;
                                        changed = true;
                                    }
                                }
                                if let Some(m) = mute {
                                    if m != entry.2.mute {
                                        entry.2.mute = m;
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if changed {
                            st_param.borrow().emit_changed();
                        }
                    })
                    .register();
                node.subscribe_params(&[ParamType::Props]);
                node.enum_params(1, Some(ParamType::Props), 0, u32::MAX);
                let global_name = global
                    .props
                    .and_then(|p| p.get("node.name"))
                    .map(|s| s.to_string());
                if let Some(name) = global_name {
                    // First attempt right on the global; WirePlumber may still reset a brand-new
                    // node to its default volume, so keep the entry until the first port arrives
                    // and re-apply it there (see ObjectType::Port).
                    let pending = st.borrow().pending_initial_props.get(&name).copied();
                    if let Some((cubic, mute)) = pending {
                        set_props(&node, Some(cubic), Some(mute));
                    }
                }
                st.borrow_mut().nodes.insert(
                    id,
                    (
                        node,
                        listener,
                        BackendNode {
                            id,
                            volume: 1.0,
                            ..Default::default()
                        },
                    ),
                );
            }
            ObjectType::Port => {
                let Ok(port) = st.borrow().registry.bind::<Port, _>(global) else {
                    return;
                };
                let id = global.id;
                let st_info = st.clone();
                let listener = port
                    .add_listener_local()
                    .info(move |info| {
                        if !info.change_mask().contains(PortChangeMask::PROPS) {
                            return;
                        }
                        let props = info.props().map(dict_to_map).unwrap_or_default();
                        let snap = BackendPort {
                            id,
                            node_id: props
                                .get("node.id")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0),
                            name: props.get("port.name").cloned().unwrap_or_default(),
                            direction: props.get("port.direction").cloned().unwrap_or_default(),
                            is_monitor: props
                                .get("port.monitor")
                                .map(|v| v == "true")
                                .unwrap_or(false),
                            channel: props.get("audio.channel").cloned().unwrap_or_default(),
                        };
                        let mut changed = false;
                        {
                            let mut s = st_info.borrow_mut();
                            if let Some(entry) = s.ports.get_mut(&id) {
                                if entry.2.node_id != snap.node_id
                                    || entry.2.name != snap.name
                                    || entry.2.direction != snap.direction
                                    || entry.2.is_monitor != snap.is_monitor
                                    || entry.2.channel != snap.channel
                                {
                                    entry.2 = snap;
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            st_info.borrow().emit_changed();
                        }
                    })
                    .register();
                let node_id: u32 = global
                    .props
                    .and_then(|p| p.get("node.id"))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let mut s = st.borrow_mut();
                s.ports.insert(
                    id,
                    (
                        port,
                        listener,
                        BackendPort {
                            id,
                            ..Default::default()
                        },
                    ),
                );
                if node_id != 0 {
                    let pending = s
                        .nodes
                        .get(&node_id)
                        .map(|(_, _, n)| n.node_name.clone())
                        .and_then(|n| s.pending_initial_props.remove(&n));
                    if let Some((cubic, mute)) = pending {
                        if let Some((proxy, _, _)) = s.nodes.get(&node_id) {
                            set_props(proxy, Some(cubic), Some(mute));
                        }
                    }
                }
            }
            ObjectType::Link => {
                let Ok(link) = st.borrow().registry.bind::<Link, _>(global) else {
                    return;
                };
                let id = global.id;
                let st_info = st.clone();
                let listener = link
                    .add_listener_local()
                    .info(move |info| {
                        let snap = BackendLink {
                            id,
                            output_node: info.output_node_id(),
                            output_port: info.output_port_id(),
                            input_node: info.input_node_id(),
                            input_port: info.input_port_id(),
                            state: format!("{:?}", info.state()).to_lowercase(),
                        };
                        let mut changed = false;
                        {
                            let mut s = st_info.borrow_mut();
                            if let Some(entry) = s.links.get_mut(&id) {
                                if entry.2.output_node != snap.output_node
                                    || entry.2.output_port != snap.output_port
                                    || entry.2.input_node != snap.input_node
                                    || entry.2.input_port != snap.input_port
                                    || entry.2.state != snap.state
                                {
                                    entry.2 = snap;
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            st_info.borrow().emit_changed();
                        }
                    })
                    .register();
                st.borrow_mut().links.insert(
                    id,
                    (
                        link,
                        listener,
                        BackendLink {
                            id,
                            ..Default::default()
                        },
                    ),
                );
            }
            ObjectType::Metadata => {
                let name = global
                    .props
                    .and_then(|p| p.get("metadata.name"))
                    .unwrap_or("");
                if name == "default" {
                    let Ok(meta) = st.borrow().registry.bind::<Metadata, _>(global) else {
                        return;
                    };
                    let st_meta = st.clone();
                    let listener = meta
                        .add_listener_local()
                        .property(move |subject, key, _type_, value| {
                            {
                                let mut s = st_meta.borrow_mut();
                                let entry = s.meta.entry(subject).or_default();
                                match key {
                                    None => entry.clear(),
                                    Some(k) => match value {
                                        None => {
                                            entry.remove(k);
                                        }
                                        Some(v) => {
                                            entry.insert(k.to_string(), v.to_string());
                                        }
                                    },
                                }
                            }
                            st_meta.borrow().emit_changed();
                            0
                        })
                        .register();
                    let mut s = st.borrow_mut();
                    s.metadata = Some(meta);
                    s._metadata_listener = Some(listener);
                }
            }
            _ => {}
        })
        .global_remove(move |id| {
            {
                let mut s = st_remove.borrow_mut();
                s.nodes.remove(&id);
                s.ports.remove(&id);
                s.links.remove(&id);
                s.managed_links.retain(|l| l.global_id.get() != Some(id));
            }
            st_remove.borrow().emit_changed();
        })
        .register();

    // Core listener: version + first sync completes the handshake.
    let pending = match core.sync(0) {
        Ok(p) => p,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("sync: {e}")));
            return;
        }
    };
    let st_info_core = state.clone();
    let st_done_core = state.clone();
    let st_err_core = state.clone();
    let ready_tx_done = ready_tx.clone();
    let core_listener = core
        .add_listener_local()
        .info(move |info| {
            st_info_core.borrow_mut().version = info.version().to_string();
        })
        .done(move |id, seq| {
            if id == pw::core::PW_ID_CORE && seq == pending {
                let version = st_done_core.borrow().version.clone();
                let _ = ready_tx_done.send(Ok(version));
            }
            let quit = {
                let s = st_done_core.borrow();
                id == pw::core::PW_ID_CORE && s.shutdown_sync_seq == Some(seq)
            };
            if quit {
                st_done_core.borrow().mainloop.quit();
            }
        })
        .error(move |id, seq, res, message| {
            let tx = st_err_core.borrow().events.clone();
            let _ = tx.send(BackendEvent::Warning(format!(
                "PipeWire error id={id} seq={seq} res={res}: {message}"
            )));
        })
        .register();
    state.borrow_mut()._core_listener = Some(core_listener);

    let st_cmd = state.clone();
    let attached = cmd_rx.attach(mainloop.loop_(), move |cmd| {
        handle_cmd(&st_cmd, cmd);
    });

    mainloop.run();

    // Shutdown path: PipeWire objects are owned by this client (object.linger=false), so
    // process/thread exit removes every channel node and link automatically. Leaking the
    // Rc graph avoids destroying proxies after the loop has stopped (teardown order in the
    // C library is not reentrant-safe); the daemon is about to exit anyway.
    std::mem::forget(state);
    std::mem::forget(attached);
    std::mem::forget(reg_listener);
}

pub struct PipeWireBackend {
    tx: pw::channel::Sender<PwCmd>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    connected: AtomicBool,
}

impl PipeWireBackend {
    /// Connect to the current PipeWire instance (respects PIPEWIRE_REMOTE/XDG_RUNTIME_DIR).
    pub async fn spawn() -> Result<
        (
            std::sync::Arc<Self>,
            tokio_mpsc::UnboundedReceiver<BackendEvent>,
        ),
        BackendError,
    > {
        let (cmd_tx, cmd_rx) = pw::channel::channel::<PwCmd>();
        let (event_tx, event_rx) = tokio_mpsc::unbounded_channel::<BackendEvent>();
        let (ready_tx, ready_rx) = std_mpsc::sync_channel::<Result<String, String>>(1);
        let thread = std::thread::Builder::new()
            .name("soberano-pipewire".to_string())
            .spawn(move || pw_thread(cmd_rx, event_tx, ready_tx))
            .map_err(|e| BackendError::new(format!("spawn PipeWire thread: {e}")))?;
        let ready =
            tokio::task::spawn_blocking(move || ready_rx.recv_timeout(Duration::from_secs(5)))
                .await
                .map_err(|e| BackendError::new(format!("join handshake: {e}")))?;
        match ready {
            Ok(Ok(version)) => {
                log::info!("connected to PipeWire {version}");
                Ok((
                    std::sync::Arc::new(Self {
                        tx: cmd_tx,
                        thread: Mutex::new(Some(thread)),
                        connected: AtomicBool::new(true),
                    }),
                    event_rx,
                ))
            }
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(BackendError::new(format!("PipeWire: {e}")))
            }
            Err(e) => Err(BackendError::new(format!(
                "PipeWire handshake timeout: {e}"
            ))),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    async fn request<T>(&self, make: impl FnOnce(Reply<T>) -> PwCmd) -> Result<T, BackendError> {
        if !self.connected.load(Ordering::SeqCst) {
            return Err(BackendError::new("PipeWire backend is disconnected"));
        }
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(make(tx))
            .map_err(|_| BackendError::new("PipeWire thread is not running"))?;
        match rx.await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(BackendError::new(e)),
            Err(_) => Err(BackendError::new("PipeWire thread dropped the request")),
        }
    }
}

impl Drop for PipeWireBackend {
    fn drop(&mut self) {
        self.connected.store(false, Ordering::SeqCst);
        let _ = self.tx.send(PwCmd::Shutdown);
    }
}

#[async_trait]
impl AudioBackend for PipeWireBackend {
    async fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        self.request(PwCmd::Snapshot).await
    }

    async fn create_channel(&self, spec: ChannelSpec) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::CreateChannel { spec, reply })
            .await
    }

    async fn destroy_channel(&self, node_name: &str) -> Result<(), BackendError> {
        let node_name = node_name.to_string();
        self.request(|reply| PwCmd::DestroyChannel { node_name, reply })
            .await
    }

    async fn create_mic(&self, spec: MicSpec) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::CreateMic { spec, reply }).await
    }

    async fn destroy_mic(&self, node_name: &str) -> Result<(), BackendError> {
        let node_name = node_name.to_string();
        self.request(|reply| PwCmd::DestroyMic { node_name, reply })
            .await
    }

    async fn set_volume(&self, node_id: u32, ratio: f32) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::SetVolume {
            node_id,
            ratio,
            reply,
        })
        .await
    }

    async fn set_mute(&self, node_id: u32, mute: bool) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::SetMute {
            node_id,
            mute,
            reply,
        })
        .await
    }

    async fn set_default(&self, kind: DefaultKind, node_name: &str) -> Result<(), BackendError> {
        let name = node_name.to_string();
        self.request(|reply| PwCmd::SetDefault { kind, name, reply })
            .await
    }

    async fn move_stream(&self, stream_id: u32, target_node_id: u32) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::MoveStream {
            stream_id,
            target_id: target_node_id,
            reply,
        })
        .await
    }

    async fn clear_stream_target(&self, stream_id: u32) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::ClearStreamTarget { stream_id, reply })
            .await
    }

    async fn create_link(&self, output_port: u32, input_port: u32) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::CreateLink {
            output_port,
            input_port,
            reply,
        })
        .await
    }

    async fn destroy_link(&self, link_id: u32) -> Result<(), BackendError> {
        self.request(|reply| PwCmd::DestroyLink { link_id, reply })
            .await
    }

    async fn shutdown(&self) -> Result<(), BackendError> {
        self.connected.store(false, Ordering::SeqCst);
        let _ = self.tx.send(PwCmd::Shutdown);
        let handle = self.thread.lock().ok().and_then(|mut g| g.take());
        if let Some(h) = handle {
            let mut join_task = tokio::task::spawn_blocking(move || {
                let _ = h.join();
            });
            if tokio::time::timeout(Duration::from_millis(400), &mut join_task)
                .await
                .is_err()
            {
                let _ = self.tx.send(PwCmd::ForceQuit);
                let _ = tokio::time::timeout(Duration::from_millis(400), join_task).await;
            }
        }
        Ok(())
    }
}

// Keep the channel prefix referenced so the invariant (node.name = CHANNEL_NODE_PREFIX + id)
// stays documented next to the adapter props.
const _: () = {
    let _ = CHANNEL_NODE_PREFIX;
};
