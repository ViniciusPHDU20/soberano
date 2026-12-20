// language: Rust, file: tests/pipewire_integration.rs, target: soberano-audiod-rs
// Real PipeWire integration test. Marked #[ignore] because it needs a running PipeWire
// session (use scripts/pw-isolated-test.sh to spawn a private one; never point it at the
// operator's live session for destructive checks).

use soberano_audiod::backend::pipewire::PipeWireBackend;
use soberano_audiod::backend::{AudioBackend, ChannelSpec};
use std::time::Duration;

async fn wait_for<F, Fut, T>(mut f: F, timeout: Duration, what: &str) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(v) = f().await {
            return v;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("timeout waiting for {what}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a running PipeWire instance (use scripts/pw-isolated-test.sh)"]
async fn pipewire_channel_route_volume_mute_and_destroy() {
    let (backend, _events) = PipeWireBackend::spawn().await.expect("connect PipeWire");
    let snap = backend.snapshot().await.expect("snapshot");
    assert!(snap.pw_version.is_some(), "PipeWire core version not received");
    println!("PipeWire version: {:?}", snap.pw_version);
    let sink = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            s.nodes
                .iter()
                .find(|n| n.is_sink() && !n.is_channel())
                .cloned()
        },
        Duration::from_secs(5),
        "physical/null sink in the graph",
    )
    .await;
    println!("target sink: {} (id {})", sink.node_name, sink.id);

    backend
        .create_channel(ChannelSpec {
            id: "it".to_string(),
            name: "Integration Test".to_string(),
            volume: 0.8,
            mute: false,
            sample_rate: 48_000,
        })
        .await
        .expect("create channel");

    let ch_node = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.channel_node("it")?.clone();
            let outs = s
                .ports_of(n.id)
                .filter(|p| p.direction == "out" && p.is_monitor)
                .count();
            let ins = s
                .ports_of(sink.id)
                .filter(|p| p.direction == "in" && !p.is_monitor)
                .count();
            if outs >= 2 && ins >= 2 {
                Some(n)
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "channel node + ports",
    )
    .await;
    println!("channel node id={} name={}", ch_node.id, ch_node.node_name);
    assert!(ch_node.is_virtual, "node.virtual should be true");
    assert_eq!(ch_node.factory_name.as_deref(), Some("support.null-audio-sink"));
    // The backend attempts the spec volume on creation, but WirePlumber can reset a brand-new
    // node to 100%; in production the coordinator re-applies the scene value. Here we set it
    // explicitly and verify the Props round-trip.
    backend.set_volume(ch_node.id, 0.8).await.unwrap();
    backend.set_mute(ch_node.id, false).await.unwrap();
    let ch_node = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.node(ch_node.id)?.clone();
            if (n.volume - 0.8).abs() < 0.02 && !n.mute {
                Some(n)
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "channel volume 0.8",
    )
    .await;
    println!("initial volume: {}", ch_node.volume);

    // Create the two route links (monitor_FL/FR -> playback_FL/FR).
    let snap = backend.snapshot().await.unwrap();
    let outs: Vec<_> = snap
        .ports_of(ch_node.id)
        .filter(|p| p.direction == "out")
        .cloned()
        .collect();
    let ins: Vec<_> = snap
        .ports_of(sink.id)
        .filter(|p| p.direction == "in" && !p.is_monitor)
        .cloned()
        .collect();
    for out in &outs {
        let inp = ins
            .iter()
            .find(|p| p.channel == out.channel)
            .expect("matching channel port");
        backend
            .create_link(out.id, inp.id)
            .await
            .unwrap_or_else(|e| panic!("create link {} -> {}: {e}", out.id, inp.id));
    }
    let links = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let ch_links: Vec<_> = s
                .links
                .iter()
                .filter(|l| l.output_node == ch_node.id && l.input_node == sink.id)
                .cloned()
                .collect();
            if ch_links.len() >= 2 {
                Some(ch_links)
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "route links",
    )
    .await;
    println!("route links: {:?}", links.iter().map(|l| (l.id, l.state.clone())).collect::<Vec<_>>());

    // Volume/mute via SPA Props round-trips through the server and back into the snapshot.
    backend.set_volume(ch_node.id, 0.5).await.unwrap();
    backend.set_mute(ch_node.id, true).await.unwrap();
    let node = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.node(ch_node.id)?.clone();
            if (n.volume - 0.5).abs() < 0.02 && n.mute {
                Some(n)
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "volume/mute props",
    )
    .await;
    println!("after set: volume={} mute={}", node.volume, node.mute);

    // Destroy the channel: node and its route links disappear.
    backend
        .destroy_channel("soberano.channel.it")
        .await
        .expect("destroy channel");
    wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            if s.channel_node("it").is_none()
                && !s.links.iter().any(|l| l.output_node == ch_node.id)
            {
                Some(())
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "channel removal",
    )
    .await;
    println!("channel removed cleanly");
    backend.shutdown().await.unwrap();
}
