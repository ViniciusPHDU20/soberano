//! Soberano Lock — native Rust lockscreen for the Soberano Wayland stack.
//!
//! Usage:
//!   soberano-lock-rs [--config PATH]           locks the current session (ext-session-lock-v1)
//!   soberano-lock-rs --check [--config PATH]   validates config + resolves the active theme
//!   soberano-lock-rs --print-theme             prints the resolved theme without locking
//!   soberano-lock-rs --print-default-config    prints the commented example config

mod app;
mod audio;
mod auth;
mod clock;
mod greeter;
mod presets;
mod render;
mod theme;
mod video;

use env_logger::Env;
use std::path::PathBuf;
use std::process::ExitCode;
use theme::{EnvPaths, ResolvedTheme};

const EXAMPLE_CONFIG: &str = include_str!("../config.example.toml");

enum Cmd {
    Run { config: Option<PathBuf> },
    Greeter {
        config: Option<PathBuf>,
        cmd: Vec<String>,
        sessions_dir: Option<PathBuf>,
        preview: bool,
    },
    Check { config: Option<PathBuf> },
    PrintTheme { config: Option<PathBuf> },
    PrintDefaultConfig,
    Help,
    Version,
}

fn parse_args() -> Result<Cmd, String> {
    let mut config: Option<PathBuf> = None;
    let invoked_greeter = std::env::args()
        .next()
        .is_some_and(|a| a.ends_with("soberano-greeter"));
    let mut mode = if invoked_greeter { "greeter" } else { "run" };
    let mut greeter_cmd: Vec<String> = Vec::new();
    let mut greeter_sessions_dir: Option<PathBuf> = None;
    let mut greeter_preview = false;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Cmd::Help),
            "--version" | "-V" => return Ok(Cmd::Version),
            "--check" => mode = "check",
            "--print-theme" => mode = "print-theme",
            "--print-default-config" => return Ok(Cmd::PrintDefaultConfig),
            "--greeter" => mode = "greeter",
            "--greeter-preview" => {
                mode = "greeter";
                greeter_preview = true;
            }
            "--cmd" => {
                let c = it
                    .next()
                    .ok_or_else(|| "--cmd exige um comando de sessão".to_string())?;
                greeter_cmd = c.split_whitespace().map(|s| s.to_string()).collect();
            }
            "--sessions-dir" => {
                let d = it
                    .next()
                    .ok_or_else(|| "--sessions-dir exige um diretório".to_string())?;
                greeter_sessions_dir = Some(PathBuf::from(d));
            }
            "--config" | "-c" => {
                let p = it.next().ok_or_else(|| "--config exige um caminho".to_string())?;
                config = Some(PathBuf::from(p));
            }
            other if other.starts_with("--config=") => {
                config = Some(PathBuf::from(&other["--config=".len()..]));
            }
            other => return Err(format!("argumento desconhecido: {other}")),
        }
    }
    if greeter_cmd.is_empty() {
        greeter_cmd = vec!["start-hyprland".to_string()];
    }
    Ok(match mode {
        "check" => Cmd::Check { config },
        "print-theme" => Cmd::PrintTheme { config },
        "greeter" => Cmd::Greeter {
            config,
            cmd: greeter_cmd,
            sessions_dir: greeter_sessions_dir,
            preview: greeter_preview,
        },
        _ => Cmd::Run { config },
    })
}

fn print_summary(theme: &ResolvedTheme) {
    let p = &theme.palette;
    let l = &theme.config.layout;
    println!("perfil: {}", theme.profile_label);
    println!(
        "layout: {} (material: {}, input: {})",
        l.style, l.material, l.input_style
    );
    println!("fundo: {}", theme.background_label());
    if let Some(fb) = &theme.background_fallback {
        println!("fallback vídeo: {}", fb.display());
    }
    println!("fonte UI: {} | fonte relógio: {}", theme.font_ui, theme.font_clock);
    println!("PAM: {}", theme.config.auth.service);
    if theme.config.audio.enabled {
        let events = if theme.config.audio.key_sound {
            "lock/key/error/open"
        } else {
            "lock/error/open"
        };
        println!(
            "áudio: {} ({events} .opus, vol {:.0}%)",
            theme.sound_slug,
            theme.config.audio.volume * 100.0
        );
    } else {
        println!("áudio: desligado");
    }
    println!(
        "paleta: canvas={} clock={} date={} field_bg={} accent={} error={} warning={}",
        p.canvas.hex(),
        p.clock.hex(),
        p.date.hex(),
        p.field_bg.hex(),
        p.accent.hex(),
        p.error.hex(),
        p.warning.hex(),
    );
    if let Some(w) = &theme.warning {
        println!("aviso: {w}");
    }
}

fn inspect(config: Option<&std::path::Path>, report_ok: bool) -> ExitCode {
    let paths = EnvPaths::from_env();
    match theme::load_effective(&paths, config) {
        Ok(t) => {
            print_summary(&t);
            if report_ok {
                println!("status: OK");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("soberano-lock-rs: {e}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();

    let cmd = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("soberano-lock-rs: {e}");
            eprintln!("use --help para a lista de opções");
            return ExitCode::from(2);
        }
    };

    match cmd {
        Cmd::Help => {
            println!(
                "soberano-lock-rs 0.1.0 — lockscreen nativo Wayland (ext-session-lock-v1)\n\n\
USO:\n  soberano-lock-rs [--config PATH]          bloqueia a sessão atual\n  \
soberano-lock-rs --check [--config PATH]  valida config e tema resolvido\n  \
soberano-lock-rs --print-theme            imprime o tema resolvido\n  \
soberano-lock-rs --print-default-config   imprime o config de exemplo comentado\n  \
soberano-lock-rs --version | --help\n\n\
CONFIG:\n  $XDG_CONFIG_HOME/soberano-lock/config.toml (ou $SOBERANO_LOCK_CONFIG)\n  \
Todas as chaves são opcionais; padrão = tema Soberano ativo + paleta Matugen.\n\n\
AMBIENTE:\n  WAYLAND_DISPLAY, XDG_*, RUST_LOG=debug|info|warn\n"
            );
            ExitCode::SUCCESS
        }
        Cmd::Version => {
            println!("soberano-lock-rs {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Cmd::PrintDefaultConfig => {
            print!("{EXAMPLE_CONFIG}");
            ExitCode::SUCCESS
        }
        Cmd::Check { config } => inspect(config.as_deref(), true),
        Cmd::PrintTheme { config } => inspect(config.as_deref(), false),
        Cmd::Greeter {
            config,
            cmd,
            sessions_dir,
            preview,
        } => {
            let paths = if preview {
                EnvPaths::from_env()
            } else {
                EnvPaths::for_greeter()
            };
            let theme = match theme::load_effective(&paths, config.as_deref()) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("soberano-greeter: tema indisponível ({e}); usando padrão seguro");
                    theme::minimal(&paths)
                }
            };
            match greeter::run(theme, cmd, sessions_dir, preview) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("soberano-greeter: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Cmd::Run { config } => {
            let paths = EnvPaths::from_env();
            let theme = match theme::load_effective(&paths, config.as_deref()) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!(
                        "soberano-lock-rs: configuração inválida ({e}); \
iniciando com padrões seguros (fail-closed)"
                    );
                    theme::minimal(&paths)
                }
            };
            if let Some(w) = &theme.warning {
                eprintln!("soberano-lock-rs: {w}");
            }
            match app::run(theme) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("soberano-lock-rs: {e}");
                    ExitCode::from(1)
                }
            }
        }
    }
}
