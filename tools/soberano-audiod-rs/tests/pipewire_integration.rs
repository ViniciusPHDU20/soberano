// language: Rust, file: tests/pipewire_integration.rs, target: soberano-audiod-rs
// Real PipeWire integration test. Marked #[ignore] because it needs a running PipeWire
// session (use scripts/pw-isolated-test.sh to spawn a private one; never point it at the
// operator's live session for destructive checks).

use soberano_audiod::backend::pipewire::PipeWireBackend;
use soberano_audiod::backend::{AudioBackend, ChannelSpec, MicSpec};
use std::fs::File;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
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
    assert!(
        snap.pw_version.is_some(),
        "PipeWire core version not received"
    );
    println!("PipeWire version: {:?}", snap.pw_version);
    let sink = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            s.nodes
                .iter()
                .find(|n| n.node_name == "test.hw.sink" && n.is_sink() && !n.is_channel())
                .or_else(|| s.nodes.iter().find(|n| n.is_sink() && !n.is_channel()))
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
    assert_eq!(
        ch_node.factory_name.as_deref(),
        Some("support.null-audio-sink")
    );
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
    println!(
        "route links: {:?}",
        links
            .iter()
            .map(|l| (l.id, l.state.clone()))
            .collect::<Vec<_>>()
    );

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

/// Canonical 16-bit PCM stereo WAV with a 1 kHz sine on both channels.
fn write_tone_wav(path: &std::path::Path, rate: u32, seconds: f32, amp: f32) {
    let frames = (rate as f32 * seconds) as u32;
    let data_len = frames * 2 * 2;
    let mut f = File::create(path).expect("create tone wav");
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + data_len).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
    f.write_all(&2u16.to_le_bytes()).unwrap(); // stereo
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * 4).to_le_bytes()).unwrap();
    f.write_all(&4u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&data_len.to_le_bytes()).unwrap();
    for i in 0..frames {
        let v = (amp * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate as f32).sin()) as i16;
        let b = v.to_le_bytes();
        f.write_all(&b).unwrap();
        f.write_all(&b).unwrap();
    }
}

/// Interleaved 16-bit samples from the WAV `data` chunk (header-size agnostic).
fn wav_samples(path: &std::path::Path) -> Option<Vec<i16>> {
    let mut raw = Vec::new();
    File::open(path).ok()?.read_to_end(&mut raw).ok()?;
    if raw.len() < 12 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= raw.len() {
        let id = &raw[pos..pos + 4];
        let size = u32::from_le_bytes(raw[pos + 4..pos + 8].try_into().ok()?) as usize;
        let start = pos + 8;
        let end = (start + size).min(raw.len());
        if id == b"data" {
            let (chunks, _) = raw[start..end].as_chunks::<2>();
            return Some(chunks.iter().map(|c| i16::from_le_bytes(*c)).collect());
        }
        pos = start + size + (size & 1);
    }
    None
}

