// language: Rust, file: src/cli.rs, target: soberano-audiod-rs
// clap surface + command execution: daemon, gui and every JSON-RPC control command.
// Read commands accept `--json`; volume args accept `80`, `80%` or `0.8` (wpctl-style ratio).

use crate::backend::pipewire::PipeWireBackend;
use crate::backend::{AudioBackend, BackendEvent};
use crate::coordinator::Coordinator;
use crate::ipc;
use crate::model::{format_percent, parse_on_off, parse_volume_arg};
use crate::store::Paths;
use anyhow::{anyhow, bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, watch};

#[derive(Parser, Debug)]
#[command(
    name = "soberano-audiod-rs",
    version,
    about = "Soberano native audio manager — PipeWire control plane, CLI and GTK4 UI"
)]
pub struct Cli {
    /// Override the daemon Unix socket path
    #[arg(long, global = true)]
    pub socket: Option<PathBuf>,
    /// Emit JSON output
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run the audio daemon (used by systemd)
    Daemon(DaemonArgs),
    /// Open the GTK4 audio manager window
    Gui,
    /// Show daemon status, active scene, channels and apps
    Status,
    /// List sinks, virtual channels and sources
    Devices,
    /// List live application streams
    Apps,
    /// Manage virtual output channels
    Channel {
        #[command(subcommand)]
        cmd: ChannelCmd,
    },
    /// Manage virtual microphone sources
    #[command(alias = "microphone")]
    Mic {
        #[command(subcommand)]
        cmd: MicCmd,
    },
    /// Manage automatic device profiles (default sink/source -> scene)
    Profile {
        #[command(subcommand)]
        cmd: ProfileCmd,
    },
    /// Route and control application streams
    App {
        #[command(subcommand)]
        cmd: AppCmd,
    },
    /// Set the default sink or source
    Default {
        #[command(subcommand)]
        cmd: DefaultCmd,
    },
    /// Manage TOML scenes
    Scene {
        #[command(subcommand)]
        cmd: SceneCmd,
    },
    /// Follow daemon state.changed events
    Watch,
}

#[derive(Args, Debug)]
pub struct DaemonArgs {
    /// Use the in-memory FakeBackend instead of PipeWire (tests/demo)
    #[arg(long)]
    pub fake: bool,
    /// Override config dir (default $XDG_CONFIG_HOME/soberano/audio)
    #[arg(long)]
    pub config_dir: Option<PathBuf>,
    /// Override state dir (default $XDG_STATE_HOME/soberano/audio)
    #[arg(long)]
    pub state_dir: Option<PathBuf>,
    /// Override runtime dir (default $XDG_RUNTIME_DIR)
    #[arg(long)]
    pub runtime_dir: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum ChannelCmd {
    /// List channels in the active scene
    List,
    /// Create a virtual channel
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "auto")]
        target: String,
        #[arg(long, default_value = "100")]
        volume: String,
        #[arg(long)]
        mute: bool,
    },
    /// Update name/target/volume/mute of a channel
    Update {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        volume: Option<String>,
        /// on|off
        #[arg(long)]
        mute: Option<String>,
    },
    /// Remove a channel (and rules pointing to it)
    Remove { id: String },
    /// Set channel volume (80, 80% or 0.8; max 150%)
    SetVolume { id: String, volume: String },
    /// Set channel mute (on|off|toggle)
    SetMute { id: String, mode: String },
    /// Route a channel to a sink node.name or `auto`
    SetTarget { id: String, target: String },
}

#[derive(Subcommand, Debug)]
pub enum AppCmd {
    /// Assign an app (binary/name glob or --stream <id>) to a channel
    Assign {
        app: String,
        channel: String,
        /// Treat `app` as a live stream node id
        #[arg(long)]
        stream: bool,
        /// Rule priority (higher wins; ties keep scene order)
        #[arg(long)]
        priority: Option<i32>,
    },
    /// Pin an app to a channel (or `default`) with a persistent manual override
    Override {
        app: String,
        /// Channel id or `default` to return the app to the hardware default
        channel: String,
        /// Treat `app` as a live stream node id
        #[arg(long)]
        stream: bool,
    },
    /// Remove a persistent manual override for an app
    ClearOverride {
        app: Option<String>,
        /// Live stream node id
        #[arg(long)]
        stream: Option<u32>,
    },
    /// Remove an app rule and send the stream back to the default sink
    Unassign {
        app: Option<String>,
        /// Live stream node id
        #[arg(long)]
        stream: Option<u32>,
    },
    /// Set live stream volume (80, 80% or 0.8; max 150%)
    SetVolume { stream_id: u32, volume: String },
    /// Set live stream mute (on|off|toggle)
    SetMute { stream_id: u32, mode: String },
}

