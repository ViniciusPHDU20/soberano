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
    setup_full(|_| {}, configure).await
}

/// Full harness: `before_start` runs after the XDG dirs exist and before the coordinator
/// loads config/scenes, so tests can seed `config.toml` (profiles, options) and scenes.
async fn setup_full(
    before_start: impl FnOnce(&Paths),
    configure: impl FnOnce(&FakeBackend),
) -> Harness {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let temp = std::env::temp_dir().join(format!("soberano-audiod-it-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    let runtime_dir = temp.join("run");
    fs::create_dir_all(&runtime_dir).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let paths = Paths::with_roots(temp.join("config"), temp.join("state"), runtime_dir);
    let socket = paths.socket_file.clone();
    fs::create_dir_all(&paths.scenes_dir).unwrap();
    before_start(&paths);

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
    assert_eq!(
        state["last_hardware_sink"],
        "alsa_output.test.analog-stereo"
    );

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
    assert!(rpc(&h.socket, "channel.create", json!({"id": "Bad Id"}))
        .await
        .is_err());
    assert!(rpc(&h.socket, "channel.create", json!({"id": "mix"}))
        .await
        .is_err());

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
    assert!(rpc(
        &h.socket,
        "channel.set_volume",
        json!({"id": "midia", "volume": 2.0})
    )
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
    assert!(!snap.links.iter().any(|l| l.output_node
        == snap
            .nodes
            .iter()
            .find(|n| n.node_name == "soberano.channel.midia")
            .map(|n| n.id)
            .unwrap_or(u32::MAX)));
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
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia")
            })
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
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream2) && s["channel"] == "midia")
            })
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
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream2) && s["channel"].is_null())
            })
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
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia")
            })
            .unwrap_or(false)
    })
    .await;

    // User drags the stream to the hardware sink in pavucontrol.
    h.fake.simulate_user_move(stream_id, 50);
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream_id) && s["channel"].is_null())
            })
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
    assert!(
        stream["channel"].is_null(),
        "daemon must not fight a manual move"
    );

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
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(stream_id) && s["channel"] == "midia")
            })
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
    ok(
        &h.socket,
        "channel.set_volume",
        json!({"id": "mix", "volume": 0.75}),
    )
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
    assert!(snap.nodes.iter().all(|n| !n.is_mic()));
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
    assert_eq!(snap["mics"]["mics"][0]["id"], "mic");
    assert_eq!(snap["status"]["mics"][0]["node_name"], "soberano.mic.mic");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn virtual_mic_created_and_fed_by_default_source() {
    let h = setup().await;
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["node_id"].is_u64() && v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let mic = &status["mics"][0];
    assert_eq!(mic["id"], "mic");
    assert_eq!(mic["node_name"], "soberano.mic.mic");
    assert_eq!(mic["resolved_source"], "alsa_input.test.analog-stereo");

    let snap = h.fake.snapshot().await.unwrap();
    let mic_node = snap.mic_node("mic").expect("virtual mic node");
    assert_eq!(mic_node.media_class, "Audio/Source/Virtual");
    assert!(mic_node.is_virtual);
    let src = snap.node_by_name("alsa_input.test.analog-stereo").unwrap();
    let mic_inputs: Vec<u32> = snap
        .ports_of(mic_node.id)
        .filter(|p| p.direction == "in")
        .map(|p| p.id)
        .collect();
    assert_eq!(mic_inputs.len(), 2);
    for inp in &mic_inputs {
        assert!(snap.links.iter().any(|l| l.output_node == src.id
            && l.input_node == mic_node.id
            && l.input_port == *inp));
    }
    let devices = ok(&h.socket, "devices.list", json!({})).await;
    assert!(devices["devices"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["kind"] == "mic" && d["node_name"] == "soberano.mic.mic"));

    // Volume/mute update both the scene and the virtual mic node.
    ok(
        &h.socket,
        "mic.set_volume",
        json!({"id": "mic", "volume": 0.5}),
    )
    .await;
    let muted = ok(
        &h.socket,
        "mic.set_mute",
        json!({"id": "mic", "mode": "on"}),
    )
    .await;
    assert_eq!(muted["mic"]["mute"], json!(true));
    let snap = h.fake.snapshot().await.unwrap();
    let node = snap.mic_node("mic").unwrap();
    assert!((node.volume - 0.5).abs() < 0.01);
    assert!(node.mute);

    // Create + remove a second virtual mic.
    let created = ok(
        &h.socket,
        "mic.create",
        json!({"id": "call", "name": "Chamada", "volume": 0.8}),
    )
    .await;
    assert_eq!(created["mic"]["node_name"], "soberano.mic.call");
    assert_eq!(created["mic"]["linked"], json!(true));
    let removed = ok(&h.socket, "mic.remove", json!({"id": "call"})).await;
    assert_eq!(removed["removed"], "call");
    let _ = wait_for(&h.socket, "mic.list", json!({}), |v| {
        v["mics"].as_array().map(|a| a.len() == 1).unwrap_or(false)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    assert!(snap.mic_node("call").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mic_hotplug_and_default_source_change() {
    let h = setup_with(|fake| {
        fake.add_physical_source("alsa_input.usb.headset", "USB Headset Mic", 1200, false);
        fake.add_physical_source("alsa_input.usb.mono", "Mono Mic", 900, true);
    })
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let usb_id = h
        .fake
        .snapshot()
        .await
        .unwrap()
        .node_by_name("alsa_input.usb.headset")
        .unwrap()
        .id;

    // Changing the default source moves the auto mic link to the new device.
    h.fake.set_default_sources(
        Some("alsa_input.usb.headset"),
        Some("alsa_input.usb.headset"),
    );
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["resolved_source"] == json!("alsa_input.usb.headset")
            && v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let mic_node = snap.mic_node("mic").unwrap();
    assert!(snap
        .links
        .iter()
        .any(|l| l.output_node == usb_id && l.input_node == mic_node.id));
    assert!(!snap
        .links
        .iter()
        .any(|l| l.output_node == 51 && l.input_node == mic_node.id));

    // Explicit mono source fans the single capture_MONO port out to both stereo inputs.
    ok(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "alsa_input.usb.mono"}),
    )
    .await;
    let mono_id = h
        .fake
        .snapshot()
        .await
        .unwrap()
        .node_by_name("alsa_input.usb.mono")
        .unwrap()
        .id;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["resolved_source"] == json!("alsa_input.usb.mono")
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let mic_node = snap.mic_node("mic").unwrap();
    let mono_links: Vec<_> = snap
        .links
        .iter()
        .filter(|l| l.output_node == mono_id && l.input_node == mic_node.id)
        .collect();
    assert_eq!(mono_links.len(), 2, "mono source should feed FL and FR");

    // Hot-unplug: links disappear but the virtual mic stays available.
    h.fake.remove_node("alsa_input.usb.mono");
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["linked"] == json!(false) && v["mics"][0]["node_id"].is_u64()
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let mic_node = snap.mic_node("mic").unwrap();
    assert!(!snap.links.iter().any(|l| l.input_node == mic_node.id));

    // Hot-plug back: auto source falls back to the physical source and relinks.
    h.fake.set_default_sources(None, None);
    ok(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "auto"}),
    )
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["linked"] == json!(true)
    })
    .await;
    assert!(rpc(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "does.not.exist"})
    )
    .await
    .is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profiles_apply_on_default_sink_change() {
    let fone_scene = r#"
id = "fone"
name = "Fone"
[[channels]]
id = "mix"
name = "Principal"
target = "auto"
volume = 0.7
mute = false
"#;
    let h = setup_full(
        |paths| {
            fs::write(
                &paths.config_file,
                r#"
[general]
default_scene = "default"
restore_last_scene = true
remember_last_channel = false

[[profiles]]
scene = "fone"
sink = "*usb*"
priority = 10

[[profiles]]
scene = "default"
sink = "alsa_output.test.*"
priority = 1
"#,
            )
            .unwrap();
            let default_scene = r#"
id = "default"
name = "Padrão"
[[channels]]
id = "mix"
name = "Principal"
target = "auto"
volume = 1.0
mute = false
"#;
            fs::write(paths.scenes_dir.join("default.toml"), default_scene).unwrap();
            fs::write(paths.scenes_dir.join("fone.toml"), fone_scene).unwrap();
        },
        |fake| {
            fake.add_physical_sink("alsa_output.usb.headset", "USB Headset", 2000);
        },
    )
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    // Startup records the anchor; it does not apply a profile over the restored scene.
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert_eq!(status["active_scene"], "default");
    let profiles = ok(&h.socket, "profile.list", json!({})).await;
    assert_eq!(profiles["profiles"].as_array().unwrap().len(), 2);
    assert_eq!(profiles["profiles"][0]["matched"], json!(false));
    assert_eq!(profiles["profiles"][1]["matched"], json!(true));

    let mut events = ipc::subscribe(&h.socket).await.unwrap();
    // Switching the default sink to the USB headset applies the matching scene.
    h.fake.set_default_sinks(
        Some("alsa_output.usb.headset"),
        Some("alsa_output.usb.headset"),
    );
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["active_scene"] == json!("fone")
    })
    .await;
    assert_eq!(status["channels"][0]["id"], "mix");
    assert!((status["channels"][0]["volume"].as_f64().unwrap() - 0.7).abs() < 1e-3);

    let mut saw_profile_event = false;
    for _ in 0..20 {
        match tokio::time::timeout(Duration::from_millis(500), events.next_event()).await {
            Ok(Ok(Some(ev))) => {
                if ev["method"] == "profile.applied" && ev["params"]["scene"] == "fone" {
                    saw_profile_event = true;
                    break;
                }
            }
            _ => break,
        }
    }
    assert!(saw_profile_event, "expected a profile.applied event");

    // Switching back to the analog sink applies the default profile scene.
    h.fake.set_default_sinks(
        Some("alsa_output.test.analog-stereo"),
        Some("alsa_output.test.analog-stereo"),
    );
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["active_scene"] == json!("default")
    })
    .await;

    // Profile CRUD persists to config.toml.
    let added = ok(
        &h.socket,
        "profile.add",
        json!({"scene": "default", "sink": "*bluetooth*", "priority": 3}),
    )
    .await;
    assert_eq!(added["profiles"].as_array().unwrap().len(), 3);
    let cfg = fs::read_to_string(&h.paths.config_file).unwrap();
    assert!(cfg.contains("*bluetooth*"), "{cfg}");
    let removed = ok(&h.socket, "profile.remove", json!({"index": 2})).await;
    assert_eq!(removed["profiles"].as_array().unwrap().len(), 2);
    assert!(rpc(&h.socket, "profile.add", json!({"scene": "default"}))
        .await
        .is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn app_rule_priority_enabled_and_persistent_override() {
    let scene = r#"
id = "regras"
name = "Regras"
[[channels]]
id = "baixo"
name = "Baixo"
target = "auto"
volume = 1.0
mute = false
[[channels]]
id = "alto"
name = "Alto"
target = "auto"
volume = 1.0
mute = false
[[apps]]
match_binary = "fire*"
channel = "baixo"
priority = 1
enabled = true
[[apps]]
match_binary = "firefox"
channel = "alto"
priority = 10
enabled = true
[[apps]]
match_binary = "*"
channel = "baixo"
priority = 99
enabled = false
"#;
    let h = setup_full(
        |paths| {
            fs::write(paths.scenes_dir.join("regras.toml"), scene).unwrap();
        },
        |_| {},
    )
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    ok(&h.socket, "scene.load", json!({"id": "regras"})).await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "alto")
            .map(|c| c["node_id"].is_u64() && c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;

    let ff = h.fake.push_output_stream("Firefox", Some("firefox"));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff) && s["channel"] == "alto")
            })
            .unwrap_or(false)
    })
    .await;
    // Lower-priority glob rule still wins for apps without a higher-priority rule.
    let fb = h.fake.push_output_stream("Firebird", Some("firebird"));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(fb) && s["channel"] == "baixo")
            })
            .unwrap_or(false)
    })
    .await;

    // Manual move away from the rule persists an override in state.json. Wait for the
    // debounced reconcile to record it (streams.list alone would see the hardware link first).
    h.fake.simulate_user_move(ff, 50);
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["overrides"]["firefox"] == json!("default")
            && v["apps"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .any(|s| s["id"] == json!(ff) && s["channel"].is_null())
                })
                .unwrap_or(false)
    })
    .await;
    let state: Value =
        serde_json::from_str(&fs::read_to_string(&h.paths.state_file).unwrap()).unwrap();
    assert_eq!(state["app_overrides"]["firefox"], json!("default"));

    // A new stream of the same app respects the persisted override (stays on hardware).
    h.fake.remove_stream(ff);
    let ff2 = h.fake.push_output_stream("Firefox", Some("firefox"));
    tokio::time::sleep(Duration::from_millis(250)).await;
    let streams = ok(&h.socket, "streams.list", json!({})).await;
    let s2 = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(ff2))
        .unwrap();
    assert!(
        s2["channel"].is_null(),
        "persisted override should keep it on hardware: {s2}"
    );

    // Explicit assign clears the override and routes again.
    let assigned = ok(
        &h.socket,
        "app.assign",
        json!({"match": "firefox", "channel": "alto", "priority": 20}),
    )
    .await;
    assert_eq!(assigned["rule_updated"], json!(true));
    assert_eq!(assigned["rules"], json!(3));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff2) && s["channel"] == "alto")
            })
            .unwrap_or(false)
    })
    .await;
    let state: Value =
        serde_json::from_str(&fs::read_to_string(&h.paths.state_file).unwrap()).unwrap();
    assert!(state["app_overrides"].get("firefox").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remember_last_channel_is_opt_in() {
    let h = setup_full(
        |paths| {
            fs::write(
                &paths.config_file,
                r#"[general]
default_scene = "default"
remember_last_channel = true
"#,
            )
            .unwrap();
        },
        |_| {},
    )
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    ok(
        &h.socket,
        "channel.create",
        json!({"id": "midia", "name": "Mídia"}),
    )
    .await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia")
            .map(|c| c["node_id"].is_u64() && c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let ff = h.fake.push_output_stream("Firefox", Some("firefox"));
    let over = ok(
        &h.socket,
        "app.override",
        json!({"match": "firefox", "channel": "midia"}),
    )
    .await;
    assert_eq!(over["stream_ids"], json!([ff]));
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["last_channels"]["firefox"] == json!("midia") && v["apps"][0]["channel"] == json!("midia")
    })
    .await;
    assert_eq!(status["remember_last_channel"], json!(true));

    // Clearing the override drops only the pin; the remembered last channel still routes.
    ok(&h.socket, "app.clear_override", json!({"match": "firefox"})).await;
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert!(status["overrides"].get("firefox").is_none());
    h.fake.remove_stream(ff);
    let ff2 = h.fake.push_output_stream("Firefox", Some("firefox"));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff2) && s["channel"] == "midia")
            })
            .unwrap_or(false)
    })
    .await;

    // Pinning to `default` persists an override that wins over the remembered channel.
    ok(
        &h.socket,
        "app.override",
        json!({"match": "firefox", "channel": "default"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff2) && s["channel"].is_null())
            })
            .unwrap_or(false)
    })
    .await;
    h.fake.remove_stream(ff2);
    let ff3 = h.fake.push_output_stream("Firefox", Some("firefox"));
    tokio::time::sleep(Duration::from_millis(250)).await;
    let streams = ok(&h.socket, "streams.list", json!({})).await;
    let s3 = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(ff3))
        .unwrap();
    assert!(s3["channel"].is_null());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rich_state_changed_events_report_changes() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    let mut events = ipc::subscribe(&h.socket).await.unwrap();
    ok(&h.socket, "channel.create", json!({"id": "evt2"})).await;
    let mut channel_event = None;
    for _ in 0..20 {
        match tokio::time::timeout(Duration::from_millis(500), events.next_event()).await {
            Ok(Ok(Some(ev))) => {
                if ev["method"] == "state.changed"
                    && ev["params"]["changes"]
                        .as_array()
                        .map(|a| a.iter().any(|c| c == "channels"))
                        .unwrap_or(false)
                {
                    channel_event = Some(ev);
                    break;
                }
            }
            _ => break,
        }
    }
    let ev = channel_event.expect("state.changed with channels change");
    assert!(ev["params"]["scene_name"].is_string());
    assert!(ev["params"]["timestamp_ms"].is_u64());
    assert!(ev["params"]["default_sink"].is_string());
    assert!(ev["params"].get("default_source").is_some());

    ok(&h.socket, "mic.create", json!({"id": "evtmic"})).await;
    let mut mic_event = None;
    for _ in 0..20 {
        match tokio::time::timeout(Duration::from_millis(500), events.next_event()).await {
            Ok(Ok(Some(ev))) => {
                if ev["method"] == "state.changed"
                    && ev["params"]["changes"]
                        .as_array()
                        .map(|a| a.iter().any(|c| c == "mics"))
                        .unwrap_or(false)
                {
                    mic_event = Some(ev);
                    break;
                }
            }
            _ => break,
        }
    }
    assert!(
        mic_event.is_some(),
        "expected state.changed with mics change"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_profile_and_hotplug_cycle() {
    let scene = |id: &str, vol: f32| {
        format!(
            r#"
id = "{id}"
name = "{id}"
[[channels]]
id = "mix"
name = "Principal"
target = "auto"
volume = {vol}
mute = false
"#
        )
    };
    let h = setup_full(
        |paths| {
            fs::write(
                &paths.config_file,
                r#"
[general]
default_scene = "default"
restore_last_scene = true

[[profiles]]
scene = "mono"
source = "*mono*"
priority = 5

[[profiles]]
scene = "default"
source = "*analog*"
priority = 1
"#,
            )
            .unwrap();
            fs::write(paths.scenes_dir.join("default.toml"), scene("default", 1.0)).unwrap();
            fs::write(paths.scenes_dir.join("mono.toml"), scene("mono", 0.6)).unwrap();
        },
        |fake| {
            fake.add_physical_source("alsa_input.usb.mono", "USB Mono", 1500, true);
        },
    )
    .await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true)
    })
    .await;
    assert_eq!(
        ok(&h.socket, "status.get", json!({})).await["active_scene"],
        "default"
    );

    // Changing the default source to the mono mic applies the source profile.
    h.fake
        .set_default_sources(Some("alsa_input.usb.mono"), Some("alsa_input.usb.mono"));
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["active_scene"] == json!("mono")
    })
    .await;
    assert!((status["channels"][0]["volume"].as_f64().unwrap() - 0.6).abs() < 1e-3);

    // Hot-unplug of the default source falls back to the analog source -> default scene.
    h.fake.remove_node("alsa_input.usb.mono");
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["active_scene"] == json!("default")
    })
    .await;

    // Hot-plug back + default switch re-applies the mono profile.
    h.fake
        .add_physical_source("alsa_input.usb.mono", "USB Mono", 1500, true);
    h.fake
        .set_default_sources(Some("alsa_input.usb.mono"), Some("alsa_input.usb.mono"));
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["active_scene"] == json!("mono")
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mic_mix_and_channel_source() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let mic_id = snap.mic_node("mic").unwrap().id;
    let src_id = snap
        .node_by_name("alsa_input.test.analog-stereo")
        .unwrap()
        .id;
    let ch_id = snap.channel_node("mix").unwrap().id;
    let mic_inputs: Vec<u32> = snap
        .ports_of(mic_id)
        .filter(|p| p.direction == "in")
        .map(|p| p.id)
        .collect();

    // Mix the channel monitor into the virtual mic alongside the physical source.
    let res = ok(
        &h.socket,
        "mic.set_mix",
        json!({"id": "mic", "mix": ["mix"]}),
    )
    .await;
    assert_eq!(res["mic"]["mix"], json!(["mix"]));
    assert_eq!(
        res["mic"]["resolved_mix"][0]["resolved"],
        json!("soberano.channel.mix")
    );
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["resolved_mix"][0]["linked"] == json!(true)
            && v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let from_src = snap
        .links
        .iter()
        .filter(|l| l.output_node == src_id && l.input_node == mic_id)
        .count();
    let from_ch = snap
        .links
        .iter()
        .filter(|l| l.output_node == ch_id && l.input_node == mic_id)
        .count();
    assert_eq!(from_src, 2, "physical source should feed both mic inputs");
    assert_eq!(
        from_ch, 2,
        "channel monitor should mix into both mic inputs"
    );
    for inp in &mic_inputs {
        let incoming = snap
            .links
            .iter()
            .filter(|l| l.input_node == mic_id && l.input_port == *inp)
            .count();
        assert_eq!(incoming, 2, "input port {inp} should sum source + channel");
    }

    // Clearing the mix removes only the channel links.
    let res = ok(&h.socket, "mic.set_mix", json!({"id": "mic", "mix": []})).await;
    assert_eq!(res["mic"]["mix"], json!([]));
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    assert!(!snap
        .links
        .iter()
        .any(|l| l.output_node == ch_id && l.input_node == mic_id));
    assert_eq!(
        snap.links
            .iter()
            .filter(|l| l.output_node == src_id && l.input_node == mic_id)
            .count(),
        2
    );

    // The primary source can also be a channel (mic carries system audio).
    let res = ok(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "soberano.channel.mix"}),
    )
    .await;
    assert_eq!(res["mic"]["resolved_source"], json!("soberano.channel.mix"));
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["resolved_source"] == json!("soberano.channel.mix")
            && v["mics"][0]["linked"] == json!(true)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    assert_eq!(
        snap.links
            .iter()
            .filter(|l| l.output_node == ch_id && l.input_node == mic_id)
            .count(),
        2
    );
    assert!(!snap
        .links
        .iter()
        .any(|l| l.output_node == src_id && l.input_node == mic_id));

    // Back to auto follows the physical default source again.
    let res = ok(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "auto"}),
    )
    .await;
    assert_eq!(
        res["mic"]["resolved_source"],
        json!("alsa_input.test.analog-stereo")
    );
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["mics"][0]["resolved_source"] == json!("alsa_input.test.analog-stereo")
            && v["mics"][0]["linked"] == json!(true)
    })
    .await;

    // Unknown mix/source references are rejected.
    assert!(rpc(
        &h.socket,
        "mic.set_mix",
        json!({"id": "mic", "mix": ["does.not.exist"]})
    )
    .await
    .is_err());
    assert!(rpc(
        &h.socket,
        "mic.set_source",
        json!({"id": "mic", "source": "does.not.exist"})
    )
    .await
    .is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suspend_resume_keeps_routes_and_mic() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["channels"][0]["routed"] == json!(true) && v["mics"][0]["linked"] == json!(true)
    })
    .await;
    ok(
        &h.socket,
        "mic.set_volume",
        json!({"id": "mic", "volume": 0.6}),
    )
    .await;
    ok(
        &h.socket,
        "channel.create",
        json!({"id": "midia", "name": "Mídia"}),
    )
    .await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "midia")
            .map(|c| c["node_id"].is_u64() && c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let ff = h.fake.push_output_stream("Firefox", Some("firefox"));
    ok(
        &h.socket,
        "app.assign",
        json!({"match": "firefox", "channel": "midia"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff) && s["channel"] == "midia")
            })
            .unwrap_or(false)
    })
    .await;

    // Suspend the physical sink and source, then resume them.
    for state in ["suspended", "running"] {
        h.fake
            .set_node_state("alsa_output.test.analog-stereo", state);
        h.fake
            .set_node_state("alsa_input.test.analog-stereo", state);
        tokio::time::sleep(Duration::from_millis(120)).await;
        let status = ok(&h.socket, "status.get", json!({})).await;
        assert_eq!(status["channels"][0]["routed"], json!(true));
        assert_eq!(status["mics"][0]["linked"], json!(true));
        assert!((status["mics"][0]["volume"].as_f64().unwrap() - 0.6).abs() < 1e-3);
        assert_eq!(channel(&status, "midia").unwrap()["routed"], json!(true));
        let streams = ok(&h.socket, "streams.list", json!({})).await;
        let stream = streams["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == json!(ff))
            .unwrap();
        assert_eq!(stream["channel"], json!("midia"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_channel_fails_over_stream_and_self_heals() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let before = ok(&h.socket, "channel.list", json!({})).await;
    let old_node_id = channel(&before, "mix").unwrap()["node_id"]
        .as_u64()
        .unwrap();

    let ff = h.fake.push_output_stream("Firefox", Some("firefox"));
    ok(
        &h.socket,
        "app.assign",
        json!({"match": "firefox", "channel": "mix"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff) && s["channel"] == "mix")
            })
            .unwrap_or(false)
    })
    .await;

    // PipeWire marks the virtual channel node as errored (the -22 start failure).
    h.fake.set_node_state(
        "soberano.channel.mix",
        "error: start node error -22: Argumento inválido",
    );

    // Fail-safe: the stream leaves the dead channel immediately, with target.node cleared
    // so WirePlumber stops persisting a route to the broken channel.
    let streams = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter().any(|s| {
                    s["id"] == json!(ff) && s["channel"].is_null() && s["target_node"].is_null()
                })
            })
            .unwrap_or(false)
    })
    .await;
    assert!(streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == json!(ff)));
    let snap = h.fake.snapshot().await.unwrap();
    let failed_id = snap.channel_node("mix").map(|n| n.id).unwrap();
    let stream_link = snap.links.iter().find(|l| l.output_node == ff).unwrap();
    assert_ne!(
        stream_link.input_node, failed_id,
        "stream must not stay linked to failed channel"
    );

    // After the grace period the failed node is destroyed and recreated healthy; the scene
    // rule re-applies and the stream returns to the channel.
    let healed = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| {
                c["node_id"].as_u64() != Some(old_node_id)
                    && c["routed"] == json!(true)
                    && c["failed"] == json!(false)
            })
            .unwrap_or(false)
    })
    .await;
    let new_node_id = channel(&healed, "mix").unwrap()["node_id"]
        .as_u64()
        .unwrap();
    assert_ne!(new_node_id, old_node_id);
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff) && s["channel"] == "mix")
            })
            .unwrap_or(false)
    })
    .await;
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert_eq!(status["degraded"], json!(false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persisted_target_to_failed_channel_is_cleared_on_new_stream() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let list = ok(&h.socket, "channel.list", json!({})).await;
    let channel_id = channel(&list, "mix").unwrap()["node_id"].as_u64().unwrap() as u32;

    h.fake
        .set_node_state("soberano.channel.mix", "error: start node error -22");
    // Simulate WirePlumber restoring ~/.local/state/wireplumber/stream-properties target
    // for an app that starts while the channel is broken.
    let discord = h.fake.push_output_stream("Discord", Some("discord"));
    h.fake.simulate_user_move(discord, channel_id);

    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter().any(|s| {
                    s["id"] == json!(discord)
                        && s["channel"].is_null()
                        && s["target_node"].is_null()
                })
            })
            .unwrap_or(false)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    let failed_id = snap.channel_node("mix").map(|n| n.id).unwrap();
    let stream_links: Vec<_> = snap
        .links
        .iter()
        .filter(|l| l.output_node == discord)
        .collect();
    assert!(!stream_links.is_empty());
    assert!(stream_links.iter().all(|l| l.input_node != failed_id));
    assert_eq!(stream_links[0].input_node, 50);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_default_channel_falls_back_to_hardware_and_returns_after_heal() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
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
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
            && channel(v, "mix")
                .map(|c| c["routed"] == json!(true))
                .unwrap_or(false)
    })
    .await;

    h.fake.set_node_state(
        "soberano.channel.mix",
        "error: start node error -22: Argumento inválido",
    );
    let status = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "alsa_output.test.analog-stereo"
            && v["degraded"] == json!(true)
    })
    .await;
    assert_eq!(
        status["default_sink"]["node_name"],
        "alsa_output.test.analog-stereo"
    );

    // Once the node is recreated and routed again, channel-default mode resumes.
    let _ = wait_for(&h.socket, "status.get", json!({}), |v| {
        v["default_sink"]["node_name"] == "soberano.channel.mix"
            && v["degraded"] == json!(false)
            && channel(v, "mix")
                .map(|c| c["routed"] == json!(true))
                .unwrap_or(false)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unrouted_channel_does_not_capture_streams_until_target_exists() {
    let scene = r#"
id = "sem_alvo"
name = "Sem alvo"
[[channels]]
id = "mix"
name = "Mix"
target = "alsa_output.usb-missing"
volume = 1.0
mute = false
[[apps]]
match_binary = "firefox"
channel = "mix"
priority = 0
enabled = true
"#;
    let h = setup_full(
        |paths| {
            fs::write(paths.scenes_dir.join("sem_alvo.toml"), scene).unwrap();
        },
        |_| {},
    )
    .await;
    ok(&h.socket, "scene.load", json!({"id": "sem_alvo"})).await;
    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["node_id"].is_u64())
            .unwrap_or(false)
    })
    .await;
    let ch = channel(&list, "mix").unwrap();
    assert_eq!(ch["routed"], json!(false));
    assert_eq!(ch["resolved_target"], Value::Null);

    // The stream must stay on hardware while the channel has no hardware target link.
    let ff = h.fake.push_output_stream("Firefox", Some("firefox"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let streams = ok(&h.socket, "streams.list", json!({})).await;
    let stream = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(ff))
        .unwrap();
    assert_eq!(stream["channel"], Value::Null);
    assert_eq!(stream["target_node"], Value::Null);

    // Pointing the channel at an existing sink makes it usable and the rule applies.
    ok(
        &h.socket,
        "channel.set_target",
        json!({"id": "mix", "target": "auto"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(ff) && s["channel"] == "mix")
            })
            .unwrap_or(false)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restored_target_object_to_unrouted_channel_falls_back_and_clears_both() {
    // Covers WirePlumber's persisted stream-properties restore path: it writes
    // target.object (object.serial), which takes precedence over target.node and used
    // to keep apps pinned to a virtual channel that is not routed to hardware.
    let scene = r#"
id = "restaurado"
name = "Restaurado"
[[channels]]
id = "mix"
name = "Mix"
target = "alsa_output.usb-missing"
volume = 1.0
mute = false
[[apps]]
match_name = "Discord"
channel = "mix"
priority = 0
enabled = true
"#;
    let h = setup_full(
        |paths| {
            fs::write(paths.scenes_dir.join("restaurado.toml"), scene).unwrap();
        },
        |_| {},
    )
    .await;
    ok(&h.socket, "scene.load", json!({"id": "restaurado"})).await;
    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["node_id"].is_u64())
            .unwrap_or(false)
    })
    .await;
    let mix = channel(&list, "mix").unwrap();
    assert_eq!(mix["routed"], json!(false));
    let mix_id = mix["node_id"].as_u64().unwrap() as u32;
    assert_ne!(mix_id, 50);

    let discord = h.fake.push_output_stream("Discord", Some("discord"));
    h.fake.simulate_restored_target_object(discord, mix_id);

    let streams = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter().any(|s| {
                    s["id"] == json!(discord)
                        && s["channel"].is_null()
                        && s["target_node"].is_null()
                })
            })
            .unwrap_or(false)
    })
    .await;
    assert!(streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == json!(discord)));
    let snap = h.fake.snapshot().await.unwrap();
    let links: Vec<_> = snap
        .links
        .iter()
        .filter(|l| l.output_node == discord)
        .collect();
    assert!(!links.is_empty());
    assert!(links.iter().all(|l| l.input_node == 50));
    assert!(!snap.metadata_targets.contains_key(&discord));
    assert!(!snap.metadata_object_targets.contains_key(&discord));

    // Once the channel is routed again, the scene rule re-applies cleanly.
    ok(
        &h.socket,
        "channel.set_target",
        json!({"id": "mix", "target": "auto"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(discord) && s["channel"] == "mix")
            })
            .unwrap_or(false)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_usb_target_survives_numeric_suffix_renumbering() {
    let scene = r#"
id = "usb_renum"
name = "USB Renum"
[[channels]]
id = "mix"
name = "Principal"
target = "alsa_output.usb-Jieli_Captain_400-00.analog-stereo.99"
volume = 1.0
mute = false
"#;
    let h = setup_full(
        |paths| {
            fs::write(paths.scenes_dir.join("usb_renum.toml"), scene).unwrap();
        },
        |fake| {
            // Replugged USB headset arrives without the old `.99` suffix.
            fake.add_physical_sink(
                "alsa_output.usb-Jieli_Captain_400-00.analog-stereo",
                "Captain 400 USB",
                900,
            );
        },
    )
    .await;
    ok(&h.socket, "scene.load", json!({"id": "usb_renum"})).await;
    let list = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let mix = channel(&list, "mix").unwrap();
    assert_eq!(
        mix["resolved_target"],
        json!("alsa_output.usb-Jieli_Captain_400-00.analog-stereo")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multi_stream_app_assign_and_unassign_moves_all_sibling_streams() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let s1 = h.fake.push_output_stream("Smite 2", None);
    let s2 = h.fake.push_output_stream("Smite 2", None);

    let assigned = ok(
        &h.socket,
        "app.assign",
        json!({"stream_id": s1, "channel": "mix"}),
    )
    .await;
    assert_eq!(assigned["channel_routed"], json!(true));
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter().any(|s| s["id"] == json!(s1) && s["channel"] == "mix")
                    && a.iter().any(|s| s["id"] == json!(s2) && s["channel"] == "mix")
            })
            .unwrap_or(false)
    })
    .await;

    // Unassigning via stream_id moves BOTH sibling streams off the virtual channel and
    // clears their metadata targets cleanly.
    ok(&h.socket, "app.unassign", json!({"stream_id": s1})).await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|s| s["id"] == json!(s1) && s["channel"].is_null())
                    && a.iter()
                        .any(|s| s["id"] == json!(s2) && s["channel"].is_null())
            })
            .unwrap_or(false)
    })
    .await;
    let snap = h.fake.snapshot().await.unwrap();
    assert!(!snap.metadata_targets.contains_key(&s1));
    assert!(!snap.metadata_targets.contains_key(&s2));
    assert!(!snap.metadata_object_targets.contains_key(&s1));
    assert!(!snap.metadata_object_targets.contains_key(&s2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_remove_rescues_streams_and_clears_overrides_and_metadata() {
    let h = setup().await;
    ok(
        &h.socket,
        "channel.create",
        json!({"id": "jogos", "name": "Jogos"}),
    )
    .await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "jogos")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let game = h.fake.push_output_stream("Game", Some("wine64-preloader"));
    ok(
        &h.socket,
        "app.override",
        json!({"stream_id": game, "channel": "jogos"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(game) && s["channel"] == "jogos"))
            .unwrap_or(false)
    })
    .await;

    ok(&h.socket, "channel.remove", json!({"id": "jogos"})).await;
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert_eq!(status["overrides"].as_object().unwrap().len(), 0);
    let snap = h.fake.snapshot().await.unwrap();
    assert!(!snap.metadata_targets.contains_key(&game));
    assert!(!snap.metadata_object_targets.contains_key(&game));
    assert!(snap
        .links
        .iter()
        .filter(|l| l.output_node == game)
        .all(|l| l.input_node == 50));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_rescues_streams_and_clears_all_virtual_metadata() {
    let h = setup().await;
    let _ = wait_for(&h.socket, "channel.list", json!({}), |v| {
        channel(v, "mix")
            .map(|c| c["routed"] == json!(true))
            .unwrap_or(false)
    })
    .await;
    let game = h.fake.push_output_stream("Discord", Some("discord"));
    ok(
        &h.socket,
        "app.assign",
        json!({"stream_id": game, "channel": "mix"}),
    )
    .await;
    let _ = wait_for(&h.socket, "streams.list", json!({}), |v| {
        v["streams"]
            .as_array()
            .map(|a| a.iter().any(|s| s["id"] == json!(game) && s["channel"] == "mix"))
            .unwrap_or(false)
    })
    .await;

    // Trigger clean shutdown and assert WirePlumber target metadata was wiped before exit.
    let _ = h.shutdown.send(true);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let snap = h.fake.snapshot().await.unwrap();
    assert!(!snap.metadata_targets.contains_key(&game));
    assert!(!snap.metadata_object_targets.contains_key(&game));
    assert!(snap.nodes.iter().all(|n| !n.is_channel() && !n.is_mic()));
    let _ = &h.coord_handle;
    let _ = &h.ipc_handle;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn autosave_scene_persists_channel_and_rule_edits_to_disk() {
    let h = setup_full(
        |paths| {
            fs::write(
                &paths.config_file,
                "[general]\nautosave_scene = true\n",
            )
            .unwrap();
        },
        |_| {},
    )
    .await;
    ok(
        &h.socket,
        "channel.create",
        json!({"id": "voz", "name": "Voz"}),
    )
    .await;
    let status = ok(&h.socket, "status.get", json!({})).await;
    assert_eq!(status["scene_dirty"], json!(false));
    let saved_toml = fs::read_to_string(h.paths.scenes_dir.join("default.toml")).unwrap();
    assert!(
        saved_toml.contains("id = \"voz\""),
        "autosave_scene=true must persist created channel to default.toml: {saved_toml}"
    );
}