/// (peak, rms, frames) for interleaved stereo samples.
fn stats_of(samples: &[i16]) -> (i32, f64, usize) {
    let peak = samples.iter().map(|s| (*s as i32).abs()).max().unwrap_or(0);
    let rms = if samples.is_empty() {
        0.0
    } else {
        (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    };
    (peak, rms, samples.len() / 2)
}

/// (peak, rms, frames) from a 16-bit PCM WAV.
fn wav_stats(path: &std::path::Path) -> Option<(i32, f64, usize)> {
    Some(stats_of(&wav_samples(path)?))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a running PipeWire instance (use scripts/pw-isolated-test.sh)"]
async fn pipewire_virtual_mic_links_transport_volume_mute_and_destroy() {
    let (backend, _events) = PipeWireBackend::spawn().await.expect("connect PipeWire");
    let sink = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            s.nodes
                .iter()
                .find(|n| n.node_name == "test.hw.sink" && n.is_sink() && !n.is_channel())
                .or_else(|| s.nodes.iter().find(|n| n.is_sink() && !n.is_channel()))
                .cloned()
        },
        Duration::from_secs(5),
        "test sink in the graph",
    )
    .await;
    println!("mic test sink: {} (id {})", sink.node_name, sink.id);

    backend
        .create_mic(MicSpec {
            id: "it".to_string(),
            name: "Integration Mic".to_string(),
            volume: 0.8,
            mute: false,
            sample_rate: 48_000,
        })
        .await
        .expect("create mic");

    let mic_node = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.mic_node("it")?.clone();
            let ins = s.ports_of(n.id).filter(|p| p.direction == "in").count();
            let outs = s
                .ports_of(n.id)
                .filter(|p| p.direction == "out" && p.is_monitor)
                .count();
            (ins >= 2 && outs >= 2).then_some(n)
        },
        Duration::from_secs(5),
        "virtual mic node + ports",
    )
    .await;
    println!("mic node id={} name={}", mic_node.id, mic_node.node_name);
    assert_eq!(mic_node.media_class, "Audio/Source/Virtual");
    assert_eq!(
        mic_node.factory_name.as_deref(),
        Some("support.null-audio-sink")
    );
    assert!(mic_node.is_virtual, "node.virtual should be true");

    backend.set_volume(mic_node.id, 0.8).await.unwrap();
    backend.set_mute(mic_node.id, false).await.unwrap();
    let _mic_node = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.node(mic_node.id)?.clone();
            ((n.volume - 0.8).abs() < 0.02 && !n.mute).then_some(n)
        },
        Duration::from_secs(5),
        "mic volume 0.8",
    )
    .await;

    // Feed the virtual mic inputs from the test sink monitor (stands in for the physical
    // source in this isolated session; the coordinator links real sources the same way).
    let snap = backend.snapshot().await.unwrap();
    let outs: Vec<_> = snap
        .ports_of(sink.id)
        .filter(|p| p.direction == "out" && p.is_monitor)
        .cloned()
        .collect();
    let ins: Vec<_> = snap
        .ports_of(mic_node.id)
        .filter(|p| p.direction == "in")
        .cloned()
        .collect();
    assert!(outs.len() >= 2 && ins.len() >= 2);
    for out in &outs {
        let inp = ins
            .iter()
            .find(|p| p.channel == out.channel)
            .expect("matching input channel");
        backend
            .create_link(out.id, inp.id)
            .await
            .unwrap_or_else(|e| panic!("create mic link {} -> {}: {e}", out.id, inp.id));
    }
    let links = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let l: Vec<_> = s
                .links
                .iter()
                .filter(|l| l.output_node == sink.id && l.input_node == mic_node.id)
                .cloned()
                .collect();
            (l.len() >= 2).then_some(l)
        },
        Duration::from_secs(5),
        "sink monitor -> virtual mic links",
    )
    .await;
    println!(
        "mic links: {:?}",
        links
            .iter()
            .map(|l| (l.id, l.state.clone()))
            .collect::<Vec<_>>()
    );

    let dir = std::env::temp_dir().join(format!("soberano-mic-it-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tone = dir.join("tone.wav");
    // Long tone + generous startup margin: PipeWire/WirePlumber can take ~1s to wire
    // pw-play/pw-record streams in a cold isolated session.
    write_tone_wav(&tone, 48_000, 6.0, 12_000.0);

    // Play the tone into the test sink and record from the virtual mic.
    let cap = dir.join("cap.wav");
    let _ = std::fs::remove_file(&cap);
    let mut play = Command::new("pw-play")
        .arg(format!("--target={}", sink.node_name))
        .arg(&tone)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pw-play");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let _ = Command::new("timeout")
        .arg("2.5")
        .arg("pw-record")
        .arg(format!("--target={}", mic_node.node_name))
        .args(["--format=s16", "--rate=48000", "--channels=2"])
        .arg(&cap)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run pw-record");
    let _ = play.wait();
    let (peak, rms, frames) = wav_stats(&cap).expect("captured wav");
    println!("virtual mic capture: frames={frames} peak={peak} rms={rms:.1}");
    assert!(frames > 0, "pw-record captured no frames");
    assert!(
        peak > 1000,
        "expected audible tone through virtual mic, peak={peak}"
    );
    assert!(
        rms > 200.0,
        "expected non-silent rms through virtual mic, rms={rms:.1}"
    );

    // A second source (a channel monitor) can be mixed into the same mic input ports:
    // PipeWire sums multiple links into one input port. Play a tone into the channel only.
    backend
        .create_channel(ChannelSpec {
            id: "auxmix".to_string(),
            name: "Aux Mix".to_string(),
            volume: 1.0,
            mute: false,
            sample_rate: 48_000,
        })
        .await
        .expect("create aux channel");
    let aux = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.channel_node("auxmix")?.clone();
            let outs = s
                .ports_of(n.id)
                .filter(|p| p.direction == "out" && p.is_monitor)
                .count();
            (outs >= 2).then_some(n)
        },
        Duration::from_secs(5),
        "aux channel node + monitor ports",
    )
    .await;
    let snap = backend.snapshot().await.unwrap();
    let aux_outs: Vec<_> = snap
        .ports_of(aux.id)
        .filter(|p| p.direction == "out" && p.is_monitor)
        .cloned()
        .collect();
    let mic_ins: Vec<_> = snap
        .ports_of(mic_node.id)
        .filter(|p| p.direction == "in")
        .cloned()
        .collect();
    for out in &aux_outs {
        let inp = mic_ins
            .iter()
            .find(|p| p.channel == out.channel)
            .expect("matching mic input channel");
        backend
            .create_link(out.id, inp.id)
            .await
            .unwrap_or_else(|e| panic!("create aux mix link {} -> {}: {e}", out.id, inp.id));
    }
    wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s
                .links
                .iter()
                .filter(|l| l.output_node == aux.id && l.input_node == mic_node.id)
                .count();
            (n >= 2).then_some(())
        },
        Duration::from_secs(5),
        "aux channel monitor -> virtual mic links",
    )
    .await;
    let cap_mix = dir.join("cap_mix.wav");
    let _ = std::fs::remove_file(&cap_mix);
    let mut play_mix = Command::new("pw-play")
        .arg(format!("--target={}", aux.node_name))
        .arg(&tone)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pw-play aux");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let _ = Command::new("timeout")
        .arg("2.5")
        .arg("pw-record")
        .arg(format!("--target={}", mic_node.node_name))
        .args(["--format=s16", "--rate=48000", "--channels=2"])
        .arg(&cap_mix)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run pw-record aux mix");
    let _ = play_mix.wait();
    let (peak_mix, rms_mix, frames_mix) = wav_stats(&cap_mix).expect("captured mix wav");
    println!("virtual mic mix capture: frames={frames_mix} peak={peak_mix} rms={rms_mix:.1}");
    assert!(frames_mix > 0, "pw-record captured no frames in mix test");
    assert!(
        peak_mix > 1000 && rms_mix > 200.0,
        "expected channel monitor mixed into virtual mic, peak={peak_mix} rms={rms_mix:.1}"
    );
    backend
        .destroy_channel("soberano.channel.auxmix")
        .await
        .expect("destroy aux channel");
    wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            if s.channel_node("auxmix").is_none()
                && !s.links.iter().any(|l| l.output_node == aux.id)
            {
                Some(())
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "aux channel removal",
    )
    .await;

    // Mute must silence the capture outputs (monitor.channel-volumes=true).
    backend.set_mute(mic_node.id, true).await.unwrap();
    let _ = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.node(mic_node.id)?.clone();
            n.mute.then_some(n)
        },
        Duration::from_secs(5),
        "mic mute true",
    )
    .await;
    // Let any buffered tail of the first tone drain before measuring the muted capture.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let cap_mute = dir.join("cap_mute.wav");
    let _ = std::fs::remove_file(&cap_mute);
    let mut play2 = Command::new("pw-play")
        .arg(format!("--target={}", sink.node_name))
        .arg(&tone)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pw-play");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let _ = Command::new("timeout")
        .arg("2")
        .arg("pw-record")
        .arg(format!("--target={}", mic_node.node_name))
        .args(["--format=s16", "--rate=48000", "--channels=2"])
        .arg(&cap_mute)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run pw-record muted");
    let _ = play2.wait();
    let mute_samples = wav_samples(&cap_mute).expect("captured muted wav");
    let (peak_all, rms_all, frames_mute) = stats_of(&mute_samples);
    // Skip the first 250 ms: the capture stream can carry a short graph-transition
    // transient when pw-record connects; steady state is what proves the mute.
    let skip = (48_000 / 4) * 2;
    let trimmed = if mute_samples.len() > skip {
        &mute_samples[skip..]
    } else {
        &mute_samples[..]
    };
    let (peak_mute, rms_mute, _) = stats_of(trimmed);
    println!(
        "virtual mic muted capture: frames={frames_mute} full(peak={peak_all} rms={rms_all:.1}) steady(peak={peak_mute} rms={rms_mute:.1})"
    );
    assert!(
        peak_mute < 200 && rms_mute < 50.0 && rms_mute * 10.0 < rms,
        "muted virtual mic should silence output: peak={peak_mute} rms={rms_mute:.1} (unmuted rms={rms:.1})"
    );

    backend
        .destroy_mic("soberano.mic.it")
        .await
        .expect("destroy mic");
    wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            if s.mic_node("it").is_none() && !s.links.iter().any(|l| l.input_node == mic_node.id) {
                Some(())
            } else {
                None
            }
        },
        Duration::from_secs(5),
        "virtual mic removal",
    )
    .await;
    println!("virtual mic removed cleanly");
    let _ = std::fs::remove_dir_all(&dir);
    backend.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a running PipeWire instance (use scripts/pw-isolated-test.sh)"]