#[derive(Subcommand, Debug)]
pub enum MicCmd {
    /// List virtual microphones in the active scene
    List,
    /// Create a virtual microphone source
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
        /// Physical source node.name, channel id/node.name, or `auto`
        #[arg(long, default_value = "auto")]
        source: String,
        /// Extra source mixed into the mic (physical source or channel); repeatable
        #[arg(long = "mix")]
        mix: Vec<String>,
        #[arg(long, default_value = "100")]
        volume: String,
        #[arg(long)]
        mute: bool,
    },
    /// Update name/source/mix/volume/mute of a virtual microphone
    Update {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        source: Option<String>,
        /// Replace the mix list with these sources (comma-separated or repeated)
        #[arg(long = "mix", value_delimiter = ',')]
        mix: Vec<String>,
        /// Clear all extra mix sources
        #[arg(long)]
        clear_mix: bool,
        #[arg(long)]
        volume: Option<String>,
        /// on|off
        #[arg(long)]
        mute: Option<String>,
    },
    /// Remove a virtual microphone
    Remove { id: String },
    /// Set virtual microphone volume (80, 80% or 0.8; max 150%)
    SetVolume { id: String, volume: String },
    /// Set virtual microphone mute (on|off|toggle)
    SetMute { id: String, mode: String },
    /// Route the virtual microphone from a physical source node.name or `auto`
    SetSource { id: String, source: String },
}

#[derive(Subcommand, Debug)]
pub enum ProfileCmd {
    /// List automatic profiles and whether each matches the current default pair
    List,
    /// Add an automatic profile (sink/source are case-insensitive globs)
    Add {
        scene: String,
        #[arg(long)]
        sink: Option<String>,
        #[arg(long)]
        source: Option<String>,
        #[arg(long, default_value_t = 0)]
        priority: i32,
    },
    /// Remove an automatic profile by index (see `profile list`)
    Remove { index: u32 },
}

#[derive(Subcommand, Debug)]
pub enum DefaultCmd {
    /// Set the default output sink (node.name or channel node.name)
    SetSink { name: String },
    /// Set the default input source (node.name)
    SetSource { name: String },
}

#[derive(Subcommand, Debug)]
pub enum SceneCmd {
    /// List scenes on disk
    List,
    /// Load a scene and apply it to PipeWire
    Load { id: String },
    /// Save the active scene (optionally under a new id/name)
    Save {
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    /// Delete a non-active scene
    Delete { id: String },
    /// Duplicate a scene under a new id
    Duplicate {
        id: String,
        new_id: String,
        #[arg(long)]
        name: Option<String>,
    },
}

/// Explicit socket override from `--socket` or `SOBERANO_AUDIOD_SOCKET`, if any.
pub fn explicit_socket(cli_socket: &Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = cli_socket {
        return Some(p.clone());
    }
    if let Ok(p) = std::env::var("SOBERANO_AUDIOD_SOCKET") {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    None
}

pub fn resolve_socket(cli_socket: &Option<PathBuf>) -> PathBuf {
    explicit_socket(cli_socket).unwrap_or_else(ipc::socket_path_from_env)
}

pub async fn run(cli: Cli) -> Result<()> {
    let explicit = explicit_socket(&cli.socket);
    let socket = explicit.clone().unwrap_or_else(ipc::socket_path_from_env);
    let json_mode = cli.json;
    match cli.command {
        Some(Command::Gui) => {
            #[cfg(feature = "gui")]
            {
                crate::gui::run(socket)?;
                Ok(())
            }
            #[cfg(not(feature = "gui"))]
            {
                let _ = socket;
                bail!("este binário foi compilado sem a feature `gui`")
            }
        }
        other => run_command(other, socket, explicit, json_mode).await,
    }
}

/// Entry point for the headless daemon/CLI binary (`soberano-audiod`): it never references
/// the GTK GUI module, so with LTO the linker drops GTK4/GLib from this binary even if the
/// crate was compiled with the `gui` feature enabled.
pub async fn run_headless(cli: Cli) -> Result<()> {
    let explicit = explicit_socket(&cli.socket);
    let socket = explicit.clone().unwrap_or_else(ipc::socket_path_from_env);
    let json_mode = cli.json;
    if matches!(&cli.command, Some(Command::Gui)) {
        bail!("este binário é o daemon/CLI sem GUI; use `soberano-audio` para abrir a janela");
    }
    run_command(cli.command, socket, explicit, json_mode).await
}

async fn run_command(
    command: Option<Command>,
    socket: PathBuf,
    explicit: Option<PathBuf>,
    json_mode: bool,
) -> Result<()> {
    match command {
        Some(Command::Daemon(args)) => run_daemon(args, explicit).await,
        Some(Command::Gui) => bail!("GUI deve ser aberta pelo binário `soberano-audio`"),
        Some(Command::Status) => {
            let res = ipc::rpc_call(&socket, "status.get", json!({}))
                .await
                .map_err(anyhow::Error::msg)?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_status_human(&res);
            }
            Ok(())
        }
        Some(Command::Devices) => {
            let res = ipc::rpc_call(&socket, "devices.list", json!({}))
                .await
                .map_err(anyhow::Error::msg)?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_devices_human(&res);
            }
            Ok(())
        }
        Some(Command::Apps) => {
            let res = ipc::rpc_call(&socket, "streams.list", json!({}))
                .await
                .map_err(anyhow::Error::msg)?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_streams_human(&res);
            }
            Ok(())
        }
        Some(Command::Channel { cmd }) => run_channel(&socket, cmd, json_mode).await,
        Some(Command::Mic { cmd }) => run_mic(&socket, cmd, json_mode).await,
        Some(Command::Profile { cmd }) => run_profile(&socket, cmd, json_mode).await,
        Some(Command::App { cmd }) => run_app(&socket, cmd, json_mode).await,
        Some(Command::Default { cmd }) => run_default(&socket, cmd, json_mode).await,
        Some(Command::Scene { cmd }) => run_scene(&socket, cmd, json_mode).await,
        Some(Command::Watch) => run_watch(&socket, json_mode).await,
        None => {
            use clap::CommandFactory;
            let mut cmd = Cli::command();
            cmd.print_help()?;
            println!();
            Ok(())
        }
    }
}

