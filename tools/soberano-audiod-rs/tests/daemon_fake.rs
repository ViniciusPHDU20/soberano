// language: Rust, file: tests/daemon_fake.rs, target: soberano-audiod-rs
// End-to-end daemon tests over the real Unix-socket JSON-RPC server + Coordinator with the
// in-memory FakeBackend (no PipeWire required).

use serde_json::{json, Value};
use soberano_audiod::backend::fake::FakeBackend;
use soberano_audiod::backend::AudioBackend;
use soberano_audiod::coordinator::Coordinator;
use soberano_audiod::ipc;
use soberano_audiod::store::Paths;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Harness {
    temp: PathBuf,
    paths: Paths,
    socket: PathBuf,
    fake: Arc<FakeBackend>,
    shutdown: watch::Sender<bool>,
    coord_handle: tokio::task::JoinHandle<()>,
    ipc_handle: tokio::task::JoinHandle<()>,
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
        let _ = fs::remove_dir_all(&self.temp);
    }
}

async fn setup() -> Harness {
    setup_with(|_| {}).await
}

async fn setup_with(configure: impl FnOnce(&FakeBackend)) -> Harness {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let temp = std::env::temp_dir().join(format!(
        "soberano-audiod-it-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp);
    let runtime_dir = temp.join("run");
    fs::create_dir_all(&runtime_dir).unwrap();
    let paths = Paths::with_roots(temp.join("config"), temp.join("state"), runtime_dir);
    let socket = paths.socket_file.clone();

    let fake = Arc::new(FakeBackend::new());
    configure(&fake);
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    fake.set_event_sender(event_tx);
    let backend: Arc<dyn AudioBackend> = fake.clone();
    let (events_tx, _) = broadcast::channel(128);
    let coordinator = Coordinator::new(paths.clone(), backend, events_tx.clone()).unwrap();
    let (cmd_tx, cmd_rx) = mpsc::channel(32);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let ipc_handle = ipc::spawn_ipc_server(&socket, cmd_tx, events_tx, shutdown_rx.clone())
        .await
        .unwrap();
    let coord_handle = tokio::spawn(coordinator.run(cmd_rx, event_rx, shutdown_rx));
    Harness {
        temp,
        paths,
        socket,
        fake,
        shutdown: shutdown_tx,
        coord_handle,
        ipc_handle,
    }
}

async fn rpc(socket: &Path, method: &str, params: Value) -> Result<Value, String> {
    ipc::rpc_call(socket, method, params).await
}

async fn ok(socket: &Path, method: &str, params: Value) -> Value {
    rpc(socket, method, params)
        .await
        .unwrap_or_else(|e| panic!("{method} failed: {e}"))
}

async fn wait_for<F>(socket: &Path, method: &str, params: Value, pred: F) -> Value
where
    F: Fn(&Value) -> bool,
{
    let mut last = Value::Null;
    for _ in 0..100 {
        if let Ok(v) = ipc::rpc_call(socket, method, params.clone()).await {
            if pred(&v) {
                return v;
            }
            last = v;
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    panic!("timeout waiting for {method} condition; last={last}");
}

fn channel<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    list.get("channels")?
        .as_array()?
        .iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(id))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn initial_reconcile_creates_default_channel_and_route() {
    let h = setup().await;
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v.get("channels")
            .and_then(|c| c.as_array())
            .map(|a| a.len() == 1)
            .unwrap_or(false)
    })
    .await;
    assert_eq!(status["active_scene"], "default");
    assert_eq!(status["default_sink_mode"], "hardware");
    let mix = &status["channels"][0];
    assert_eq!(mix["id"], "mix");
    assert!(mix["node_id"].is_u64(), "channel node should exist: {mix}");
    assert_eq!(mix["resolved_target"], "alsa_output.test.analog-stereo");

    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    assert_eq!(status["channels"][0]["routed"], json!(true));

    let devices = ok(&h.socket, "devices.list", json!({})).await;
    let devs = devices["devices"].as_array().unwrap();
    assert!(devs
        .iter()
        .any(|d| d["kind"] == "channel" && d["node_name"] == "soberano.channel.mix"));
    assert!(devs
        .iter()
        .any(|d| d["kind"] == "sink" && d["is_default"] == json!(true)));

    // FakeBackend snapshot: two route links (FL/FR) from the channel monitor to the sink.
    let snap = h.fake.snapshot().await.unwrap();
    let ch_node = snap.channel_node("mix").unwrap();
    assert!(snap
        .links
        .iter()
        .any(|l| l.output_node == ch_node.id && l.input_node == 50));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_configured_sink_does_not_hide_hardware_default() {
    // WirePlumber keeps `default.configured.audio.sink` pointing at an unplugged device
    // while `default.audio.sink` (effective) tracks the live hardware sink.
    let h = setup_with(|fake| {
        fake.set_default_sinks(
            Some("alsa_output.unplugged"),
            Some("alsa_output.test.analog-stereo"),
        );
    })
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;

    // Startup reconcile must record the live effective sink, not leave it null.
    let state: Value =
        serde_json::from_str(&fs::read_to_string(&h.paths.state_file).unwrap()).unwrap();
    assert_eq!(state["last_hardware_sink"], "alsa_output.test.analog-stereo");

    // Switching to a channel-default scene and back must restore the effective sink.
    let custom = r#"
id = "canal"
name = "Canal"
default_sink_mode = "channel"
default_channel = "mix"

[[channels]]
id = "mix"
name = "Mix"
target = "auto"
volume = 1.0
mute = false
"#;
    fs::write(h.paths.scenes_dir.join("canal.toml"), custom).unwrap();
    ok(&h.socket, "scene.load", json!({"id": "canal"})).await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
    })
    .await;
    ok(&h.socket, "scene.load", json!({"id": "default"})).await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "alsa_output.test.analog-stereo"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_mode_auto_target_prefers_last_hardware_sink() {
    // A second physical sink with higher priority than the effective default, like a
    // USB microphone/headset sink outranking the chosen HDMI output on real hardware.
    let h = setup_with(|fake| {
        fake.add_physical_sink("alsa_output.highprio", "High Priority Sink", 2000);
    })
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    let custom = r#"
id = "canal"
name = "Canal"
default_sink_mode = "channel"
default_channel = "mix"

[[channels]]
id = "mix"
name = "Mix"
target = "auto"
volume = 1.0
mute = false
"#;
    fs::write(h.paths.scenes_dir.join("canal.toml"), custom).unwrap();
    ok(&h.socket, "scene.load", json!({"id": "canal"})).await;
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
            && v["channels"][0]["resolved_target"] == json!("alsa_output.test.analog-stereo")
    })
    .await;
    assert_eq!(
        status["channels"][0]["resolved_target"],
        json!("alsa_output.test.analog-stereo")
    );
    // Leaving channel mode restores the saved hardware sink, not the higher-priority one.
    ok(&h.socket, "scene.load", json!({"id": "default"})).await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "alsa_output.test.analog-stereo"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_crud_volume_mute_target() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;

    // Invalid / duplicate create
    assert!(rpc(&h.socket, "channel.create", json!({"id": "Bad Id"})).await.is_err());
    assert!(rpc(&h.socket, "channel.create", json!({"id": "mix"})).await.is_err());

    let created = ok(
        &h.socket,
        "channel.create",
        json!({"id": "midia", "name": "Mídia", "volume": 0.8, "mute": true}),
    )
    .await;
    assert_eq!(created["channel"]["id"], "midia");
    assert_eq!(created["channel"]["name"], "Mídia");
    assert!(created["channel"]["node_id"].is_u64());

    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let midia = channel(&list, "midia").unwrap();
    assert_eq!(midia["mute"], json!(true));
    assert!((midia["volume"].as_f64().unwrap() - 0.8).abs() < 1e-4);

    let updated = ok(
        &h.socket,
        "channel.set_volume",
        json!({"id": "midia", "volume": 0.5}),
    )
    .await;
    assert!((updated["channel"]["volume_percent"].as_f64().unwrap() - 50.0).abs() < 0.2);
    let snap = h.fake.snapshot().await.unwrap();
    let node = snap.channel_node("midia").unwrap();
    assert!((node.volume - 0.5).abs() < 0.01);

    let unmuted = ok(
        &h.socket,
        "channel.set_mute",
        json!({"id": "midia", "mode": "off"}),
    )
    .await;
    assert_eq!(unmuted["channel"]["mute"], json!(false));

    let targeted = ok(
        &h.socket,
        "channel.set_target",
        json!({"id": "midia", "target": "alsa_output.test.analog-stereo"}),
    )
    .await;
    assert_eq!(
        targeted["channel"]["resolved_target"],
        "alsa_output.test.analog-stereo"
    );
    assert!(rpc(
        &h.socket,
        "channel.set_target",
        json!({"id": "midia", "target": "does.not.exist"})
    )
    .await
    .is_err());
    assert!(rpc(&h.socket, "channel.set_volume", json!({"id": "midia", "volume": 2.0}))
        .await
        .is_err());

    let removed = ok(&h.socket, "channel.remove", json!({"id": "midia"})).await;
    assert_eq!(removed["removed"], "midia");
    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia").is_none()
    })
    .await;
    assert!(channel(&list, "mix").is_some());
    let snap = h.fake.snapshot().await.unwrap();
    assert!(snap.channel_node("midia").is_none());
    assert!(!snap
        .links
        .iter()
        .any(|l| l.output_node == snap.nodes.iter().find(|n| n.node_name == "soberano.channel.midia").map(|n| n.id).unwrap_or(u32::MAX)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn app_assign_routes_stream_and_persists_rule() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    ok(&h.socket, "channel.create", json!({"id": "midia"})).await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia")
            .map(|c| c["node_id"].is_u64())
            .unwrap_or(false)
    })
    .await;

    let stream_id = h.fake.push_output_stream("Firefox", Some("firefox"));
    let streams = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream_id)))
            .unwrap_or(false)
    })
    .await;
    let stream = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(stream_id))
        .unwrap();
    assert_eq!(stream["channel"], Value::Null);

    let assigned = ok(
        &h.socket,
        "app.assign",
        json!({"match": "firefox", "channel": "midia"}),
    )
    .await;
    assert_eq!(assigned["stream_id"], json!(stream_id));
    assert_eq!(assigned["rule_added"], json!(true));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia"))
            .unwrap_or(false)
    })
    .await;

    // Stream volume/mute controls.
    ok(
        &h.socket,
        "app.set_volume",
        json!({"stream_id": stream_id, "volume": 0.6}),
    )
    .await;
    ok(
        &h.socket,
        "app.set_mute",
        json!({"stream_id": stream_id, "mute": true}),
    )
    .await;
    let streams = ok(&h.socket, "streams.list", json!({})).await;
    let stream = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(stream_id))
        .unwrap();
    assert!((stream["volume"].as_f64().unwrap() - 0.6).abs() < 0.01);
    assert_eq!(stream["mute"], json!(true));

    // Rule persisted in the active scene TOML.
    ok(&h.socket, "scene.save", json!({})).await;
    let saved = fs::read_to_string(h.paths.scenes_dir.join("default.toml")).unwrap();
    assert!(saved.contains("match_binary = \"firefox\""), "{saved}");
    assert!(saved.contains("channel = \"midia\""), "{saved}");

    // A new Firefox stream is routed automatically by the rule.
    h.fake.remove_stream(stream_id);
    let stream2 = h.fake.push_output_stream("Firefox", Some("firefox"));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream2) && s["channel"] == "midia"))
            .unwrap_or(false)
    })
    .await;

    // Unassign returns the stream to the default sink and drops the rule.
    let un = ok(&h.socket, "app.unassign", json!({"match": "firefox"})).await;
    assert_eq!(un["rules_removed"], json!(1));
    assert_eq!(un["stream_ids"], json!([stream2]));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream2) && s["channel"].is_null()))
            .unwrap_or(false)
    })
    .await;
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert_eq!(status["scene_dirty"], json!(true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manual_move_is_respected_until_reassigned() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    ok(&h.socket, "channel.create", json!({"id": "midia"})).await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia")
            .map(|c| c["node_id"].is_u64())
            .unwrap_or(false)
    })
    .await;
    let stream_id = h.fake.push_output_stream("mpv", Some("mpv"));
    ok(
        &h.socket,
        "app.assign",
        json!({"stream_id": stream_id, "channel": "midia"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia"))
            .unwrap_or(false)
    })
    .await;

    // User drags the stream to the hardware sink in pavucontrol.
    h.fake.simulate_user_move(stream_id, 50);
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream_id) && s["channel"].is_null()))
            .unwrap_or(false)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let streams = ok(&h.socket, "streams.list", json!({})).await;
    let stream = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(stream_id))
        .unwrap();
    assert!(stream["channel"].is_null(), "daemon must not fight a manual move");

    // Explicit reassign applies again.
    ok(
        &h.socket,
        "app.assign",
        json!({"stream_id": stream_id, "channel": "midia"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia"))
            .unwrap_or(false)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scene_save_load_delete_and_default_mode() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    ok(
        &h.socket,
        "channel.create",
        json!({"id": "jogos", "name": "Jogos", "volume": 0.9}),
    )
    .await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "jogos")
            .map(|c| c["node_id"].is_u64())
            .unwrap_or(false)
    })
    .await;

    let saved = ok(
        &h.socket,
        "scene.save",
        json!({"id": "jogos", "name": "Jogos"}),
    )
    .await;
    assert_eq!(saved["id"], "jogos");
    assert!(h.paths.scenes_dir.join("jogos.toml").exists());

    let list = ok(&h.socket, "scene.list", json!({})).await;
    let ids: Vec<&str> = list["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    assert!(ids.contains(&"default"));
    assert!(ids.contains(&"jogos"));
    assert_eq!(list["active_scene"], "jogos");

    // Loading default removes the jogos node and its route.
    ok(&h.socket, "scene.load", json!({"id": "default"})).await;
    let _ = wait_for(&h.socket, "devices.list", json!({}), |v| {
        !v["devices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["node_name"] == "soberano.channel.jogos")
    })
    .await;
    assert_eq!(
        ok(&h.socket, "status.get", json!({})).await["active_scene"],
        "default"
    );

    // Loading jogos brings it back with its saved volume.
    ok(&h.socket, "scene.load", json!({"id": "jogos"})).await;
    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "jogos")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let jogos = channel(&list, "jogos").unwrap();
    assert!((jogos["volume"].as_f64().unwrap() - 0.9).abs() < 1e-3);

    // Custom scene with default_sink_mode = "channel" makes the virtual channel the default.
    let custom = r#"
id = "tudo_canal"
name = "Tudo no canal"
default_sink_mode = "channel"
default_channel = "mix"

[[channels]]
id = "mix"
name = "Mix"
target = "auto"
volume = 1.0
mute = false
"#;
    fs::write(h.paths.scenes_dir.join("tudo_canal.toml"), custom).unwrap();
    ok(&h.socket, "scene.load", json!({"id": "tudo_canal"})).await;
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
    })
    .await;
    assert_eq!(status["default_sink_mode"], "channel");

    // Back to hardware mode restores the physical sink.
    ok(&h.socket, "scene.load", json!({"id": "default"})).await;
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "alsa_output.test.analog-stereo"
    })
    .await;
    assert_eq!(status["default_sink_mode"], "hardware");

    // Delete non-active scene; active scene deletion is rejected.
    ok(&h.socket, "scene.delete", json!({"id": "jogos"})).await;
    assert!(!h.paths.scenes_dir.join("jogos.toml").exists());
    assert!(rpc(&h.socket, "scene.delete", json!({"id": "default"}))
        .await
        .is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn default_set_and_events_subscribe() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;

    let mut events = ipc::subscribe(&h.socket).await.unwrap();
    ok(&h.socket, "channel.create", json!({"id": "evt"})).await;
    let mut saw_changed = false;
    for _ in 0..20 {
        match tokio::time::timeout(Duration::from_millis(500), events.next_event()).await {
            Ok(Ok(Some(ev))) => {
                if ev["method"] == "state.changed" {
                    saw_changed = true;
                    break;
                }
            }
            _ => break,
        }
    }
    assert!(saw_changed, "expected a state.changed notification");

    let res = ok(
        &h.socket,
        "default.set",
        json!({"kind": "sink", "name": "alsa_output.test.analog-stereo"}),
    )
    .await;
    assert_eq!(res["name"], "alsa_output.test.analog-stereo");
    assert!(rpc(
        &h.socket,
        "default.set",
        json!({"kind": "sink", "name": "missing"})
    )
    .await
    .is_err());
    assert!(rpc(&h.socket, "no.such.method", json!({})).await.is_err());

    // State file records the active scene and channel runtime values.
    ok(&h.socket, "channel.set_volume", json!({"id": "mix", "volume": 0.75}))
        .await;
    let state_raw = fs::read_to_string(&h.paths.state_file).unwrap();
    let state: Value = serde_json::from_str(&state_raw).unwrap();
    assert_eq!(state["active_scene"], "default");
    assert!((state["channels"]["mix"]["volume"].as_f64().unwrap() - 0.75).abs() < 1e-3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn peer_cred_rejects_nothing_and_handles_bad_json() {
    let h = setup().await;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let stream = tokio::net::UnixStream::connect(&h.socket).await.unwrap();
    let (r, mut w) = stream.into_split();
    w.write_all(b"not json\n").await.unwrap();
    let mut reader = BufReader::new(r);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    let resp: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(resp["error"]["code"], json!(-32700));
    // Connection stays usable for a valid request afterwards.
    w.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"status.get\",\"params\":{}}\n")
        .await
        .unwrap();
    line.clear();
    reader.read_line(&mut line).await.unwrap();
    let resp: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(resp["id"], json!(7));
    assert_eq!(resp["result"]["active_scene"], "default");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_restores_hardware_default_and_cleans_channels() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    // Put the fake backend in channel-default mode through a scene.
    let custom = r#"
id = "canal"
name = "Canal"
default_sink_mode = "channel"
default_channel = "mix"

[[channels]]
id = "mix"
name = "Mix"
target = "auto"
volume = 1.0
mute = false
"#;
    fs::write(h.paths.scenes_dir.join("canal.toml"), custom).unwrap();
    ok(&h.socket, "scene.load", json!({"id": "canal"})).await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
    })
    .await;

    let _ = h.shutdown.send(true);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let snap = h.fake.snapshot().await.unwrap();
    assert!(snap.nodes.iter().all(|n| !n.is_channel()));
    assert_eq!(
        snap.default_configured_sink.as_deref(),
        Some("alsa_output.test.analog-stereo")
    );
    let _ = &h.coord_handle;
    let _ = &h.ipc_handle;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn snapshot_get_returns_status_devices_streams_scenes_in_one_call() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    let snap = ok(&h.socket, "snapshot.get", json!({})).await;
    assert_eq!(snap["status"]["active_scene"], "default");
    assert!(snap["status"]["channels"][0]["id"] == "mix");
    assert!(snap["devices"]["devices"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert!(snap["streams"]["streams"].is_array());
    assert!(snap["scenes"]["scenes"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert_eq!(snap["scenes"]["active_scene"], "default");
}
