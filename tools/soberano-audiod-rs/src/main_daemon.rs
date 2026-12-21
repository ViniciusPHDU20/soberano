// language: Rust, file: src/main_daemon.rs, target: soberano-audiod (headless daemon/CLI)
// Headless entry point: compiled with `--no-default-features` by tools/build.sh so the
// systemd daemon links no GTK4/GLib/EGL libraries at all. Same CLI commands as
// `soberano-audio`, minus the `gui` subcommand (use the GUI binary for that).
// *The daemon is IO-bound: a current_thread runtime keeps the process at ~3 threads
//  (main + tokio + PipeWire loop) instead of one worker per CPU core.*

use clap::Parser;
use soberano_audiod::cli::{run_headless, Cli};
use std::ffi::OsString;
use std::path::Path;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let raw: Vec<OsString> = std::env::args_os().collect();
    let prog = Path::new(&raw[0])
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("soberano-audiod")
        .to_string();
    let mut args: Vec<OsString> = raw.iter().skip(1).cloned().collect();
    if args.first().and_then(|a| a.to_str()) == Some("ctl") {
        args.remove(0);
    }
    // Symlink / binary invoked with no arguments starts the daemon (systemd default).
    if args.is_empty() && (prog == "soberano-audiod" || prog == "soberano-audiod-rs") {
        args.push(OsString::from("daemon"));
    }
    let cli = Cli::parse_from(std::iter::once(raw[0].clone()).chain(args));
    if let Err(e) = run_headless(cli).await {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}