async fn call(socket: &Path, method: &str, params: Value) -> Result<Value> {
    ipc::rpc_call(socket, method, params)
        .await
        .map_err(anyhow::Error::msg)
}

async fn run_daemon(args: DaemonArgs, socket_override: Option<PathBuf>) -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_secs()
        .init();
    let base = Paths::from_env();
    let runtime_dir = args.runtime_dir.unwrap_or_else(|| {
        base.socket_file
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(crate::store::runtime_dir_from_env)
    });
    let mut paths = Paths::with_roots(
        args.config_dir.unwrap_or(base.config_dir),
        args.state_dir.unwrap_or(base.state_dir),
        runtime_dir,
    );
    if let Some(p) = socket_override {
        paths.socket_file = p;
    }

    let (backend, event_rx): (Arc<dyn AudioBackend>, mpsc::UnboundedReceiver<BackendEvent>) =
        if args.fake {
            let fake = Arc::new(crate::backend::fake::FakeBackend::new());
            let (tx, rx) = mpsc::unbounded_channel();
            fake.set_event_sender(tx);
            (fake, rx)
        } else {
            let (pw, rx) = PipeWireBackend::spawn()
                .await
                .map_err(|e| anyhow!("{e}"))?;
            (pw, rx)
        };

    let (events_tx, _) = broadcast::channel::<Value>(256);
    let coordinator = Coordinator::new(paths.clone(), backend.clone(), events_tx.clone())
        .map_err(|e| anyhow!(e))?;
    log::info!(
        "soberano-audiod {} starting (scene {:?}, socket {})",
        env!("CARGO_PKG_VERSION"),
        coordinator.paths().config_file.display(),
        paths.socket_file.display()
    );
    let (cmd_tx, cmd_rx) = mpsc::channel(64);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let ipc_handle = ipc::spawn_ipc_server(
        &paths.socket_file,
        cmd_tx,
        events_tx.clone(),
        shutdown_rx.clone(),
    )
    .await
    .with_context(|| format!("bind socket {}", paths.socket_file.display()))?;

    let signal_shutdown = shutdown_tx.clone();
    tokio::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut sigint = match signal(SignalKind::interrupt()) {
            Ok(s) => s,
            Err(_) => return,
        };
        tokio::select! {
            _ = sigterm.recv() => log::info!("SIGTERM received"),
            _ = sigint.recv() => log::info!("SIGINT received"),
        }
        let _ = signal_shutdown.send(true);
    });

    coordinator.run(cmd_rx, event_rx, shutdown_rx).await;
    let _ = ipc_handle.await;
    Ok(())
}

