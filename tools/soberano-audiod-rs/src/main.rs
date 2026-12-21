// language: Rust, file: src/main.rs, target: soberano-audiod-rs
// Single binary: `soberano-audiod-rs {daemon|gui|<ctl commands>}`.
// Symlink names change the default action: `soberano-audiod` -> daemon, `soberano-audio` -> gui.

use clap::Parser;
use soberano_audiod::cli::{run, Cli};
use std::ffi::OsString;
use std::path::Path;

// *The daemon is IO-bound: one tokio worker thread is enough. The PipeWire main loop
//  runs on its own dedicated OS thread, so a multi-thread runtime only added 32 idle
//  worker threads (~34 total) without improving throughput.*
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let raw: Vec<OsString> = std::env::args_os().collect();
    let prog = Path::new(&raw[0])
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("soberano-audiod-rs")
        .to_string();
    let mut args: Vec<OsString> = raw.iter().skip(1).cloned().collect();
    // `ctl` is an optional explicit prefix for control commands.
    if args.first().and_then(|a| a.to_str()) == Some("ctl") {
        args.remove(0);
    }
    if prog == "soberano-audio" && args.is_empty() {
        args.push(OsString::from("gui"));
    }
    if prog == "soberano-audiod" && args.is_empty() {
        args.push(OsString::from("daemon"));
    }
    let cli = Cli::parse_from(std::iter::once(raw[0].clone()).chain(args));
    if let Err(e) = run(cli).await {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}