async fn pipewire_move_and_clear_stream_target_updates_both_metadata_keys() {
    let (backend, _events) = PipeWireBackend::spawn().await.expect("connect PipeWire");
    let _sink = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            s.nodes
                .iter()
                .find(|n| n.node_name == "test.hw.sink" && n.is_sink() && !n.is_channel())
                .or_else(|| s.nodes.iter().find(|n| n.is_sink() && !n.is_channel()))
                .cloned()
        },
        Duration::from_secs(5),
        "physical/null sink in the graph",
    )
    .await;
    backend
        .create_channel(ChannelSpec {
            id: "meta".to_string(),
            name: "Meta Target".to_string(),
            volume: 1.0,
            mute: false,
            sample_rate: 48_000,
        })
        .await
        .expect("create channel");
    let ch = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let n = s.channel_node("meta")?.clone();
            (s.ports_of(n.id).filter(|p| p.direction == "out").count() >= 2).then_some(n)
        },
        Duration::from_secs(5),
        "channel node + monitor ports",
    )
    .await;

    let dir = std::env::temp_dir().join(format!("soberano-meta-it-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tone = dir.join("tone.wav");
    write_tone_wav(&tone, 48_000, 6.0, 8_000.0);
    let mut play = Command::new("pw-play")
        .args(["-P", "application.name=TestMeta"])
        .arg(&tone)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pw-play");
    let stream = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            s.nodes
                .iter()
                .find(|n| n.is_output_stream() && n.app_name.as_deref() == Some("TestMeta"))
                .cloned()
        },
        Duration::from_secs(5),
        "pw-play stream",
    )
    .await;

    // move_stream sets target.object (serial) + target.node (id); target.object must win.
    backend
        .move_stream(stream.id, ch.id)
        .await
        .expect("move stream");
    let snap = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            let has_object = s.metadata_object_targets.contains_key(&stream.id);
            let has_node = s.metadata_targets.contains_key(&stream.id);
            let linked = s
                .links
                .iter()
                .any(|l| l.output_node == stream.id && l.input_node == ch.id);
            (has_object && has_node && linked && s.metadata_target_node(stream.id) == Some(ch.id))
                .then_some(s)
        },
        Duration::from_secs(5),
        "stream moved via target.object + target.node",
    )
    .await;
    let serial = snap
        .nodes
        .iter()
        .find(|n| n.id == ch.id)
        .unwrap()
        .serial
        .to_string();
    assert_eq!(
        snap.metadata_object_targets.get(&stream.id),
        Some(&serial),
        "target.object must carry the channel's object.serial"
    );
    assert_eq!(
        snap.metadata_targets.get(&stream.id),
        Some(&ch.id.to_string()),
        "target.node must carry the channel's node id"
    );

    // clear_stream_target clears both keys, so WirePlumber stops persisting the route
    // and target.object cannot keep overriding target.node.
    backend
        .clear_stream_target(stream.id)
        .await
        .expect("clear target");
    let _ = wait_for(
        || async {
            let s = backend.snapshot().await.ok()?;
            (!s.metadata_object_targets.contains_key(&stream.id)
                && !s.metadata_targets.contains_key(&stream.id))
            .then_some(())
        },
        Duration::from_secs(5),
        "both stream target keys cleared",
    )
    .await;

    let _ = play.kill();
    let _ = play.wait();
    backend
        .destroy_channel("soberano.channel.meta")
        .await
        .expect("destroy channel");
    let _ = std::fs::remove_dir_all(&dir);
    backend.shutdown().await.unwrap();
}