async fn run_channel(socket: &Path, cmd: ChannelCmd, json_mode: bool) -> Result<()> {
    match cmd {
        ChannelCmd::List => {
            let res = call(socket, "channel.list", json!({})).await?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_channels_human(&res);
            }
        }
        ChannelCmd::Create {
            id,
            name,
            target,
            volume,
            mute,
        } => {
            let vol = parse_volume_arg(&volume).map_err(|e| anyhow!(e))?;
            let mut params = json!({ "id": id, "target": target, "volume": vol, "mute": mute });
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            let res = call(socket, "channel.create", params).await?;
            emit_mutation(json_mode, &res, || {
                format!(
                    "canal '{}' criado ({})",
                    id,
                    res.pointer("/channel/node_name").and_then(|v| v.as_str()).unwrap_or("?")
                )
            });
        }
        ChannelCmd::Update {
            id,
            name,
            target,
            volume,
            mute,
        } => {
            let mut params = json!({ "id": id });
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            if let Some(t) = target {
                params["target"] = json!(t);
            }
            if let Some(v) = volume {
                params["volume"] = json!(parse_volume_arg(&v).map_err(|e| anyhow!(e))?);
            }
            if let Some(m) = mute {
                let b = parse_on_off(&m, false).map_err(|e| anyhow!(e))?;
                params["mute"] = json!(b);
            }
            let res = call(socket, "channel.update", params).await?;
            emit_mutation(json_mode, &res, || format!("canal '{id}' atualizado"));
        }
        ChannelCmd::Remove { id } => {
            let res = call(socket, "channel.remove", json!({ "id": id })).await?;
            emit_mutation(json_mode, &res, || format!("canal '{id}' removido"));
        }
        ChannelCmd::SetVolume { id, volume } => {
            let vol = parse_volume_arg(&volume).map_err(|e| anyhow!(e))?;
            let res = call(
                socket,
                "channel.set_volume",
                json!({ "id": id, "volume": vol }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let p = res
                    .pointer("/channel/volume_percent")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(vol as f64 * 100.0);
                format!("canal '{id}' volume = {:.0}%", p)
            });
        }
        ChannelCmd::SetMute { id, mode } => {
            let res = call(
                socket,
                "channel.set_mute",
                json!({ "id": id, "mode": mode }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let m = res
                    .pointer("/channel/mute")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                format!("canal '{id}' mute = {}", if m { "on" } else { "off" })
            });
        }
        ChannelCmd::SetTarget { id, target } => {
            let res = call(
                socket,
                "channel.set_target",
                json!({ "id": id, "target": target }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let resolved = res
                    .pointer("/channel/resolved_target")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?");
                format!("canal '{id}' alvo = {target} (resolvido: {resolved})")
            });
        }
    }
    Ok(())
}

async fn run_mic(socket: &Path, cmd: MicCmd, json_mode: bool) -> Result<()> {
    match cmd {
        MicCmd::List => {
            let res = call(socket, "mic.list", json!({})).await?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_mics_human(&res);
            }
        }
        MicCmd::Create {
            id,
            name,
            source,
            mix,
            volume,
            mute,
        } => {
            let vol = parse_volume_arg(&volume).map_err(|e| anyhow!(e))?;
            let mut params = json!({ "id": id, "source": source, "volume": vol, "mute": mute });
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            if !mix.is_empty() {
                params["mix"] = json!(mix);
            }
            let res = call(socket, "mic.create", params).await?;
            emit_mutation(json_mode, &res, || {
                format!(
                    "microfone virtual '{}' criado ({})",
                    id,
                    res.pointer("/mic/node_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("?")
                )
            });
        }
        MicCmd::Update {
            id,
            name,
            source,
            mix,
            clear_mix,
            volume,
            mute,
        } => {
            let mut params = json!({ "id": id });
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            if let Some(src) = source {
                params["source"] = json!(src);
            }
            if clear_mix {
                params["mix"] = json!([]);
            } else if !mix.is_empty() {
                params["mix"] = json!(mix);
            }
            if let Some(v) = volume {
                params["volume"] = json!(parse_volume_arg(&v).map_err(|e| anyhow!(e))?);
            }
            if let Some(m) = mute {
                let b = parse_on_off(&m, false).map_err(|e| anyhow!(e))?;
                params["mute"] = json!(b);
            }
            let res = call(socket, "mic.update", params).await?;
            emit_mutation(json_mode, &res, || format!("microfone '{id}' atualizado"));
        }
        MicCmd::Remove { id } => {
            let res = call(socket, "mic.remove", json!({ "id": id })).await?;
            emit_mutation(json_mode, &res, || format!("microfone '{id}' removido"));
        }
        MicCmd::SetVolume { id, volume } => {
            let vol = parse_volume_arg(&volume).map_err(|e| anyhow!(e))?;
            let res = call(
                socket,
                "mic.set_volume",
                json!({ "id": id, "volume": vol }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let p = res
                    .pointer("/mic/volume_percent")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(vol as f64 * 100.0);
                format!("microfone '{id}' volume = {:.0}%", p)
            });
        }
        MicCmd::SetMute { id, mode } => {
            let res = call(
                socket,
                "mic.set_mute",
                json!({ "id": id, "mode": mode }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let m = res
                    .pointer("/mic/mute")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                format!("microfone '{id}' mute = {}", if m { "on" } else { "off" })
            });
        }
        MicCmd::SetSource { id, source } => {
            let res = call(
                socket,
                "mic.set_source",
                json!({ "id": id, "source": source }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let resolved = res
                    .pointer("/mic/resolved_source")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?");
                format!("microfone '{id}' fonte = {source} (resolvido: {resolved})")
            });
        }
    }
    Ok(())
}

async fn run_profile(socket: &Path, cmd: ProfileCmd, json_mode: bool) -> Result<()> {
    match cmd {
        ProfileCmd::List => {
            let res = call(socket, "profile.list", json!({})).await?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_profiles_human(&res);
            }
        }
        ProfileCmd::Add {
            scene,
            sink,
            source,
            priority,
        } => {
            let mut params = json!({ "scene": scene, "priority": priority });
            if let Some(s) = sink {
                params["sink"] = json!(s);
            }
            if let Some(s) = source {
                params["source"] = json!(s);
            }
            let res = call(socket, "profile.add", params).await?;
            emit_mutation(json_mode, &res, || {
                format!("perfil automático -> cena '{scene}' adicionado")
            });
        }
        ProfileCmd::Remove { index } => {
            let res = call(socket, "profile.remove", json!({ "index": index })).await?;
            emit_mutation(json_mode, &res, || {
                format!("perfil automático #{index} removido")
            });
        }
    }
    Ok(())
}

async fn run_app(socket: &Path, cmd: AppCmd, json_mode: bool) -> Result<()> {
    match cmd {
        AppCmd::Assign {
            app,
            channel,
            stream,
            priority,
        } => {
            let mut params = if stream {
                let sid: u32 = app
                    .parse()
                    .map_err(|_| anyhow!("--stream requires a numeric node id, got {app:?}"))?;
                json!({ "stream_id": sid, "channel": channel })
            } else {
                json!({ "match": app, "channel": channel })
            };
            if let Some(p) = priority {
                params["priority"] = json!(p);
            }
            let res = call(socket, "app.assign", params).await?;
            emit_mutation(json_mode, &res, || {
                let sid = res
                    .get("stream_id")
                    .and_then(|v| v.as_u64())
                    .map(|v| format!(" (stream {v})"))
                    .unwrap_or_else(|| " (sem stream vivo; regra salva)".to_string());
                format!("app '{app}' -> canal '{channel}'{sid}")
            });
        }
        AppCmd::Override {
            app,
            channel,
            stream,
        } => {
            let params = if stream {
                let sid: u32 = app
                    .parse()
                    .map_err(|_| anyhow!("--stream requires a numeric node id, got {app:?}"))?;
                json!({ "stream_id": sid, "channel": channel })
            } else {
                json!({ "match": app, "channel": channel })
            };
            let res = call(socket, "app.override", params).await?;
            emit_mutation(json_mode, &res, || {
                let moved = res
                    .get("stream_ids")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                format!("override: '{app}' -> '{channel}' ({moved} stream(s))")
            });
        }
        AppCmd::ClearOverride { app, stream } => {
            let params = match (stream, app) {
                (Some(sid), _) => json!({ "stream_id": sid }),
                (None, Some(m)) => json!({ "match": m }),
                (None, None) => bail!("informe um app/glob ou --stream <node_id>"),
            };
            let res = call(socket, "app.clear_override", params).await?;
            emit_mutation(json_mode, &res, || {
                let removed = res
                    .get("removed")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                format!("override removido ({removed})")
            });
        }
        AppCmd::Unassign { app, stream } => {
            let params = match (stream, app) {
                (Some(sid), _) => json!({ "stream_id": sid }),
                (None, Some(m)) => json!({ "match": m }),
                (None, None) => bail!("informe um app/glob ou --stream <node_id>"),
            };
            let res = call(socket, "app.unassign", params).await?;
            emit_mutation(json_mode, &res, || {
                let moved = res
                    .get("stream_ids")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let rules = res
                    .get("rules_removed")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                format!("unassign: {moved} stream(s) devolvido(s), {rules} regra(s) removida(s)")
            });
        }
        AppCmd::SetVolume { stream_id, volume } => {
            let vol = parse_volume_arg(&volume).map_err(|e| anyhow!(e))?;
            let res = call(
                socket,
                "app.set_volume",
                json!({ "stream_id": stream_id, "volume": vol }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                format!("stream {stream_id} volume = {}", format_percent(vol))
            });
        }
        AppCmd::SetMute { stream_id, mode } => {
            let res = call(
                socket,
                "app.set_mute",
                json!({ "stream_id": stream_id, "mode": mode }),
            )
            .await?;
            emit_mutation(json_mode, &res, || {
                let m = res.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
                format!("stream {stream_id} mute = {}", if m { "on" } else { "off" })
            });
        }
    }
    Ok(())
}

async fn run_default(socket: &Path, cmd: DefaultCmd, json_mode: bool) -> Result<()> {
    let (kind, name) = match cmd {
        DefaultCmd::SetSink { name } => ("sink", name),
        DefaultCmd::SetSource { name } => ("source", name),
    };
    let res = call(
        socket,
        "default.set",
        json!({ "kind": kind, "name": name }),
    )
    .await?;
    emit_mutation(json_mode, &res, || {
        format!(
            "{} padrão: {name}",
            if kind == "sink" { "saída" } else { "fonte" }
        )
    });
    Ok(())
}

async fn run_scene(socket: &Path, cmd: SceneCmd, json_mode: bool) -> Result<()> {
    match cmd {
        SceneCmd::List => {
            let res = call(socket, "scene.list", json!({})).await?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_scenes_human(&res);
            }
        }
        SceneCmd::Load { id } => {
            let res = call(socket, "scene.load", json!({ "id": id })).await?;
            emit_mutation(json_mode, &res, || format!("cena '{id}' carregada"));
        }
        SceneCmd::Save { id, name } => {
            let mut params = json!({});
            if let Some(i) = id {
                params["id"] = json!(i);
            }
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            let res = call(socket, "scene.save", params).await?;
            emit_mutation(json_mode, &res, || {
                let saved = res.get("id").and_then(|v| v.as_str()).unwrap_or("?");
                let path = res.get("path").and_then(|v| v.as_str()).unwrap_or("?");
                format!("cena '{saved}' salva em {path}")
            });
        }
        SceneCmd::Delete { id } => {
            let res = call(socket, "scene.delete", json!({ "id": id })).await?;
            emit_mutation(json_mode, &res, || format!("cena '{id}' removida"));
        }
        SceneCmd::Duplicate { id, new_id, name } => {
            let mut params = json!({ "id": id, "new_id": new_id });
            if let Some(n) = name {
                params["name"] = json!(n);
            }
            let res = call(socket, "scene.duplicate", params).await?;
            emit_mutation(json_mode, &res, || {
                format!("cena '{id}' duplicada como '{new_id}'")
            });
        }
    }
    Ok(())
}

async fn run_watch(socket: &Path, json_mode: bool) -> Result<()> {
    let mut stream = ipc::subscribe(socket).await.map_err(anyhow::Error::msg)?;
    eprintln!("observando eventos em {} (Ctrl-C para sair)", socket.display());
    while let Some(event) = stream.next_event().await.map_err(anyhow::Error::msg)? {
        if json_mode {
            println!("{}", serde_json::to_string(&event)?);
        } else {
            let method = event
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("event");
            let rev = event
                .pointer("/params/revision")
                .and_then(|v| v.as_u64())
                .map(|r| format!("#{r} "))
                .unwrap_or_default();
            let scene = event
                .pointer("/params/active_scene")
                .and_then(|v| v.as_str())
                .map(|s| format!(" cena={s}"))
                .unwrap_or_default();
            let changes = event
                .pointer("/params/changes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .filter(|s| !s.is_empty())
                .map(|s| format!(" [{s}]"))
                .unwrap_or_default();
            let skipped = event
                .pointer("/params/skipped")
                .and_then(|v| v.as_u64())
                .map(|s| format!(" (perdeu {s})"))
                .unwrap_or_default();
            println!("{rev}{method}{scene}{changes}{skipped}");
        }
    }
    Ok(())
}

fn emit_mutation(json_mode: bool, res: &Value, human: impl FnOnce() -> String) {
    if json_mode {
        match serde_json::to_string_pretty(res) {
            Ok(s) => println!("{s}"),
            Err(_) => println!("{res}"),
        }
    } else {
        println!("{}", human());
    }
}

// ----- human-readable formatters -----

fn s<'a>(v: &'a Value, ptr: &str) -> &'a str {
    v.pointer(ptr).and_then(|x| x.as_str()).unwrap_or("")
}

fn vol_str(v: &Value, ptr: &str) -> String {
    let p = v
        .pointer(ptr)
        .and_then(|x| x.as_f64())
        .unwrap_or(0.0) as f32
        / 100.0;
    format_percent(p)
}

fn bool_str(v: &Value, ptr: &str) -> &'static str {
    if v.pointer(ptr).and_then(|x| x.as_bool()).unwrap_or(false) {
        "sim"
    } else {
        "não"
    }
}

fn on_off(v: &Value, ptr: &str) -> &'static str {
    if v.pointer(ptr).and_then(|x| x.as_bool()).unwrap_or(false) {
        "on"
    } else {
        "off"
    }
}

pub fn print_status_human(v: &Value) {
    let pw = v
        .get("pipewire_version")
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    println!(
        "Soberano Audio {}  (PipeWire {})",
        s(v, "/version"),
        pw
    );
    let dirty = if v.get("scene_dirty").and_then(|x| x.as_bool()).unwrap_or(false) {
        " [alterações não salvas]"
    } else {
        ""
    };
    let active_id = s(v, "/active_scene");
    let scene_name = s(v, "/scene_name");
    let scene_display = if scene_name.is_empty() {
        active_id
    } else {
        scene_name
    };
    println!("Cena ativa: {scene_display}{dirty}");
    let sink = v.get("default_sink");
    let sink_str = match sink {
        Some(x) if !x.is_null() => format!(
            "{} ({}){}",
            s(x, "/node_name"),
            s(x, "/description"),
            if x.get("is_channel").and_then(|b| b.as_bool()).unwrap_or(false) {
                " [canal]"
            } else {
                ""
            }
        ),
        _ => "(nenhuma)".to_string(),
    };
    println!(
        "Saída padrão: {}  [modo {}]",
        sink_str,
        s(v, "/default_sink_mode")
    );
    let src = v.get("default_source");
    let src_str = match src {
        Some(x) if !x.is_null() => format!("{} ({})", s(x, "/node_name"), s(x, "/description")),
        _ => "(nenhuma)".to_string(),
    };
    println!("Fonte padrão: {src_str}");
    println!("Canais:");
    let channels = v
        .get("channels")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    if channels.is_empty() {
        println!("  (nenhum)");
    }
    for c in &channels {
        let target = c.get("resolved_target").and_then(|x| x.as_str()).unwrap_or("—");
        println!(
            "  {:<12} {:<16} vol {:>5}  mute {:<3}  alvo {} -> {}  {}",
            s(c, "/id"),
            s(c, "/name"),
            vol_str(c, "/volume_percent"),
            on_off(c, "/mute"),
            s(c, "/target"),
            target,
            if c.get("routed").and_then(|x| x.as_bool()).unwrap_or(false) {
                "roteado"
            } else {
                "SEM ROTA"
            }
        );
    }
    println!("Microfones:");
    let mics = v
        .get("mics")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    if mics.is_empty() {
        println!("  (nenhum)");
    }
    for m in &mics {
        let src = m.get("resolved_source").and_then(|x| x.as_str()).unwrap_or("—");
        let mix = m
            .get("mix")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join("+")
            })
            .filter(|x| !x.is_empty())
            .map(|x| format!("  mix {x}"))
            .unwrap_or_default();
        println!(
            "  {:<12} {:<16} vol {:>5}  mute {:<3}  fonte {} -> {}  {}{}",
            s(m, "/id"),
            s(m, "/name"),
            vol_str(m, "/volume_percent"),
            on_off(m, "/mute"),
            s(m, "/source"),
            src,
            if m.get("linked").and_then(|x| x.as_bool()).unwrap_or(false) {
                "conectado"
            } else {
                "SEM FONTE"
            },
            mix
        );
    }
    println!("Aplicativos:");
    let apps = v
        .get("apps")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    if apps.is_empty() {
        println!("  (nenhum)");
    }
    for a in &apps {
        let ch = a.get("channel").and_then(|x| x.as_str()).unwrap_or("(padrão)");
        println!(
            "  {:<5} {:<18} {:<12} vol {:>5}  mute {:<3}  canal {}",
            a.get("id").and_then(|x| x.as_u64()).unwrap_or(0),
            s(a, "/app_name"),
            s(a, "/binary"),
            vol_str(a, "/volume_percent"),
            on_off(a, "/mute"),
            ch
        );
    }
}

pub fn print_channels_human(v: &Value) {
    let channels = v
        .get("channels")
        .or_else(|| v.get("channel"))
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    let channels = if channels.is_empty() {
        v.get("channel").cloned().map(|c| vec![c]).unwrap_or_default()
    } else {
        channels
    };
    println!(
        "{:<12} {:<18} {:<6} {:>6} {:<5} {:<12} {:<24} ROTA",
        "ID", "NOME", "NODE", "VOL", "MUTE", "ALVO", "RESOLVIDO"
    );
    for c in &channels {
        println!(
            "{:<12} {:<18} {:<6} {:>6} {:<5} {:<12} {:<24} {}",
            s(c, "/id"),
            s(c, "/name"),
            c.get("node_id")
                .and_then(|x| x.as_u64())
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".to_string()),
            vol_str(c, "/volume_percent"),
            on_off(c, "/mute"),
            s(c, "/target"),
            c.get("resolved_target").and_then(|x| x.as_str()).unwrap_or("—"),
            if c.get("routed").and_then(|x| x.as_bool()).unwrap_or(false) {
                "sim"
            } else {
                "NÃO"
            }
        );
    }
}

pub fn print_devices_human(v: &Value) {
    let devices = v
        .get("devices")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "{:<8} {:<6} {:<44} {:>6} {:<5} {:<7} {:<24} DESCRIÇÃO",
        "TIPO", "ID", "NOME", "VOL", "MUTE", "PADRÃO", "ALVO"
    );
    for d in &devices {
        println!(
            "{:<8} {:<6} {:<44} {:>6} {:<5} {:<7} {:<24} {}",
            s(d, "/kind"),
            d.get("id").and_then(|x| x.as_u64()).unwrap_or(0),
            s(d, "/node_name"),
            vol_str(d, "/volume_percent"),
            on_off(d, "/mute"),
            bool_str(d, "/is_default"),
            d.get("resolved_target")
                .and_then(|x| x.as_str())
                .unwrap_or("—"),
            s(d, "/description")
        );
    }
}

pub fn print_streams_human(v: &Value) {
    let streams = v
        .get("streams")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "{:<6} {:<18} {:<16} {:<12} {:<10} {:>6} {:<5} {:<10} TARGET",
        "ID", "APP", "BINÁRIO", "CANAL", "TIPO", "VOL", "MUTE", "ESTADO"
    );
    for a in &streams {
        println!(
            "{:<6} {:<18} {:<16} {:<12} {:<10} {:>6} {:<5} {:<10} {}",
            a.get("id").and_then(|x| x.as_u64()).unwrap_or(0),
            s(a, "/app_name"),
            s(a, "/binary"),
            a.get("channel").and_then(|x| x.as_str()).unwrap_or("(padrão)"),
            if a.get("is_input").and_then(|x| x.as_bool()).unwrap_or(false) {
                "entrada"
            } else {
                "saída"
            },
            vol_str(a, "/volume_percent"),
            on_off(a, "/mute"),
            s(a, "/state"),
            a.get("target_node")
                .and_then(|x| x.as_u64())
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".to_string())
        );
    }
}

pub fn print_scenes_human(v: &Value) {
    let scenes = v
        .get("scenes")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "{:<16} {:<20} {:<6} {:>7} {:>5} MODO",
        "ID", "NOME", "ATIVA", "CANAIS", "APPS"
    );
    for sc in &scenes {
        println!(
            "{:<16} {:<20} {:<6} {:>7} {:>5} {}",
            s(sc, "/id"),
            s(sc, "/name"),
            bool_str(sc, "/active"),
            sc.get("channels").and_then(|x| x.as_u64()).unwrap_or(0),
            sc.get("apps").and_then(|x| x.as_u64()).unwrap_or(0),
            s(sc, "/default_sink_mode")
        );
    }
}

pub fn print_mics_human(v: &Value) {
    let mics = v
        .get("mics")
        .or_else(|| v.get("mic"))
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    let mics = if mics.is_empty() {
        v.get("mic").cloned().map(|c| vec![c]).unwrap_or_default()
    } else {
        mics
    };
    println!(
        "{:<12} {:<16} {:<6} {:>6} {:<5} {:<12} {:<40} {:<5} MIX",
        "ID", "NOME", "NODE", "VOL", "MUTE", "FONTE", "RESOLVIDO", "LINK"
    );
    for m in &mics {
        let mix = m
            .get("mix")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join("+")
            })
            .unwrap_or_default();
        println!(
            "{:<12} {:<16} {:<6} {:>6} {:<5} {:<12} {:<40} {:<5} {}",
            s(m, "/id"),
            s(m, "/name"),
            m.get("node_id")
                .and_then(|x| x.as_u64())
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".to_string()),
            vol_str(m, "/volume_percent"),
            on_off(m, "/mute"),
            s(m, "/source"),
            m.get("resolved_source")
                .and_then(|x| x.as_str())
                .unwrap_or("—"),
            if m.get("linked").and_then(|x| x.as_bool()).unwrap_or(false) {
                "sim"
            } else {
                "NÃO"
            },
            if mix.is_empty() { "—" } else { &mix }
        );
    }
}

pub fn print_profiles_human(v: &Value) {
    let profiles = v
        .get("profiles")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "{:<5} {:<16} {:<28} {:<28} {:>5} {:<8} CENA",
        "#", "CENA", "SINK (glob)", "SOURCE (glob)", "PRIO", "CASOU"
    );
    for p in &profiles {
        println!(
            "{:<5} {:<16} {:<28} {:<28} {:>5} {:<8} {}",
            p.get("index").and_then(|x| x.as_u64()).unwrap_or(0),
            s(p, "/scene"),
            p.get("sink").and_then(|x| x.as_str()).unwrap_or("*"),
            p.get("source").and_then(|x| x.as_str()).unwrap_or("*"),
            p.get("priority").and_then(|x| x.as_i64()).unwrap_or(0),
            bool_str(p, "/matched"),
            if p.get("scene_exists").and_then(|x| x.as_bool()).unwrap_or(false) {
                "ok"
            } else {
                "AUSENTE"
            }
        );
    }
}
